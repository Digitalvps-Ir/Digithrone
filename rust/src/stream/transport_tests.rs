use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use tokio::{
    net::TcpListener,
    time::{Duration, timeout},
};
use tokio_tungstenite::accept_async;

fn profile(port: u16, tls: &str) -> Value {
    json!({"v":"2","ps":"Test","add":"127.0.0.1","port":port.to_string(),
        "id":"11111111-2222-4333-8444-555555555555","aid":"0","scy":"auto","net":"ws",
        "type":"none","host":"test.example","path":"/echo","tls":tls})
}
fn parse(v: &Value) -> Result<Profile> {
    crate::import::profiles(
        &format!("vmess://{}", STANDARD.encode(v.to_string())),
        "demo",
    )?
    .pop()
    .ok_or(BAD)
}
#[test]
fn vmess_tls_sni_and_strict_options() {
    let mut v = profile(443, "tls");
    v["sni"] = json!("cert.example");
    let server = Server::parse(&parse(&v).unwrap()).unwrap();
    assert_eq!(server.tls.as_deref(), Some("cert.example"));
    assert_eq!(
        server.websocket,
        Some(("test.example".into(), "/echo".into()))
    );
    for (key, value) in [
        ("allowInsecure", json!(true)),
        ("fp", json!("chrome")),
        ("net", json!("grpc")),
        ("host", json!("a/b")),
        ("path", json!("/?x=1&ed=512")),
        ("tls", json!(true)),
        ("tls", json!("reality")),
    ] {
        let mut bad = v.clone();
        bad[key] = value;
        assert!(parse(&bad).is_err(), "{key}");
    }
}
#[tokio::test]
async fn vmess_websocket_full_duplex() {
    timeout(Duration::from_secs(8), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let p = parse(&profile(listener.local_addr().unwrap().port(), "")).unwrap();
        let proxy = crate::transport::Listener::bind(crate::transport::config(&p).unwrap())
            .await
            .unwrap();
        let remote = tokio::spawn(async move {
            let mut socket = accept_async(listener.accept().await.unwrap().0)
                .await
                .unwrap();
            let header = socket.next().await.unwrap().unwrap().into_data();
            let uuid = vl::Uuid::parse("11111111-2222-4333-8444-555555555555").unwrap();
            let key = vm::CmdKey::derive(&uuid);
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let vm::RequestProgress::Complete(req) = vm::request_progress(&header, &key, now)
            else {
                panic!("invalid request")
            };
            let payload = socket.next().await.unwrap().unwrap().into_data();
            let mut decoder =
                vm::ChunkDecoder::new(req.security, &req.body_key, &req.body_iv, req.option);
            let vm::ChunkProgress::Complete { data, .. } = decoder.progress(&payload).unwrap()
            else {
                panic!("missing chunk")
            };
            assert_eq!(data, b"ping");
            let mut reply = [0; 512];
            let n = vm::encode_response(&req, &mut reply).unwrap();
            let (key, iv) = vm::response_keys(&req.body_key, &req.body_iv);
            let mut enc = vm::ChunkEncoder::new(req.security, &key, &iv, req.option, [8; 64]);
            let mut wire = Vec::new();
            enc.encode(b"pong", &mut wire).unwrap();
            socket
                .send(Message::Binary(reply[..1].to_vec().into()))
                .await
                .unwrap();
            socket.send(Message::Ping(vec![1].into())).await.unwrap();
            socket
                .send(Message::Binary(
                    [&reply[1..n], wire.as_slice()].concat().into(),
                ))
                .await
                .unwrap();
            assert!(matches!(socket.next().await, Some(Ok(Message::Pong(_)))));
        });
        let mut client = tokio::net::TcpStream::connect(proxy.address).await.unwrap();
        client
            .write_all(b"CONNECT 10.2.0.2:8080 HTTP/1.1\r\n\r\n")
            .await
            .unwrap();
        let mut ok = [0; 39];
        client.read_exact(&mut ok).await.unwrap();
        assert!(ok.starts_with(b"HTTP/1.1 200"));
        client.write_all(b"ping").await.unwrap();
        let mut data = [0; 4];
        client.read_exact(&mut data).await.unwrap();
        assert_eq!(&data, b"pong");
        remote.await.unwrap();
        proxy.shutdown().await
    })
    .await
    .unwrap()
}
