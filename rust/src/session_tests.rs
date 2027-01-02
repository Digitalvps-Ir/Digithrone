use crate::{
    store::Profile,
    transport::{Listener, config},
};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    time::{Duration, timeout},
};

fn profile(protocol: &str, outbound: serde_json::Value) -> Profile {
    Profile {
        id: 1,
        group: 1,
        name: String::new(),
        protocol: protocol.into(),
        country: String::new(),
        outbound: zeroize::Zeroizing::new(outbound.to_string()),
    }
}
async fn mixed(proxy: &Listener) -> TcpStream {
    let mut s = TcpStream::connect(proxy.address).await.unwrap();
    s.write_all(b"CONNECT 10.2.0.2:8080 HTTP/1.1\r\n\r\n")
        .await
        .unwrap();
    let mut reply = [0; 39];
    s.read_exact(&mut reply).await.unwrap();
    assert!(reply.starts_with(b"HTTP/1.1 200"));
    s.write_all(b"ping").await.unwrap();
    s
}
#[tokio::test]
async fn wireguard_tcp_inside_udp() {
    use crate::{
        transport::Backend,
        tunnel::{Options, Stack, tcp_socket},
        wireguard::tests::make_pair,
    };
    timeout(Duration::from_secs(8), async {
        let (a, mut b) = make_pair(true);
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let opts = Options {
            pin: None,
            ip: "10.2.0.1".parse().unwrap(),
            host: "127.0.0.1".into(),
            port: socket.local_addr().unwrap().port(),
            local_port: 0,
            peer: a,
            dns: vec![],
        };
        let server = tokio::spawn(async move {
            let mut stack = Stack::new("10.2.0.2".parse().unwrap(), 1420, &[]).unwrap();
            let mut tcp = tcp_socket();
            tcp.listen(8080).unwrap();
            let handle = stack.sockets.add(tcp);
            let mut buf = vec![0u8; 2048];
            loop {
                let (n, from) = socket.recv_from(&mut buf).await.unwrap();
                let packets = b.receive(from.ip(), &buf[..n]).unwrap();
                for bytes in packets.udp {
                    socket.send_to(&bytes, from).await.unwrap();
                }
                stack.dev.rx.extend(packets.inbound);
                stack.poll();
                let tcp = stack
                    .sockets
                    .get_mut::<smoltcp::socket::tcp::Socket>(handle);
                let done = tcp.can_recv();
                if done {
                    let mut input = [0; 4];
                    assert_eq!(tcp.recv_slice(&mut input).unwrap(), 4);
                    assert_eq!(&input, b"ping");
                    tcp.send_slice(b"pong").unwrap();
                }
                stack.poll();
                for frame in stack.dev.tx.drain(..) {
                    for bytes in b.send(&frame).unwrap().udp {
                        socket.send_to(&bytes, from).await.unwrap();
                    }
                }
                if done {
                    break;
                }
            }
        });
        let proxy = Listener::bind(Backend::WireGuard(Box::new(opts)))
            .await
            .unwrap();
        let mut client = mixed(&proxy).await;
        let mut data = [0; 4];
        client.read_exact(&mut data).await.unwrap();
        assert_eq!(&data, b"pong");
        server.await.unwrap();
        proxy.shutdown().await
    })
    .await
    .unwrap()
}
#[tokio::test]
async fn vless_websocket_fragmented_response() {
    use tokio_tungstenite::{accept_async, tungstenite::Message};
    timeout(Duration::from_secs(5),async{
 let l=TcpListener::bind("127.0.0.1:0").await.unwrap();
 let id="11111111-2222-4333-8444-555555555555";
 let p=profile("xrayvless",json!({"protocol":"vless","settings":{"id":id,"address":"127.0.0.1","port":l.local_addr().unwrap().port(),"encryption":"none"},"streamSettings":{"network":"ws","security":"none","wsSettings":{"path":"/demo"}}}));
 let proxy=Listener::bind(config(&p).unwrap()).await.unwrap();
 let server=tokio::spawn(async move{
    let mut ws=accept_async(l.accept().await.unwrap().0).await.unwrap();
    let req=ws.next().await.unwrap().unwrap().into_data();
    assert!(matches!(marmo_proto::vless::request_progress(&req),marmo_proto::vless::RequestProgress::Complete(_)));
    assert_eq!(ws.next().await.unwrap().unwrap().into_data().as_ref(),b"ping");
    for data in [vec![0],vec![0,b'p',b'o'],vec![b'n',b'g']]{ws.send(Message::Binary(data.into())).await.unwrap()}
 });
 let mut client=mixed(&proxy).await;let mut data=[0;4];client.read_exact(&mut data).await.unwrap();assert_eq!(&data,b"pong");
 server.await.unwrap();proxy.shutdown().await;
 }).await.unwrap()
}
#[test]
fn no_vless_security_downgrade() {
    for (encryption, transport) in [
        ("none", json!({"network":"xhttp","security":"reality"})),
        (
            "required",
            json!({"network":"ws","security":"tls","tlsSettings":{}}),
        ),
        (
            "none",
            json!({"network":"ws","security":"tls","tlsSettings":{"allowInsecure":true}}),
        ),
    ] {
        let p = profile(
            "xrayvless",
            json!({"protocol":"vless","settings":{"id":"11111111-2222-4333-8444-555555555555","address":"127.0.0.1","port":443,"encryption":encryption},"streamSettings":transport}),
        );
        assert!(config(&p).is_err());
    }
}

