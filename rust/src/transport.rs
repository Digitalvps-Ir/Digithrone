//! Explicit, loopback-only mixed listener. No direct fallback or OS proxy changes.
use crate::store::{Profile, Result};
use serde_json::Value;
use shadowsocks::{
    ProxyClientStream,
    config::{ServerConfig, ServerType},
    context::Context,
    crypto::CipherKind,
    relay::socks5::Address,
};
use std::{
    io,
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    task::JoinSet,
    time::timeout,
};

pub enum Backend {
    Shadowsocks(Box<ServerConfig>),
    Stream(crate::stream::Server),
    WireGuard(Box<crate::tunnel::Options>),
    Running(crate::tunnel::Tunnel),
}
impl From<ServerConfig> for Backend {
    fn from(c: ServerConfig) -> Self {
        Self::Shadowsocks(Box::new(c))
    }
}
pub fn config(profile: &Profile) -> Result<Backend> {
    if profile.protocol == "wireguard" {
        return crate::tunnel::Options::parse(profile).map(|p| Backend::WireGuard(Box::new(p)));
    }
    if matches!(profile.protocol.as_str(), "vmess" | "xrayvless") {
        return crate::stream::Server::parse(profile).map(Backend::Stream);
    }
    if profile.protocol != "shadowsocks" {
        return Err("Unsupported profile type");
    }
    let bad = "Unsupported Shadowsocks configuration";
    let doc: Value = serde_json::from_str(&profile.outbound).map_err(|_| bad)?;
    if doc["type"] != "shadowsocks"
        || doc.as_object().ok_or(bad)?.keys().any(|k| {
            !matches!(
                k.as_str(),
                "type" | "method" | "password" | "server" | "server_port" | "tag"
            )
        })
    {
        return Err(bad);
    }
    let method = match doc["method"].as_str() {
        Some("chacha20-ietf-poly1305") => CipherKind::CHACHA20_POLY1305,
        Some("aes-128-gcm") => CipherKind::AES_128_GCM,
        Some("aes-256-gcm") => CipherKind::AES_256_GCM,
        _ => return Err(bad),
    };
    let host = doc["server"]
        .as_str()
        .filter(|h| !h.is_empty())
        .ok_or(bad)?;
    let port = u16::try_from(doc["server_port"].as_u64().ok_or(bad)?)
        .ok()
        .filter(|p| *p > 0)
        .ok_or(bad)?;
    let password = doc["password"]
        .as_str()
        .filter(|p| !p.is_empty())
        .ok_or(bad)?;
    ServerConfig::new((host.to_owned(), port), password, method)
        .map(Into::into)
        .map_err(|_| bad)
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
async fn request(s: &mut TcpStream) -> io::Result<(Address, bool, Vec<u8>)> {
    let mut prefix = vec![];
    let first = s.read_u8().await?;
    let dest = match first {
        5 => {
            let mut methods = vec![0; s.read_u8().await? as usize];
            s.read_exact(&mut methods).await?;
            if !methods.contains(&0) {
                s.write_all(&[5, 255]).await?;
                return Err(invalid());
            }
            s.write_all(&[5, 0]).await?;
            let mut cmd = [0; 3];
            s.read_exact(&mut cmd).await?;
            if cmd != [5, 1, 0] {
                s.write_all(&[5, 7, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
                return Err(invalid());
            }
            Address::read_from(s).await.map_err(|_| invalid())?
        }
        b'A'..=b'Z' => {
            let mut buf = vec![first];
            while !buf.ends_with(b"\r\n\r\n") {
                if buf.len() >= 8192 {
                    return Err(invalid());
                }
                buf.push(s.read_u8().await?);
            }
            use marmo_proto::http;
            let head = http::parse_request(&buf).map_err(|_| invalid())?;
            if head.method == "CONNECT" {
                head.target.parse().map_err(|_| invalid())?
            } else {
                let target = http::parse_absolute(head.target).map_err(|_| invalid())?;
                prefix =
                    http::build_forward_head(head.method, head.version, &target, head.headers())
                        .map_err(|_| invalid())?;
                target.endpoint.to_string().parse().map_err(|_| invalid())?
            }
        }
        _ => return Err(invalid()),
    };
    if dest.port() == 0 {
        return Err(invalid());
    }
    if let Address::DomainNameAddress(ref d, _) = dest
        && (d.is_empty()
            || d.len() > 253
            || !d
                .bytes()
                .all(|v| v.is_ascii_alphanumeric() || b".-_".contains(&v)))
    {
        return Err(invalid());
    }
    Ok((dest, first == 5, prefix))
}
async fn relay(
    mut client: TcpStream,
    cfg: Arc<Backend>,
    ctx: Arc<Context>,
    router: Option<Arc<crate::routing::Router>>,
) -> io::Result<()> {
    let (dst, socks, prefix) = timeout(Duration::from_secs(5), request(&mut client)).await??;
    use crate::routing::PathChoice::*;
    match router.as_ref().map(|r| r.decide(&dst)).unwrap_or(Proxy) {
        Block => {
            reply(&mut client, socks, false).await?;
            return Ok(());
        }
        Direct => {
            let connect = async {
                match &dst {
                    Address::SocketAddress(a) => TcpStream::connect(*a).await,
                    Address::DomainNameAddress(name, port) => {
                        TcpStream::connect((name.as_str(), *port)).await
                    }
                }
            };
            let Ok(Ok(mut peer)) = timeout(Duration::from_secs(8), connect).await else {
                reply(&mut client, socks, false).await?;
                return Ok(());
            };
            if peer.peer_addr()? == client.local_addr()? {
                reply(&mut client, socks, false).await?;
                return Ok(());
            }
            if prefix.is_empty() {
                reply(&mut client, socks, true).await?
            } else {
                peer.write_all(&prefix).await?
            }
            copy_bidirectional(&mut client, &mut peer).await?;
            return Ok(());
        }
        Proxy => (),
    }
    let server = match &*cfg {
        Backend::WireGuard(_) => return Err(invalid()),
        Backend::Running(t) => match timeout(Duration::from_secs(15), t.connect(dst)).await {
            Ok(Ok(mut pipe)) => {
                if prefix.is_empty() {
                    reply(&mut client, socks, true).await?
                } else {
                    pipe.write_all(&prefix).await?
                }
                copy_bidirectional(&mut client, &mut pipe).await?;
                return Ok(());
            }
            _ => {
                reply(&mut client, socks, false).await?;
                return Err(io::ErrorKind::ConnectionRefused.into());
            }
        },
        Backend::Stream(s) => {
            let result = timeout(Duration::from_secs(12), s.open(&dst)).await;
            let Ok(Ok(stream)) = result else {
                reply(&mut client, socks, false).await?;
                return Err(io::ErrorKind::ConnectionRefused.into());
            };
            if prefix.is_empty() {
                reply(&mut client, socks, true).await?
            }
            return stream.relay(&mut client, prefix).await;
        }
        Backend::Shadowsocks(s) => s,
    };
    let mut remote = match timeout(
        Duration::from_secs(10),
        ProxyClientStream::connect(ctx, server.as_ref(), dst),
    )
    .await
    {
        Ok(Ok(s)) => s,
        _ => {
            reply(&mut client, socks, false).await?;
            return Err(io::ErrorKind::ConnectionRefused.into());
        }
    };
    if prefix.is_empty() {
        reply(&mut client, socks, true).await?
    } else {
        remote.write_all(&prefix).await?
    }
    copy_bidirectional(&mut client, &mut remote).await?;
    Ok(())
}
pub struct Listener {
    pub address: SocketAddr,
    pub wireguard: Option<Arc<crate::tunnel::Counters>>,
    stop: oneshot::Sender<()>,
    task: tokio::task::JoinHandle<()>,
}
impl Listener {
    pub async fn bind(cfg: impl Into<Backend>) -> io::Result<Self> {
        Self::routed(cfg.into(), None, 0).await
    }
    pub async fn routed(
        cfg: Backend,
        router: Option<crate::routing::Router>,
        port: u16,
    ) -> io::Result<Self> {
        let router = router.map(Arc::new);
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
        let address = socket.local_addr()?;
        let (stop, mut cancel) = oneshot::channel();
        let cfg = Arc::new(match cfg {
            Backend::WireGuard(opts) => {
                Backend::Running(crate::tunnel::Tunnel::start(*opts).await?)
            }
            other => other,
        });
        let wireguard = if let Backend::Running(t) = &*cfg {
            Some(t.counters.clone())
        } else {
            None
        };
        let ctx = Context::new_shared(ServerType::Local);
        let task = tokio::spawn(async move {
            let mut sessions = JoinSet::new();
            loop {
                tokio::select! {
                    biased;
                    _=&mut cancel=>break,
                    Some(_)=sessions.join_next(),if !sessions.is_empty()=>{},
                    accepted=socket.accept(),if sessions.len()<64=>{
                        match accepted{
                            Ok((s,addr)) if addr.ip().is_loopback()=>{sessions.spawn(relay(s,cfg.clone(),ctx.clone(),router.clone()));},
                            Ok(_)=>(),
                            Err(_)=>break,
                        }
                    }
                }
            }
            drop(socket);
            sessions.shutdown().await;
        });
        Ok(Self {
            address,
            wireguard,
            stop,
            task,
        })
    }
    pub async fn shutdown(self) {
        let _ = self.stop.send(());
        let _ = self.task.await;
    }
}
async fn reply(client: &mut TcpStream, socks: bool, ok: bool) -> io::Result<()> {
    let b: &[u8] = match (socks, ok) {
        (true, true) => &[5, 0, 0, 1, 0, 0, 0, 0, 0, 0],
        (true, false) => &[5, 5, 0, 1, 0, 0, 0, 0, 0, 0],
        (false, true) => b"HTTP/1.1 200 Connection Established\r\n\r\n",
        (false, false) => b"HTTP/1.1 502 Bad Gateway\r\n\r\n",
    };
    client.write_all(b).await
}

pub fn for_snapshot(s: &crate::store::Snapshot, id: i64) -> Result<Backend> {
    let mut c = config(s.profiles.get(&id).ok_or("Profile missing")?)?;
    if let Backend::WireGuard(opts) = &mut c
        && let Some(v) = s.workspace["wgResolvers"].get(id.to_string())
    {
        opts.resolver(v.as_str().ok_or("Invalid resolver")?)?;
    }
    Ok(c)
}
