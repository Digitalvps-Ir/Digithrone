//! Explicit isolated Windows Sandbox test. No production data is loaded.
#[cfg(windows)]
mod lab {
    use digithrone::{device::Device, policy::Plan, tun::Ingress, uplink::WindowsUnderlay};
    use std::{io, sync::Arc, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream, UdpSocket},
    };
    const QUERY: &[u8] =
        b"\x55\x22\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x05probe\x05local\x00\x00\x01\x00\x01";
    async fn accept(proxy: &TcpListener, port: u16) -> io::Result<TcpStream> {
        let (mut peer, _) = proxy.accept().await?;
        // A test-only VLESS peer validates the entire CONNECT request, including the
        // original IP and port. The VM has no uplink, credentials or profile store.
        let mut header = [0u8; 26];
        peer.read_exact(&mut header).await?;
        if header[..18]
            != [
                0, 0x11, 0x11, 0x11, 0x11, 0x22, 0x22, 0x43, 0x33, 0x84, 0x44, 0x55, 0x55, 0x55,
                0x55, 0x55, 0x55, 0,
            ]
            || header[18] != if port == 443 { 2 } else { 1 }
            || header[19..21] != port.to_be_bytes()
            || header[21..] != [1, 198, 51, 100, 8]
        {
            return Err(io::Error::other("Unexpected VLESS header or destination"));
        }
        peer.write_all(&[0, 0]).await?;
        Ok(peer)
    }
    async fn synthetic(proxy: &TcpListener) -> io::Result<()> {
        const LOOKUP:&[u8]=b"\x55\x22\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x05probe\x07invalid\x00\x00\x01\x00\x01";
        let dns = UdpSocket::bind("192.0.2.1:0").await?;
        dns.connect("198.51.100.7:53").await?;
        dns.send(LOOKUP).await?;
        let mut data = [0; 512];
        let n = dns.recv(&mut data).await?;
        if n < LOOKUP.len() + 16
            || data[..2] != [0x55, 0x22]
            || data[6..8] != [0, 1]
            || data[n - 4] != 198
            || !matches!(data[n - 3], 18 | 19)
        {
            return Err(io::Error::other("Synthetic DNS answer mismatch"));
        }
        let ip = std::net::Ipv4Addr::new(data[n - 4], data[n - 3], data[n - 2], data[n - 1]);
        let socket = UdpSocket::bind("192.0.2.1:0").await?;
        socket.connect((ip, 443)).await?;
        socket.send(b"PING").await?;
        let (mut peer, _) = proxy.accept().await?;
        let mut header = [0; 36];
        peer.read_exact(&mut header).await?;
        if header[18..23] != [2, 1, 187, 2, 13]
            || &header[23..] != b"probe.invalid"
            || peer.read_u16().await? != 4
            || peer.read_u32().await? != u32::from_be_bytes(*b"PING")
        {
            return Err(io::Error::other(
                "Synthetic IP reached upstream or changed UDP target",
            ));
        }
        peer.write_all(b"\0\0\0\x04PONG").await?;
        if socket.recv(&mut data).await? != 4 || &data[..4] != b"PONG" {
            return Err(io::Error::other("Synthetic UDP reply source mismatch"));
        }
        println!("FakeIP + UDP domain + Split + VLESS reply PASS");
        Ok(())
    }
    async fn test(proxy: &TcpListener) -> io::Result<()> {
        let responder = async {
            let mut s = accept(proxy, 8443).await?;
            let mut data = [0; 4];
            s.read_exact(&mut data).await?;
            if data != *b"ping" {
                return Err(io::ErrorKind::InvalidData.into());
            }
            s.write_all(b"pong").await?;
            s.shutdown().await
        };
        let request = async {
            let mut client = TcpStream::connect("198.51.100.8:8443").await?;
            client.write_all(b"ping").await?;
            let mut data = [0; 4];
            client.read_exact(&mut data).await?;
            if data != *b"pong" {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Ok(())
        };
        tokio::try_join!(responder, request)?;
        println!("TCP + Split include + VLESS PASS");
        let responder = async {
            let mut peer = accept(proxy, 5353).await?;
            if peer.read_u16().await? as usize != QUERY.len() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut data = vec![0; QUERY.len()];
            peer.read_exact(&mut data).await?;
            if data != QUERY {
                return Err(io::ErrorKind::InvalidData.into());
            }
            data[2] = 0x81;
            data[3] = 0x83;
            peer.write_u16(data.len() as u16).await?;
            peer.write_all(&data).await
        };
        let request = async {
            let socket = UdpSocket::bind("192.0.2.1:0").await?;
            socket.connect("198.51.100.7:53").await?;
            socket.send(QUERY).await?;
            let mut bytes = [0; 512];
            let n = socket.recv(&mut bytes).await?;
            if n != QUERY.len() || bytes[..4] != [0x55, 0x22, 0x81, 0x83] {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Ok(())
        };
        tokio::try_join!(responder, request)?;
        println!("UDP DNS to custom TCP resolver via VLESS PASS");
        let socket = UdpSocket::bind("192.0.2.1:0").await?;
        socket.connect("198.51.100.8:443").await?;
        let responder = async {
            let mut s = accept(proxy, 443).await?;
            for n in [19usize, 1200, 91, 1370, 4096] {
                if s.read_u16().await? as usize != n {
                    return Err(io::Error::other("Lost datagram boundary"));
                }
                let mut packet = vec![0; n];
                s.read_exact(&mut packet).await?;
                if !packet.iter().all(|v| *v == n as u8) {
                    return Err(io::Error::other("Wrong UDP data"));
                }
                packet[0] ^= 255;
                s.write_u16(n as u16).await?;
                s.write_all(&packet).await?;
            }
            Ok::<(), io::Error>(())
        };
        let request = async {
            for n in [19usize, 1200, 91, 1370, 4096] {
                socket.send(&vec![n as u8; n]).await?;
            }
            let mut buf = [0; 4300];
            for n in [19usize, 1200, 91, 1370, 4096] {
                if socket.recv(&mut buf).await? != n
                    || buf[0] != !(n as u8)
                    || buf[1..n].iter().any(|b| *b != n as u8)
                {
                    return Err(io::Error::other("UDP response mismatch"));
                }
            }
            Ok::<(), io::Error>(())
        };
        tokio::try_join!(responder, request)?;
        println!("UDP + owner + Split include + VLESS x5 including 4096-byte UDP PASS");
        let denied = UdpSocket::bind("192.0.2.1:0").await?;
        denied.send_to(b"blocked", "198.51.100.9:443").await?;
        if tokio::time::timeout(Duration::from_millis(450), proxy.accept())
            .await
            .is_ok()
        {
            return Err(io::Error::other("Blocked destination reached VLESS"));
        }
        println!("UDP reject PASS");
        synthetic(proxy).await
    }
    fn routes_gone() -> io::Result<()> {
        for _ in 0..50 {
            if digithrone::routes::check_conflict().is_ok() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(io::Error::other("Adapter cleanup incomplete"))
    }
    // Test-only peer on guest loopback. A disposable credential and public certificate
    // fingerprint come from the offline guest, never from a saved desktop profile.
    async fn test_quic() -> io::Result<()> {
        use digithrone::{
            import::profiles,
            transport::{Listener, config},
        };
        use zeroize::Zeroizing;
        let password = Zeroizing::new(std::env::var("DT_LAB_AUTH").map_err(io::Error::other)?);
        let pin = std::env::var("DT_LAB_PIN").map_err(io::Error::other)?;
        if password.len() != 32
            || !password.bytes().all(|v| v.is_ascii_hexdigit())
            || pin.len() != 64
            || !pin.bytes().all(|v| v.is_ascii_hexdigit())
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let tcp = TcpListener::bind("127.0.0.1:0").await?;
        let udp = UdpSocket::bind("127.0.0.1:0").await?;
        for valid in [false, true] {
            let fingerprint = if valid { pin.clone() } else { "0".repeat(64) };
            let link = Zeroizing::new(format!(
                "hy2://{}@127.0.0.1:29126/?sni=localhost&pinSHA256={fingerprint}",
                password.as_str()
            ));
            let list = profiles(&link, "sandbox").map_err(io::Error::other)?;
            let l = Listener::bind(config(&list[0]).map_err(io::Error::other)?).await?;
            let mut s = TcpStream::connect(l.address).await?;
            let address = tcp.local_addr()?;
            s.write_all(
                format!("CONNECT {address} HTTP/1.1\r\nHost: {address}\r\n\r\n").as_bytes(),
            )
            .await?;
            let mut header = Vec::new();
            while !header.ends_with(b"\r\n\r\n") && header.len() < 512 {
                header.push(s.read_u8().await?)
            }
            if !valid {
                if !header.starts_with(b"HTTP/1.1 502") {
                    return Err(io::Error::other("Untrusted QUIC certificate accepted"));
                }
                l.shutdown().await;
                println!("Hysteria2 wrong pin refused PASS");
                continue;
            }
            if !header.starts_with(b"HTTP/1.1 200") {
                return Err(io::Error::other("QUIC listener rejected local test"));
            }
            s.write_all(b"PING").await?;
            let (mut peer, _) = tcp.accept().await?;
            let mut buf = [0; 4];
            peer.read_exact(&mut buf).await?;
            if buf != *b"PING" {
                return Err(io::ErrorKind::InvalidData.into());
            }
            peer.write_all(b"PONG").await?;
            s.read_exact(&mut buf).await?;
            if buf != *b"PONG" {
                return Err(io::ErrorKind::InvalidData.into());
            }
            println!("Hysteria2 authenticated TCP round trip PASS");
            let respond = async {
                let mut packet = [0; 16];
                let (n, sender) = udp.recv_from(&mut packet).await?;
                if &packet[..n] != b"PROBE" {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                udp.send_to(b"REPLY", sender).await?;
                Ok::<_, io::Error>(())
            };
            let mut remote = udp.local_addr()?;
            remote.set_ip(std::net::Ipv4Addr::new(198, 51, 100, 40).into());
            let (_, reply) = tokio::try_join!(respond, l.check_udp(remote, b"PROBE".to_vec()))?;
            if reply != b"REPLY" {
                return Err(io::ErrorKind::InvalidData.into());
            }
            println!("Hysteria2 authenticated UDP round trip PASS");
            l.shutdown().await
        }
        Ok(())
    }
    pub async fn run() -> io::Result<()> {
        let mode = std::env::args().nth(1);
        if mode.as_deref() == Some("--verify-driver") {
            digithrone::device::driver()?;
            println!("Wintun library PASS");
            return Ok(());
        }
        if mode.as_deref() == Some("--sandbox-quic") {
            digithrone::routes::require_isolated_lab()?;
            return tokio::time::timeout(Duration::from_secs(30), test_quic()).await?;
        }
        if mode.as_deref() != Some("--sandbox-test") {
            return Err(io::Error::other(
                "Use --verify-driver or --sandbox-test inside an isolated VM",
            ));
        }
        digithrone::routes::require_isolated_lab()?;
        let proxy = TcpListener::bind("127.0.0.1:0").await?;
        let link = format!(
            "vless://11111111-2222-4333-8444-555555555555@127.0.0.1:{}?type=tcp&security=none&encryption=none#sandbox",
            proxy.local_addr()?.port()
        );
        let profiles = digithrone::import::profiles(&link, "sandbox").map_err(io::Error::other)?;
        let backend = digithrone::transport::config(&profiles[0]).map_err(io::Error::other)?;
        let listener = digithrone::transport::Listener::bind(backend).await?;
        let plan = Plan {
            vpn: None,
            mode: "include".into(),
            selected: vec!["tunlab.exe".into()],
            bindings: vec![],
        };
        let rules = serde_json::json!({"rules":[{"action":"reject","ip_cidr":["198.51.100.9/32"]}],"final":-1});
        let mut router = digithrone::routing::Router::load(&rules, std::path::Path::new("."))
            .map_err(io::Error::other)?;
        // A different original IP and port must be preserved on the client-facing reply.
        router
            .dns
            .edit(3, "198.51.100.8:5353")
            .map_err(io::Error::other)?;
        router.dns.fake_ip = true;
        let ingress = Ingress::connected(
            &listener,
            plan,
            Arc::new(WindowsUnderlay::inspect_only()),
            1380,
            Some(router),
        )?;
        let device = Device::capture(ingress)?;
        println!("Wintun opened index {} MTU 1380", device.index);
        assert!(digithrone::routes::check_conflict().is_err());
        tokio::time::sleep(Duration::from_secs(2)).await;
        let result = tokio::time::timeout(Duration::from_secs(12), test(&proxy)).await;
        device.shutdown().await?;
        listener.shutdown().await;
        crate::lab::routes_gone()?;
        println!("Packet workers stopped, IPv4 routes restored");
        result?
    }
}
#[cfg(windows)]
#[tokio::main(worker_threads = 2)]
async fn main() -> std::io::Result<()> {
    lab::run().await
}
#[cfg(not(windows))]
fn main() {
    eprintln!("This test requires Windows Sandbox.")
}