#[tokio::test]
async fn forward_http_uses_routing_and_strips_proxy_credentials() {
    let target = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = target.local_addr().unwrap();
    let route = crate::routing::Router::load(
        &json!({"rules":[{"action":"route","ip_is_private":true,"outbound":-2}],"final":-1}),
        std::path::Path::new("."),
    )
    .unwrap();
    let cfg=config(&profile("shadowsocks",json!({"type":"shadowsocks","method":"aes-128-gcm","server":"127.0.0.1","server_port":1,"password":"fixture"}))).unwrap();
    let listener = Listener::routed(cfg, Some(route), 0).await.unwrap();
    timeout(Duration::from_secs(3),async{
        let mut c=TcpStream::connect(listener.address).await.unwrap();
        c.write_all(format!("GET http://{addr}/check HTTP/1.1\r\nHost: {addr}\r\nProxy-Authorization: Basic test\r\nProxy-Connection: keep-alive\r\n\r\n").as_bytes()).await.unwrap();
        let(mut r,_)=target.accept().await.unwrap();
        let mut request=Vec::new();
        while !request.ends_with(b"\r\n\r\n"){request.push(r.read_u8().await.unwrap());}
        let header=String::from_utf8(request).unwrap().to_lowercase();
        assert!(header.starts_with("get /check http/1.1\r\n"));
        assert!(!header.contains("proxy-"));
        r.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").await.unwrap();
        let mut status=[0;12];c.read_exact(&mut status).await.unwrap();assert_eq!(&status,b"HTTP/1.1 204");
    }).await.unwrap();
    listener.shutdown().await
}

