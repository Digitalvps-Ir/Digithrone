use super::*;
use serde_json::json;
use simple_dns::{Packet, rdata::RData};
use std::net::IpAddr;
use tokio::net::TcpListener;

struct Driver(SocketAddr);
impl Underlay for Driver {
    fn owner(&self, _: SocketAddr, _: SocketAddr) -> Option<String> {
        Some("lab.exe".into())
    }
    fn direct<'a>(
        &'a self,
        remote: SocketAddr,
        _: Option<&'a str>,
    ) -> Pin<Box<dyn Future<Output = io::Result<TcpStream>> + Send + 'a>> {
        assert_eq!(remote, "192.0.2.9:80".parse().unwrap());
        Box::pin(TcpStream::connect(self.0))
    }
}
fn apps(endpoint: SocketAddr) -> Apps {
    Apps {
        policy: Plan {
            bindings: vec![],
            vpn: None,
            selected: vec![],
            mode: "off".into(),
        },
        driver: Arc::new(Driver(endpoint)),
    }
}
fn rules() -> Router {
    Router::load(&json!({"final":-1,"rules":[{"action":"reject","domain_suffix":"deny.test"},{"action":"route","outbound":-2,"domain":"web.test"},{"action":"reject","ip_cidr":"192.0.2.123"}]}),std::path::Path::new(".")).unwrap()
}
fn query(host: &str) -> Vec<u8> {
    let mut v = vec![0, 12, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for part in host.split('.') {
        v.push(part.len() as u8);
        v.extend_from_slice(part.as_bytes());
    }
    v.extend_from_slice(&[0, 0, 1, 0, 1]);
    v
}
fn answer(raw: &[u8]) -> IpAddr {
    let p = Packet::parse(raw).unwrap();
    let RData::A(ref a) = p.answers[0].rdata else {
        panic!()
    };
    IpAddr::V4(a.address.into())
}

#[tokio::test]
async fn split_request_uses_domain_route_and_replays_original_bytes_once() {
    let mut r = rules();
    r.dns.sniff = true;
    let sink = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let driver = apps(sink.local_addr().unwrap());
    let local = "192.0.2.15:5151".parse().unwrap();
    let remote = "192.0.2.9:80".parse().unwrap();
    let proxy = "127.0.0.1:1".parse().unwrap();
    let (mut client, mut flow) = tokio::io::duplex(8192);
    let server = async {
        let (mut stream, _) = sink.accept().await.unwrap();
        let mut b = Vec::new();
        stream.read_to_end(&mut b).await.unwrap();
        assert_eq!(b, b"GET / HTTP/1.1\r\nHost: web.test\r\n\r\nbody");
        stream.write_all(b"OK").await.unwrap();
    };
    let relay = async {
        handle_tcp(&mut flow, &driver, proxy, local, remote, Some(&r))
            .await
            .unwrap()
    };
    let run = async {
        client.write_all(b"GET / HTTP/1.1\r\nHo").await.unwrap();
        tokio::task::yield_now().await;
        client.write_all(b"st: web.test\r\n\r\nbody").await.unwrap();
        client.shutdown().await.unwrap();
        let mut data = [0; 2];
        client.read_exact(&mut data).await.unwrap();
        assert_eq!(&data, b"OK")
    };
    timeout(Duration::from_secs(3), async {
        tokio::join!(server, relay, run);
    })
    .await
    .unwrap();
    assert_eq!(
        r.hinted("192.0.2.123:80".parse().unwrap(), Some("web.test"), 1),
        PathChoice::Block
    );
    assert_eq!(r.hinted(remote, Some("deny.test"), 2), PathChoice::Block);
}
#[tokio::test]
async fn synthetic_dns_over_tcp_preserves_domain_and_refuses_unknown_addresses() {
    let mut r = rules();
    r.dns.fake_ip = true;
    let q = query("allowed.test");
    let dummy = "127.0.0.1:1".parse().unwrap();
    let resolver = r.dns.handler("192.0.2.53:53".parse().unwrap()).unwrap();
    let (mut client, mut flow) = tokio::io::duplex(2048);
    let dns = async {
        client.write_u16(q.len() as u16).await.unwrap();
        client.write_all(&q).await.unwrap();
        let mut data = vec![0; client.read_u16().await.unwrap() as usize];
        client.read_exact(&mut data).await.unwrap();
        client.shutdown().await.unwrap();
        answer(&data)
    };
    let (_, ip) = tokio::join!(dns_tcp(&mut flow, dummy, &resolver, Some(&r)), dns);
    assert!(reserved(ip));
    assert_eq!(ip, answer(&r.names.synthesize(&q).unwrap().unwrap()));
    assert_eq!(r.names.mapped(ip).unwrap(), "allowed.test");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let aa = apps(dummy);
    let proxy = listener.local_addr().unwrap();
    let serve = async {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut greeting = [0; 3];
        s.read_exact(&mut greeting).await.unwrap();
        s.write_all(&[5, 0]).await.unwrap();
        let mut header = [0; 5];
        s.read_exact(&mut header).await.unwrap();
        assert_eq!(&header[..4], &[5, 1, 0, 3]);
        let mut name = vec![0; header[4] as usize];
        s.read_exact(&mut name).await.unwrap();
        assert_eq!(&name, b"allowed.test");
        assert_eq!(s.read_u16().await.unwrap(), 443);
        s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
    };
    timeout(Duration::from_secs(3), async {
        let (result, _) = tokio::join!(aa.dial(proxy, dummy, (ip, 443).into(), Some(&r)), serve);
        result.unwrap();
    })
    .await
    .unwrap();
    assert!(
        aa.dial(dummy, dummy, "198.18.0.0:80".parse().unwrap(), Some(&r))
            .await
            .is_err()
    );
    let blocked = answer(&r.names.synthesize(&query("deny.test")).unwrap().unwrap());
    assert_eq!(
        aa.dial(dummy, dummy, (blocked, 80).into(), Some(&r))
            .await
            .unwrap_err()
            .kind(),
        io::ErrorKind::PermissionDenied
    );
    assert!(
        r.names
            .synthesize(&query("printer.local"))
            .unwrap()
            .is_none()
    );
}
#[test]
fn reverse_mapping_rejects_mismatches_and_shared_addresses() {
    let r = rules();
    let ip = "192.0.2.60".parse().unwrap();
    for h in ["web.test", "other.test"] {
        let q = query(h);
        let mut reply = q.clone();
        reply[2] = 0x81;
        reply[3] = 0x80;
        reply[7] = 1;
        reply.extend_from_slice(&[192, 12, 0, 1, 0, 1, 0, 0, 0, 30, 0, 4, 192, 0, 2, 60]);
        r.names.observe(&query("wrong.test"), &reply);
        if h == "web.test" {
            assert!(r.names.observed(ip).is_none())
        }
        r.names.observe(&q, &reply);
        if h == "web.test" {
            assert_eq!(r.names.observed(ip).as_deref(), Some(h))
        }
    }
    assert!(r.names.observed(ip).is_none());
}
