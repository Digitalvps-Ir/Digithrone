use super::*;
#[cfg(target_os = "linux")]
tokio::task_local! {pub(super) static LOCAL_TRUST: RootCertStore;}
#[cfg(target_os = "linux")]
mod local_tls;
use crate::{
    import::{http_proxy_link, profiles},
    transport::{Listener, config},
};
use tokio::net::{TcpListener, UdpSocket};

fn profile(s: &str) -> Profile {
    profiles(s, "demo").unwrap().remove(0)
}
async fn gateway(uri: &str) -> Listener {
    Listener::bind(config(&profile(uri)).unwrap())
        .await
        .unwrap()
}
async fn client(p: &Listener) -> TcpStream {
    let mut client = TcpStream::connect(p.address).await.unwrap();
    client
        .write_all(b"CONNECT host.invalid:443 HTTP/1.1\r\nHost: host.invalid:443\r\n\r\n")
        .await
        .unwrap();
    client
}
#[test]
fn imports_are_atomic_preserve_sni_and_reject_downgrades() {
    let p =
        profile("trojan://fake%40key@127.0.0.1:443?security=tls&sni=ok.invalid&type=tcp#demo%202");
    assert_eq!(p.name, "demo 2");
    let mut f = crate::profile_edit::read(&p).unwrap();
    f.host = "192.0.2.1".into();
    let edited = crate::profile_edit::apply(&p, &f).unwrap();
    let g = Gateway::parse(&edited).unwrap();
    assert_eq!(g.tls.as_deref(), Some("ok.invalid"));
    assert_eq!(g.pass.as_str(), "fake@key");
    let links = "socks://dXNlcjpwYXNz@localhost:1080\nhttp://test:pass@127.0.0.1:8888\nhttpsproxy://localhost:443";
    assert_eq!(
        crate::import::subscription(&STANDARD.encode(links))
            .unwrap()
            .len(),
        3
    );
    assert!(!http_proxy_link(
        "https://example.invalid:8443/sub?key=example"
    ));
    assert!(http_proxy_link("https://a:b@proxy.invalid:443"));
    assert!(http_proxy_link("httpsproxy://proxy.invalid:443"));
    assert!(profile("httpsproxy://proxy.invalid:443").tcp_only());
    assert!(profile("httpproxy://proxy.invalid:8080").tcp_only());
    assert!(!profile("socks5://proxy.invalid:1080").tcp_only());
    assert!(!p.tcp_only());
    for s in [
        "https://example.org",
        "https://example.org:443/path",
        "http://a:0",
        "socks://user@example.com:1",
        "trojan://host.invalid:1",
        "trojan://x@h:1?type=ws",
        "trojan://x@h:1?security=none",
        "trojan://x@h:1?allowInsecure=true",
        "trojan://x@h:1?sni=a&sni=b",
        "http://a%0Ab:b@h:1",
        "http://h:80?type=ws",
        "socks5://A@h:5000",
        "https://h:443?sni=invalid%0D%0Aname",
        "socks5://x:y@h:80?security=tls",
    ] {
        assert!(profiles(&format!("{links}\n{s}"), "x").is_err());
    }
    assert!(
        profiles(
            &format!("socks5://{}:test@localhost:3333", "x".repeat(256)),
            "x"
        )
        .is_err()
    );
}
#[tokio::test]
async fn http_auth_keeps_early_data_and_rejects_bad_replies() {
    timeout(Duration::from_secs(5), async {
        for (resp, ok) in [
            ("HTTP/1.1 200 OK\r\n\r\nDATA", true),
            ("HTTP/1.1 407 Denied\r\n\r\n", false),
            (
                "HTTP/1.1 302 Found\r\nLocation: http://local/\r\n\r\n",
                false,
            ),
            ("ERROR 200\r\n\r\n", false),
        ] {
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p = gateway(&format!("http://user:pass@{}", l.local_addr().unwrap())).await;
            let mut s = client(&p).await;
            let (mut server, _) = l.accept().await.unwrap();
            let header = String::from_utf8(read_header(&mut server).await.unwrap()).unwrap();
            assert!(header.starts_with("CONNECT host.invalid:443 HTTP/1.1\r\n"));
            assert!(header.contains("Proxy-Authorization: Basic dXNlcjpwYXNz\r\n"));
            server.write_all(resp.as_bytes()).await.unwrap();
            let received = read_header(&mut s).await.unwrap();
            if ok {
                assert!(received.starts_with(b"HTTP/1.1 200"));
                let mut data = [0; 4];
                s.read_exact(&mut data).await.unwrap();
                assert_eq!(&data, b"DATA");
                s.write_all(b"ECHO").await.unwrap();
                server.read_exact(&mut data).await.unwrap();
                assert_eq!(&data, b"ECHO");
            } else {
                assert!(received.starts_with(b"HTTP/1.1 502"));
            }
            assert_eq!(
                p.check_udp("192.0.2.1:53".parse().unwrap(), vec![1])
                    .await
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::Unsupported
            );
            p.shutdown().await;
        }
    })
    .await
    .unwrap()
}
#[tokio::test]
async fn authenticated_socks_cannot_downgrade_and_connects_without_local_lookup() {
    timeout(Duration::from_secs(5), async {
        for mode in [0, 1, 2] {
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p = gateway(&format!("socks5://a:b@{}", l.local_addr().unwrap())).await;
            let mut s = client(&p).await;
            let (mut server, _) = l.accept().await.unwrap();
            let mut greet = [0; 3];
            server.read_exact(&mut greet).await.unwrap();
            assert_eq!(greet, [5, 1, 2]);
            if mode == 0 {
                server.write_all(&[5, 0]).await.unwrap();
            } else {
                server.write_all(&[5, 2]).await.unwrap();
                let mut auth = [0; 5];
                server.read_exact(&mut auth).await.unwrap();
                assert_eq!(auth, [1, 1, b'a', 1, b'b']);
                server
                    .write_all(&[1, if mode == 1 { 1 } else { 0 }])
                    .await
                    .unwrap();
                if mode == 2 {
                    server.read_exact(&mut greet).await.unwrap();
                    assert_eq!(greet, [5, 1, 0]);
                    assert_eq!(
                        Address::read_from(&mut server).await.unwrap().to_string(),
                        "host.invalid:443"
                    );
                    server
                        .write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0, 42])
                        .await
                        .unwrap();
                }
            }
            let reply = read_header(&mut s).await.unwrap();
            if mode == 2 {
                assert!(reply.starts_with(b"HTTP/1.1 200"));
                assert_eq!(s.read_u8().await.unwrap(), 42);
            } else {
                assert!(reply.starts_with(b"HTTP/1.1 502"));
            }
            p.shutdown().await;
        }
    })
    .await
    .unwrap()
}
#[tokio::test]
async fn socks_udp_association_pins_relay_and_filters_fragments_and_wrong_sources() {
    timeout(Duration::from_secs(5), async {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let p = gateway(&format!("socks5://{}", l.local_addr().unwrap())).await;
        let server = async {
            let (mut control, _) = l.accept().await.unwrap();
            let mut greet = [0; 3];
            control.read_exact(&mut greet).await.unwrap();
            assert_eq!(greet, [5, 1, 0]);
            control.write_all(&[5, 0]).await.unwrap();
            control.read_exact(&mut greet).await.unwrap();
            assert_eq!(greet, [5, 3, 0]);
            assert_eq!(
                Address::read_from(&mut control).await.unwrap().to_string(),
                "0.0.0.0:0"
            );
            let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let mut bind = vec![5, 0, 0, 1, 0, 0, 0, 0];
            bind.extend_from_slice(&sock.local_addr().unwrap().port().to_be_bytes());
            control.write_all(&bind).await.unwrap();
            let mut packet = [0; 40];
            let (n, src) = sock.recv_from(&mut packet).await.unwrap();
            assert_eq!(&packet[..n], &[0, 0, 0, 1, 192, 0, 2, 1, 0, 53, 4]);
            for (frag, ip, v) in [(1, 1, 8), (0, 2, 9), (0, 1, 99)] {
                packet[2] = frag;
                packet[7] = ip;
                packet[10] = v;
                sock.send_to(&packet[..n], src).await.unwrap();
            }
            let _ = control.read_u8().await;
        };
        let (_, reply) = tokio::join!(
            server,
            p.check_udp("192.0.2.1:53".parse().unwrap(), vec![4])
        );
        assert_eq!(reply.unwrap(), [99]);
        p.shutdown().await;
    })
    .await
    .unwrap()
}
#[tokio::test]
async fn https_and_trojan_never_send_secrets_on_plain_tcp() {
    for uri in ["https://alice:example", "trojan://example"] {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let g = Gateway::parse(&profile(&format!(
            "{uri}@{}?sni=host.invalid",
            l.local_addr().unwrap()
        )))
        .unwrap();
        let target = Address::DomainNameAddress("demo.invalid".into(), 443);
        let link = Egress::default();
        let server = async {
            let (mut s, _) = l.accept().await.unwrap();
            let mut b = [0; 2];
            s.read_exact(&mut b).await.unwrap();
            assert_eq!(b, [22, 3]);
            s.write_all(b"not TLS").await.unwrap();
        };
        let (_, out) = tokio::join!(server, g.open(&target, &link));
        assert!(out.is_err());
    }
}