#[tokio::test]
async fn tun_tcp_packet_roundtrip() {
    use crate::{
        policy::Plan,
        tun::{Ingress, Underlay},
        tunnel::{Stack, tcp_socket},
    };
    use std::{future::Future, io, net::SocketAddr, pin::Pin, sync::Arc};
    struct Isolated;
    impl Underlay for Isolated {
        fn owner(&self, _: SocketAddr, _: SocketAddr) -> Option<String> {
            Some("test.exe".into())
        }
        fn direct<'a>(
            &'a self,
            _: SocketAddr,
            _: Option<&'a str>,
        ) -> Pin<Box<dyn Future<Output = io::Result<TcpStream>> + Send + 'a>> {
            Box::pin(async { panic!("unexpected direct path") })
        }
    }
    timeout(Duration::from_secs(6), async {
        let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let plan = Plan {
            mode: "include".into(),
            selected: vec!["test.exe".into()],
            bindings: vec![],
            vpn: None,
        };
        let mut tun =
            Ingress::start(proxy.local_addr().unwrap(), plan, Arc::new(Isolated), 1420).unwrap();
        let server = tokio::spawn(async move {
            let (mut s, _) = proxy.accept().await.unwrap();
            let mut q = [0; 3];
            s.read_exact(&mut q).await.unwrap();
            assert_eq!(q, [5, 1, 0]);
            s.write_all(&[5, 0]).await.unwrap();
            let mut req = [0; 10];
            s.read_exact(&mut req).await.unwrap();
            assert_eq!(req, [5, 1, 0, 1, 192, 0, 2, 7, 1, 187]);
            s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
            let mut buf = [0; 4];
            s.read_exact(&mut buf).await.unwrap();
            assert_eq!(&buf, b"ping");
            s.write_all(b"pong").await.unwrap();
        });
        let mut client = Stack::new("10.2.0.1".parse().unwrap(), 1420, &[]).unwrap();
        let mut tcp = tcp_socket();
        tcp.connect(
            client.iface.context(),
            (std::net::Ipv4Addr::new(192, 0, 2, 7), 443),
            53000,
        )
        .unwrap();
        let handle = client.sockets.add(tcp);
        let mut sent = false;
        loop {
            client.poll();
            let s = client
                .sockets
                .get_mut::<smoltcp::socket::tcp::Socket>(handle);
            if s.can_send() && !sent {
                s.send_slice(b"ping").unwrap();
                sent = true
            }
            if s.can_recv() {
                let mut data = [0; 4];
                s.recv_slice(&mut data).unwrap();
                assert_eq!(&data, b"pong");
                break;
            }
            client.poll();
            for frame in client.dev.tx.drain(..) {
                tun.packets.send(frame).await.unwrap()
            }
            if let Ok(Some(Ok(frame))) =
                timeout(Duration::from_millis(10), tun.packets.next()).await
            {
                client.dev.rx.push_back(frame)
            }
        }
        server.await.unwrap();
        tun.shutdown().await;
    })
    .await
    .unwrap()
}
#[tokio::test]
async fn wireguard_datagram_inside_udp() {
    wireguard_udp_case(false).await
}
#[tokio::test]
async fn wireguard_socks_domain_resolves_inside_tunnel() {
    wireguard_udp_case(true).await
}
async fn wireguard_udp_case(domain: bool) {
    use crate::{
        transport::Backend,
        tunnel::{Options, Stack, udp_socket},
        wireguard::tests::make_pair,
    };
    timeout(Duration::from_secs(8), async {
        let (a, mut b) = make_pair(true);
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let opts = Options {
            pin: None,
            ip: "10.2.0.1".parse().unwrap(),
            host: "127.0.0.1".into(),
            port: socket.local_addr().unwrap().port(),
            local_port: 0,
            peer: a,
            dns: vec!["10.2.0.2".parse().unwrap()],
        };
        let server = tokio::spawn(async move {
            let mut stack = Stack::new("10.2.0.2".parse().unwrap(), 1420, &[]).unwrap();
            let mut udp = udp_socket();
            udp.bind(8080).unwrap();
            let handle = stack.sockets.add(udp);
            let mut resolver = udp_socket();
            resolver.bind(53).unwrap();
            let resolver = stack.sockets.add(resolver);
            let mut queried = false;
            let mut buf = vec![0u8; 2048];
            loop {
                let (n, from) = socket.recv_from(&mut buf).await.unwrap();
                let packets = b.receive(from.ip(), &buf[..n]).unwrap();
                for bytes in packets.udp {
                    socket.send_to(&bytes, from).await.unwrap();
                }
                stack.dev.rx.extend(packets.inbound);
                stack.poll();
                let dns = stack
                    .sockets
                    .get_mut::<smoltcp::socket::udp::Socket>(resolver);
                if dns.can_recv() {
                    let (data, from) = dns.recv().unwrap();
                    assert!(domain);
                    assert!(data.ends_with(b"\x04test\x07invalid\0\0\x01\0\x01"));
                    let mut answer = data.to_vec();
                    answer[2..4].copy_from_slice(&[0x81, 0x80]);
                    answer[6..8].copy_from_slice(&[0, 1]);
                    answer
                        .extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 10, 2, 0, 2]);
                    dns.send_slice(&answer, from.endpoint).unwrap();
                    queried = true;
                }
                let udp = stack
                    .sockets
                    .get_mut::<smoltcp::socket::udp::Socket>(handle);
                let done = udp.can_recv();
                if done {
                    let (data, from) = udp.recv().unwrap();
                    assert_eq!(queried, domain);
                    assert_eq!(data, b"ping");
                    udp.send_slice(b"pong", from.endpoint).unwrap();
                }
                stack.poll();
                for frame in stack.dev.tx.drain(..) {
                    for bytes in b.send(&frame).unwrap().udp {
                        socket.send_to(&bytes, from).await.unwrap();
                    }
                }
                if done {
                    break;
                }
            }
        });
        let proxy = Listener::bind(Backend::WireGuard(Box::new(opts)))
            .await
            .unwrap();
        if domain {
            let mut ctl = TcpStream::connect(proxy.address).await.unwrap();
            let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let [a, b] = udp.local_addr().unwrap().port().to_be_bytes();
            ctl.write_all(&[5, 1, 0, 5, 3, 0, 1, 0, 0, 0, 0, a, b])
                .await
                .unwrap();
            let mut reply = [0; 12];
            ctl.read_exact(&mut reply).await.unwrap();
            let port = u16::from_be_bytes([reply[10], reply[11]]);
            udp.send_to(
                b"\0\0\0\x03\x0ctest.invalid\x1f\x90ping",
                ("127.0.0.1", port),
            )
            .await
            .unwrap();
            let mut bytes = [0; 64];
            let n = udp.recv(&mut bytes).await.unwrap();
            assert_eq!(&bytes[..n], b"\0\0\0\x03\x0ctest.invalid\x1f\x90pong");
        } else {
            let data = proxy
                .check_udp("10.2.0.2:8080".parse().unwrap(), b"ping".to_vec())
                .await
                .unwrap();
            assert_eq!(&data, b"pong");
        }
        server.await.unwrap();
        proxy.shutdown().await
    })
    .await
    .unwrap()
}
