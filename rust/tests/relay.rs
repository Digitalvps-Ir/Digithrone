use digithrone::transport::Listener;
use shadowsocks::{
    ProxyListener,
    config::{ServerConfig, ServerType},
    context::Context,
    crypto::CipherKind,
};
use std::net::SocketAddr;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::{Duration, timeout},
};

#[tokio::test]
async fn mixed_proxy_runs_encrypted_and_shuts_down() {
    timeout(Duration::from_secs(8), async {
        let config = |addr: SocketAddr| {
            ServerConfig::new(addr, "test-only", CipherKind::CHACHA20_POLY1305).unwrap()
        };
        let peer = ProxyListener::bind(
            Context::new_shared(ServerType::Server),
            &config("127.0.0.1:0".parse().unwrap()),
        )
        .await
        .unwrap();
        let listener = Listener::bind(config(peer.local_addr().unwrap()))
            .await
            .unwrap();
        let addr = listener.address;
        assert!(addr.ip().is_loopback());
        let remote = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut stream, _) = peer.accept().await.unwrap();
                let dst = stream.handshake().await.unwrap();
                assert_eq!(dst.to_string(), "example.org:443");
                let mut data = [0u8; 4];
                stream.read_exact(&mut data).await.unwrap();
                assert_eq!(&data, b"ping");
                stream.write_all(b"pong").await.unwrap();
            }
        });
        for socks in [false, true] {
            let mut c = TcpStream::connect(addr).await.unwrap();
            if socks {
                c.write_all(b"\x05\x01\x00").await.unwrap();
                assert_eq!(c.read_u16().await.unwrap(), 0x0500);
                c.write_all(b"\x05\x01\x00\x03\x0bexample.org\x01\xbb")
                    .await
                    .unwrap();
                let mut reply = [0u8; 10];
                c.read_exact(&mut reply).await.unwrap();
                assert_eq!(&reply[..2], &[5, 0]);
            } else {
                c.write_all(b"CONNECT example.org:443 HTTP/1.1\r\nHost: example.org\r\n\r\n")
                    .await
                    .unwrap();
                let mut reply = [0; 39];
                c.read_exact(&mut reply).await.unwrap();
                assert!(reply.starts_with(b"HTTP/1.1 200"));
            }
            c.write_all(b"ping").await.unwrap();
            let mut data = [0u8; 4];
            c.read_exact(&mut data).await.unwrap();
            assert_eq!(&data, b"pong");
        }
        remote.await.unwrap();
        let mut held = TcpStream::connect(addr).await.unwrap();
        held.write_all(b"\x05\x01\x00").await.unwrap();
        assert_eq!(held.read_u16().await.unwrap(), 0x0500);
        assert_eq!(listener.traffic.bytes(), [8, 8]);
        listener.shutdown().await;
        assert!(held.read_u8().await.is_err());
        assert!(TcpStream::connect(addr).await.is_err());
    })
    .await
    .unwrap()
}