#[tokio::test]
async fn chain_orders_hops_preserves_target_and_aborts_on_denial() {
    for bad in [
        "chain://socks5://host:1|http://host:1",
        "chain://http://one:1|http://two:2|http://three:3",
        "chain://socks5://host:1|",
        "chain://chain://a:1|http://b:2",
    ] {
        assert!(profiles(bad, "x").is_err())
    }
    timeout(Duration::from_secs(5), async {
        for deny in [true, false] {
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!(
                "chain://http://{}|socks5://exit.invalid:1080#via",
                l.local_addr().unwrap()
            );
            assert!(profile(&url).tcp_only());
            let p = gateway(&url).await;
            let mut s = client(&p).await;
            let (mut server, _) = l.accept().await.unwrap();
            let hello = read_header(&mut server).await.unwrap();
            assert!(hello.starts_with(b"CONNECT exit.invalid:1080 HTTP/1.1\r\n"));
            if deny {
                server
                    .write_all(b"HTTP/1.1 403 Forbidden\r\n\r\n")
                    .await
                    .unwrap();
                assert!(
                    read_header(&mut s)
                        .await
                        .unwrap()
                        .starts_with(b"HTTP/1.1 502")
                );
            } else {
                server.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
                let mut buf = [0; 3];
                server.read_exact(&mut buf).await.unwrap();
                assert_eq!(buf, [5, 1, 0]);
                server.write_all(&[5, 0]).await.unwrap();
                server.read_exact(&mut buf).await.unwrap();
                assert_eq!(buf, [5, 1, 0]);
                let dest = Address::read_from(&mut server).await.unwrap();
                assert_eq!(dest.to_string(), "host.invalid:443");
                server
                    .write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 1, 1, 42])
                    .await
                    .unwrap();
                assert!(
                    read_header(&mut s)
                        .await
                        .unwrap()
                        .starts_with(b"HTTP/1.1 200")
                );
                assert_eq!(s.read_u8().await.unwrap(), 42);
            }
            p.shutdown().await
        }
    })
    .await
    .unwrap()
}
