//! Ephemeral credentials stay in anonymous pipes. This task-local trust store
//! is compiled only in Linux tests, never in the distributed client.
use super::*;
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    },
};
fn server() -> (TlsAcceptor, RootCertStore) {
    let out = std::process::Command::new("openssl")
        .args([
            "req",
            "-new",
            "-x509",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:prime256v1",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=proxy.invalid",
            "-addext",
            "subjectAltName=DNS:proxy.invalid",
            "-addext",
            "basicConstraints=critical,CA:FALSE",
            "-keyout",
            "-",
            "-out",
            "-",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let bytes = Zeroizing::new(out.stdout);
    let key = PrivateKeyDer::from_pem_slice(&bytes).unwrap();
    let cert = CertificateDer::from_pem_slice(&bytes).unwrap();
    let mut roots = RootCertStore::empty();
    roots.add(cert.clone()).unwrap();
    #[allow(deprecated)]
    let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
    let cfg = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap();
    (TlsAcceptor::from(Arc::new(cfg)), roots)
}
#[tokio::test]
async fn verified_https_trojan_tcp_udp_and_wrong_server_name() {
    let (tls, roots) = server();
    for mode in ["https", "trojan", "udp", "mismatch"] {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let scheme = if mode == "https" {
            "https://user:pass"
        } else {
            "trojan://demo"
        };
        let name = if mode == "mismatch" {
            "wrong.invalid"
        } else {
            "proxy.invalid"
        };
        let uri = format!("{scheme}@{}?sni={name}", l.local_addr().unwrap());
        let target = Address::SocketAddress("192.0.2.1:443".parse().unwrap());
        let serve = async {
            let stream = tls.accept(l.accept().await.unwrap().0).await;
            if mode == "mismatch" {
                assert!(stream.is_err());
                return;
            }
            let mut s = stream.unwrap();
            if mode == "https" {
                let h = read_header(&mut s).await.unwrap();
                assert!(h.starts_with(b"CONNECT 192.0.2.1:443 HTTP/1.1"));
                s.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
            } else {
                let mut header = [0; 59];
                s.read_exact(&mut header).await.unwrap();
                assert_eq!(
                    &header[..58],
                    format!("{:x}\r\n", Sha224::digest(b"demo")).as_bytes()
                );
                assert_eq!(header[58], if mode == "udp" { 3 } else { 1 });
                assert_eq!(Address::read_from(&mut s).await.unwrap(), target);
                assert_eq!(s.read_u16().await.unwrap(), 0x0d0a);
            }
            if mode == "udp" {
                assert_eq!(Address::read_from(&mut s).await.unwrap(), target);
                assert_eq!(s.read_u32().await.unwrap(), 0x00010d0a);
                target.write_to(&mut s).await.unwrap();
                s.write_u32(0x00010d0a).await.unwrap();
            }
            assert_eq!(s.read_u8().await.unwrap(), 17);
            s.write_u8(42).await.unwrap();
            s.flush().await.unwrap();
            let _ = s.read_u8().await;
        };
        let run = async {
            if mode == "udp" {
                let p = gateway(&uri).await;
                assert_eq!(
                    p.check_udp("192.0.2.1:443".parse().unwrap(), vec![17])
                        .await
                        .unwrap(),
                    [42]
                );
                p.shutdown().await;
            } else {
                let g = Gateway::parse(&profile(&uri)).unwrap();
                let stream = g.open(&target, &Egress::default()).await;
                if mode == "mismatch" {
                    assert!(stream.is_err());
                    return;
                }
                let mut stream = stream.unwrap();
                stream.write_u8(17).await.unwrap();
                stream.flush().await.unwrap();
                assert_eq!(stream.read_u8().await.unwrap(), 42);
            }
        };
        timeout(Duration::from_secs(5), async {
            tokio::join!(serve, LOCAL_TRUST.scope(roots.clone(), run));
        })
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn encrypted_tun_dns_stays_inside_mixed_proxy_for_dot_and_doh() {
    let (tls, roots) = server();
    for method in ["tls", "https"] {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy = l.local_addr().unwrap();
        let mut settings = crate::dns::Settings::default();
        settings
            .edit(3, &format!("{method}://proxy.invalid@192.0.2.5:8443"))
            .unwrap();
        let server = settings.remote.unwrap();
        let mut q = vec![0, 23, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, b'a', 7];
        q.extend_from_slice(b"invalid\x00\x00\x01\x00\x01");
        let mut reply = q.clone();
        reply[2] = 0x81;
        reply[3] = 0x80;
        let serve = async {
            let (mut s, _) = l.accept().await.unwrap();
            let mut hello = [0; 3];
            s.read_exact(&mut hello).await.unwrap();
            assert_eq!(hello, [5, 1, 0]);
            s.write_all(&[5, 0]).await.unwrap();
            s.read_exact(&mut hello).await.unwrap();
            assert_eq!(hello, [5, 1, 0]);
            assert_eq!(
                Address::read_from(&mut s).await.unwrap().to_string(),
                "192.0.2.5:8443"
            );
            s.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 1])
                .await
                .unwrap();
            let mut s = tls.accept(s).await.unwrap();
            if method == "tls" {
                assert_eq!(s.read_u16().await.unwrap() as usize, q.len());
            } else {
                let h = read_header(&mut s).await.unwrap();
                assert!(h.starts_with(b"POST /dns-query HTTP/1.1\r\nHost: proxy.invalid:8443"));
            }
            let mut data = vec![0; q.len()];
            s.read_exact(&mut data).await.unwrap();
            assert_eq!(data, q);
            if method == "tls" {
                s.write_u16(reply.len() as u16).await.unwrap();
            } else {
                s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/dns-message\r\nContent-Length: {}\r\n\r\n",reply.len()).as_bytes()).await.unwrap();
            }
            s.write_all(&reply).await.unwrap();
            s.flush().await.unwrap();
        };
        let run = crate::tun::dns(proxy, server.address(), Some(&server), &q);
        let (_, msg) = timeout(Duration::from_secs(5), async {
            tokio::join!(serve, LOCAL_TRUST.scope(roots.clone(), run))
        })
        .await
        .unwrap();
        assert_eq!(msg.unwrap(), reply);
    }
}
