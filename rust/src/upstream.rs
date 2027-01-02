//! Outbound gateways only. Routing, interface binding and traffic accounting
//! remain in the common listener. A failed handshake never dials the target.
#[cfg(test)]
mod tests;
use crate::{
    datagram::Channel,
    egress::Egress,
    profile_edit::valid_host,
    store::{Profile, Result},
    stream::Pipe,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
use sha2::{Digest, Sha224};
use shadowsocks::relay::socks5::Address;
use std::{io, net::SocketAddr, sync::Arc, time::Duration};
use tokio::io::AsyncWrite;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};
use tokio_rustls::{
    TlsConnector,
    rustls::{ClientConfig, RootCertStore, pki_types::ServerName},
};
use zeroize::Zeroizing;
const BAD: &str = "تنظیمات پروکسی یا نوع ارتباط پشتیبانی نمی‌شود";
fn bad() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
#[cfg(windows)]
mod hy2;
enum Kind {
    #[cfg(windows)]
    Hysteria,
    Socks,
    Http,
    Trojan,
}
pub struct Gateway {
    #[cfg(windows)]
    quic_pool: hy2::Pool,
    #[cfg(windows)]
    quic_pin: Option<[u8; 32]>,
    host: String,
    port: u16,
    kind: Kind,
    exit: Option<Box<Gateway>>,
    tls: Option<String>,
    user: Zeroizing<String>,
    pass: Zeroizing<String>,
}
fn check_target(a: &Address) -> io::Result<()> {
    if a.port() == 0 {
        return Err(bad());
    }
    if let Address::DomainNameAddress(name, _) = a {
        let n = name.strip_suffix('.').unwrap_or(name);
        if n.trim() != n || n.parse::<std::net::Ipv6Addr>().is_ok() || valid_host(n).is_err() {
            return Err(bad());
        }
    }
    Ok(())
}
pub(crate) async fn tls_stream<T: AsyncRead + AsyncWrite + Unpin>(
    sock: T,
    name: &str,
    alpn: &[&[u8]],
) -> io::Result<tokio_rustls::client::TlsStream<T>> {
    let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    #[cfg(all(test, target_os = "linux"))]
    let roots = tests::LOCAL_TRUST.try_with(Clone::clone).unwrap_or(roots);
    #[allow(deprecated)]
    let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
    let mut tls = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| bad())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
    TlsConnector::from(Arc::new(tls))
        .connect(
            ServerName::try_from(name.to_owned()).map_err(|_| bad())?,
            sock,
        )
        .await
}
// Never consume bytes following the first header (the tunneled protocol may
// already be speaking). Limit both the number of fields and total bytes.
pub(crate) async fn read_header<R: AsyncRead + Unpin>(s: &mut R) -> io::Result<Vec<u8>> {
    let mut head = Vec::with_capacity(256);
    while head.len() < 8192 {
        head.push(s.read_u8().await?);
        if head.ends_with(b"\r\n\r\n") {
            return Ok(head);
        }
    }
    Err(bad())
}
impl Gateway {
    pub(crate) fn parse(p: &Profile) -> Result<Self> {
        let v: Value = serde_json::from_str(&p.outbound).map_err(|_| BAD)?;
        if p.protocol == "chain" {
            let mut first = v;
            let fields = first.as_object_mut().ok_or(BAD)?;
            let second = fields.remove("exit").ok_or(BAD)?;
            let a = fields.remove("entry_protocol").ok_or(BAD)?;
            let b = fields.remove("exit_protocol").ok_or(BAD)?;
            let gateway = |v: Value, kind: Value| -> Result<Self> {
                let kind = kind.as_str().ok_or(BAD)?;
                if !matches!(kind, "socks" | "http" | "https" | "trojan") {
                    return Err(BAD);
                }
                Self::parse(&Profile {
                    id: 0,
                    group: 0,
                    country: String::new(),
                    name: String::new(),
                    protocol: kind.into(),
                    outbound: Zeroizing::new(v.to_string()),
                })
            };
            let mut entry = gateway(first, a)?;
            let exit = gateway(second, b)?;
            if entry.host == exit.host && entry.port == exit.port {
                return Err(BAD);
            }
            entry.exit = Some(Box::new(exit));
            return Ok(entry);
        }
        let d = v.as_object().ok_or(BAD)?;
        let kind = match p.protocol.as_str() {
            "socks"
                if v["type"] == "socks" && (!d.contains_key("version") || v["version"] == "5") =>
            {
                Kind::Socks
            }
            "http" | "https" if v["type"] == "http" => Kind::Http,
            #[cfg(windows)]
            "hysteria2" if v["type"] == "hysteria2" => Kind::Hysteria,
            "trojan" if v["type"] == "trojan" => Kind::Trojan,
            _ => return Err(BAD),
        };
        if d.keys().any(|k| {
            !matches!(
                k.as_str(),
                "type" | "server" | "server_port" | "username" | "password" | "tls" | "tag"
            ) && !(k == "version" && matches!(kind, Kind::Socks))
                && !(k == "pin_sha256" && p.protocol == "hysteria2")
        }) {
            return Err(BAD);
        }
        let f = crate::profile_edit::read(p)?;
        let host = valid_host(&f.host).map_err(|_| BAD)?;
        let field = |k: &str| -> Result<Zeroizing<String>> {
            let s = match d.get(k) {
                Some(value) => value.as_str().ok_or(BAD)?,
                None => "",
            };
            if s.len() > 4096 || s.chars().any(char::is_control) {
                return Err(BAD);
            }
            Ok(Zeroizing::new(s.to_owned()))
        };
        let user = field("username")?;
        let pass = field("password")?;
        match kind {
            #[cfg(windows)]
            Kind::Hysteria
                if !user.is_empty() || pass.is_empty() || pass.trim() != pass.as_str() =>
            {
                return Err(BAD);
            }
            Kind::Trojan if !user.is_empty() || pass.is_empty() => return Err(BAD),
            Kind::Http if user.contains(':') => return Err(BAD),
            Kind::Socks if user.len() > 255 || pass.len() > 255 => return Err(BAD),
            _ => (),
        }
        if matches!(kind, Kind::Socks | Kind::Http) && user.is_empty() != pass.is_empty() {
            return Err(BAD);
        }
        let tls = if let Some(tls) = d.get("tls") {
            if matches!(kind, Kind::Socks)
                || tls["enabled"] != true
                || tls.get("insecure").is_some_and(|x| x != false)
                || tls
                    .as_object()
                    .ok_or(BAD)?
                    .keys()
                    .any(|k| !matches!(k.as_str(), "enabled" | "server_name" | "insecure"))
            {
                return Err(BAD);
            }
            let name = match tls.get("server_name") {
                None => host.clone(),
                Some(v) => valid_host(v.as_str().ok_or(BAD)?).map_err(|_| BAD)?,
            };
            ServerName::try_from(name.as_str()).map_err(|_| BAD)?;
            Some(name)
        } else if matches!(p.protocol.as_str(), "trojan" | "https" | "hysteria2") {
            return Err(BAD);
        } else {
            None
        };
        Ok(Self {
            #[cfg(windows)]
            quic_pool: Default::default(),
            #[cfg(windows)]
            quic_pin: d
                .get("pin_sha256")
                .map(|v| {
                    let pin = v.as_str().ok_or(BAD)?;
                    if pin.len() != 64 || !pin.is_ascii() {
                        return Err(BAD);
                    }
                    let mut out = [0; 32];
                    for (i, b) in out.iter_mut().enumerate() {
                        *b = u8::from_str_radix(&pin[i * 2..i * 2 + 2], 16).map_err(|_| BAD)?
                    }
                    Ok(out)
                })
                .transpose()?,
            host,
            port: f.port,
            kind,
            exit: None,
            tls,
            user,
            pass,
        })
    }
    #[cfg(windows)]
    pub(crate) fn set_address(&mut self, ip: std::net::IpAddr) {
        self.host = ip.to_string();
    }
    async fn socket(&self, link: &Egress) -> io::Result<TcpStream> {
        let s = link.tcp(&self.host, self.port).await?;
        s.set_nodelay(true)?;
        Ok(s)
    }
    async fn socks<T: AsyncRead + AsyncWrite + Unpin>(
        &self,
        mut s: T,
        dest: &Address,
        cmd: u8,
    ) -> io::Result<(T, Address)> {
        let method = if self.user.is_empty() { 0 } else { 2 };
        s.write_all(&[5, 1, method]).await?;
        if s.read_u16().await? != 0x500 + method as u16 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if method == 2 {
            let mut auth = Zeroizing::new(vec![1, self.user.len() as u8]);
            auth.extend_from_slice(self.user.as_bytes());
            auth.push(self.pass.len() as u8);
            auth.extend_from_slice(self.pass.as_bytes());
            s.write_all(&auth).await?;
            if s.read_u16().await? != 0x100 {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
        let mut req = vec![5, cmd, 0];
        dest.write_to_buf(&mut req);
        s.write_all(&req).await?;
        let mut hdr = [0; 3];
        s.read_exact(&mut hdr).await?;
        if hdr != [5, 0, 0] {
            return Err(io::ErrorKind::ConnectionRefused.into());
        }
        let bind = Address::read_from(&mut s).await.map_err(|_| bad())?;
        Ok((s, bind))
    }
    fn trojan_request(&self, dest: &Address, cmd: u8) -> Zeroizing<Vec<u8>> {
        let mut buf =
            Zeroizing::new(format!("{:x}\r\n", Sha224::digest(self.pass.as_bytes())).into_bytes());
        buf.push(cmd);
        dest.write_to_buf(&mut *buf);
        buf.extend_from_slice(b"\r\n");
        buf
    }
    async fn session(&self, dest: &Address, link: &Egress, cmd: u8) -> io::Result<Pipe> {
        check_target(dest)?;
        let socket: Pipe = Box::new(self.socket(link).await?);
        if let Some(exit) = self.exit.as_ref() {
            if cmd != 1 {
                return Err(io::ErrorKind::Unsupported.into());
            }
            let hop = match exit.host.parse() {
                Ok(ip) => Address::SocketAddress(SocketAddr::new(ip, exit.port)),
                Err(_) => Address::DomainNameAddress(exit.host.clone(), exit.port),
            };
            let pipe = self.handshake(socket, &hop, 1).await?;
            return exit.handshake(pipe, dest, 1).await;
        }
        self.handshake(socket, dest, cmd).await
    }
    async fn handshake(&self, sock: Pipe, dest: &Address, cmd: u8) -> io::Result<Pipe> {
        check_target(dest)?;
        if matches!(self.kind, Kind::Socks) {
            return Ok(self.socks(sock, dest, cmd).await?.0);
        }
        let mut stream: Pipe = if let Some(name) = &self.tls {
            Box::new(
                tls_stream(
                    sock,
                    name,
                    if matches!(self.kind, Kind::Http) {
                        &[b"http/1.1"]
                    } else {
                        &[]
                    },
                )
                .await?,
            )
        } else {
            sock
        };
        if matches!(self.kind, Kind::Trojan) {
            stream.write_all(&self.trojan_request(dest, cmd)).await?;
        } else {
            let mut req = Zeroizing::new(format!("CONNECT {dest} HTTP/1.1\r\nHost: {dest}\r\n"));
            if !self.user.is_empty() {
                let pair = Zeroizing::new(format!("{}:{}", self.user.as_str(), self.pass.as_str()));
                req.push_str("Proxy-Authorization: Basic ");
                STANDARD.encode_string(pair.as_bytes(), &mut req);
                req.push_str("\r\n");
            }
            req.push_str("\r\n");
            stream.write_all(req.as_bytes()).await?;
            stream.flush().await?;
            let head = read_header(&mut stream).await?;
            let mut headers = [httparse::EMPTY_HEADER; 64];
            let mut res = httparse::Response::new(&mut headers);
            if !res.parse(&head).map_err(|_| bad())?.is_complete()
                || !matches!(res.code, Some(200..=299))
            {
                return Err(io::ErrorKind::ConnectionRefused.into());
            }
        }
        stream.flush().await?;
        Ok(stream)
    }
    pub(crate) async fn open(&self, dest: &Address, link: &Egress) -> io::Result<Pipe> {
        #[cfg(windows)]
        if matches!(self.kind, Kind::Hysteria) {
            check_target(dest)?;
            return self.hy_tcp(dest, link).await;
        }
        self.session(dest, link, 1).await
    }
    pub(crate) async fn udp(
        &self,
        dest: &Address,
        link: &Egress,
        mut channel: Channel,
    ) -> io::Result<()> {
        check_target(dest)?;
        if self.exit.is_some() {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let limit = Duration::from_secs(12);
        match self.kind {
            #[cfg(windows)]
            Kind::Hysteria => return self.hy_udp(dest, link, channel).await,
            Kind::Http => return Err(io::ErrorKind::Unsupported.into()),
            Kind::Trojan => {
                let stream = timeout(limit, self.session(dest, link, 3)).await??;
                return trojan_packets(dest, stream, channel).await;
            }
            Kind::Socks => (),
        }
        let any = Address::SocketAddress(SocketAddr::from(([0, 0, 0, 0], 0)));
        let (mut control, addr) = timeout(limit, async {
            self.socks(self.socket(link).await?, &any, 3).await
        })
        .await??;
        let peer = control.peer_addr()?.ip();
        // Keep the UDP relay on the authenticated endpoint and same pinned NIC.
        let Address::SocketAddress(bind) = addr else {
            return Err(bad());
        };
        if bind.port() == 0 || (!bind.ip().is_unspecified() && bind.ip() != peer) {
            return Err(bad());
        }
        let socket = link.udp(0).await?;
        socket.connect((peer, bind.port())).await?;
        let mut buf = vec![0; 65536];
        let mut header = vec![0, 0, 0];
        dest.write_to_buf(&mut header);
        loop {
            tokio::select! {
                _=control.read_u8()=>return Err(io::ErrorKind::ConnectionAborted.into()),
                data=channel.input.recv()=>{
                    let Some(data)=data else{return Ok(());};
                    let mut packet=header.clone();packet.extend_from_slice(&data);
                    socket.send(&packet).await?;
                }
                n=socket.recv(&mut buf)=>{
                    let n=n?;
                    if n<4 || buf[..3]!=[0,0,0]{continue;}
                    let mut c=io::Cursor::new(&buf[3..n]);
                    let Ok(from)=Address::read_cursor(&mut c) else{continue;};
                    if source_ok(dest,&from){channel.output.send(buf[3+c.position() as usize..n].to_vec()).await?;}
                }
            }
        }
    }
}
fn source_ok(to: &Address, from: &Address) -> bool {
    to == from
        || (matches!(
            (to, from),
            (Address::DomainNameAddress(..), Address::SocketAddress(_))
        ) && to.port() == from.port())
}
async fn trojan_packets(dest: &Address, stream: Pipe, mut ch: Channel) -> io::Result<()> {
    let (mut reader, mut writer) = tokio::io::split(stream);
    let send = async {
        while let Some(data) = ch.input.recv().await {
            dest.write_to(&mut writer).await?;
            writer
                .write_u16(u16::try_from(data.len()).map_err(|_| bad())?)
                .await?;
            writer.write_all(b"\r\n").await?;
            writer.write_all(&data).await?;
            writer.flush().await?;
        }
        Ok(())
    };
    let receive = async {
        loop {
            let from = Address::read_from(&mut reader).await.map_err(|_| bad())?;
            let n = reader.read_u16().await?;
            if reader.read_u16().await? != 0x0d0a || !source_ok(dest, &from) {
                return Err(bad());
            }
            let mut data = vec![0; n as usize];
            reader.read_exact(&mut data).await?;
            ch.output.send(data).await?;
        }
    };
    tokio::select! {r=send=>r,r=receive=>r}
}
