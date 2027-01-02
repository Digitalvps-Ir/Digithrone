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
    #[cfg(windows)]
    Advanced(crate::advanced::Advanced),
    Shadowsocks(Box<ServerConfig>),
    Gateway(Box<crate::upstream::Gateway>),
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
    #[cfg(windows)]
    if profile.protocol == "xrayvless" {
        return match crate::stream::Server::parse(profile) {
            Ok(plain) => Ok(Backend::Stream(plain)),
            Err(_) => crate::advanced::Advanced::parse(profile).map(Backend::Advanced),
        };
    }
    if matches!(profile.protocol.as_str(), "vmess" | "xrayvless") {
        return crate::stream::Server::parse(profile).map(Backend::Stream);
    }
    if matches!(
        profile.protocol.as_str(),
        "socks" | "http" | "https" | "trojan" | "chain" | "hysteria2"
    ) {
        return crate::upstream::Gateway::parse(profile)
            .map(Box::new)
            .map(Backend::Gateway);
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
async fn request(s: &mut TcpStream) -> io::Result<(Address, bool, Vec<u8>, bool)> {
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
            if cmd == [5, 3, 0] {
                return Ok((
                    Address::read_from(s).await.map_err(|_| invalid())?,
                    true,
                    prefix,
                    true,
                ));
            }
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
    Ok((dest, first == 5, prefix, false))
}
use std::{
    pin::Pin,
    sync::atomic::{AtomicU64, Ordering::Relaxed},
    task::{Context as TaskContext, Poll},
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
#[derive(Default)]
pub struct Traffic {
    pub(crate) down: AtomicU64,
    pub(crate) up: AtomicU64,
}
impl Traffic {
    pub fn bytes(&self) -> [u64; 2] {
        [self.down.load(Relaxed), self.up.load(Relaxed)]
    }
}
struct Meter<'a>(&'a mut TcpStream, &'a Traffic);
impl AsyncRead for Meter<'_> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let old = buf.filled().len();
        let r = Pin::new(&mut *self.0).poll_read(cx, buf);
        if r.is_ready() {
            self.1
                .up
                .fetch_add((buf.filled().len() - old) as u64, Relaxed);
        }
        r
    }
}
impl AsyncWrite for Meter<'_> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        v: &[u8],
    ) -> Poll<io::Result<usize>> {
        let r = Pin::new(&mut *self.0).poll_write(cx, v);
        if let Poll::Ready(Ok(n)) = r {
            self.1.down.fetch_add(n as u64, Relaxed);
        }
        r
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut *self.0).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut *self.0).poll_shutdown(cx)
    }
}
async fn app_direct(
    driver: &dyn crate::tun::Underlay,
    dst: &Address,
    alias: Option<&str>,
    router: Option<&crate::routing::Router>,
) -> io::Result<TcpStream> {
    let addrs = match dst {
        Address::SocketAddress(a) => vec![*a],
        Address::DomainNameAddress(name, port) => {
            if let Some(r) = router {
                r.resolve_direct(name, *port, Some(driver), alias).await?
            } else {
                driver.resolve(name, *port, alias).await?
            }
        }
    };
    let mut last = io::ErrorKind::NetworkUnreachable.into();
    for a in addrs.into_iter().filter(|a| {
        a.port() == dst.port()
            && crate::datagram::allowed(*a)
            && router.is_none_or(|r| {
                r.decide(&Address::SocketAddress(*a)) != crate::routing::PathChoice::Block
            })
    }) {
        match driver.direct(a, alias).await {
            Ok(stream) => return Ok(stream),
            Err(e) => last = e,
        }
    }
    Err(last)
}
async fn relay(
    apps: Option<Arc<crate::tun::Apps>>,
    egress: crate::egress::Egress,
    traffic: Arc<Traffic>,
    mut client: TcpStream,
    cfg: Arc<Backend>,
    ctx: Arc<Context>,
    router: Option<Arc<crate::routing::Router>>,
) -> io::Result<()> {
    let (dst, socks, prefix, udp) = timeout(Duration::from_secs(5), request(&mut client)).await??;
    use crate::policy::AppDecision;
    use crate::routing::PathChoice::*;
    let app = match &apps {
        Some(plan) => plan.classify(client.peer_addr()?, client.local_addr()?),
        None => AppDecision::Routed,
    };
    if udp {
        return crate::datagram::associate(
            client,
            dst,
            apps,
            router,
            crate::datagram::Relay {
                cfg,
                egress,
                traffic,
            },
            app,
        )
        .await;
    }
    let (path, resolved) = match (&app, router.as_deref()) {
        (AppDecision::Block, _) => (Block, None),
        (_, None) => (Proxy, None),
        (_, Some(r)) => {
            let (driver, alias) = match (&apps, &app) {
                (Some(a), AppDecision::Direct(name)) => (Some(a.driver.as_ref()), name.as_deref()),
                _ => (None, None),
            };
            match r.select(&dst, 1, driver, alias).await {
                Ok(v) => v,
                Err(_) => (Block, None),
            }
        }
    };
    let choice = match (path, &app) {
        (Block, _) | (_, AppDecision::Block) => Block,
        (_, AppDecision::Direct(_)) => Direct,
        (path, _) => path,
    };
    match choice {
        Block => {
            reply(&mut client, socks, false).await?;
            return Ok(());
        }
        Direct => {
            let dst = resolved.map(Address::SocketAddress).unwrap_or(dst);
            if let Some(a) = resolved
                && (!crate::datagram::allowed(a)
                    || router.as_ref().is_some_and(|r| r.decide(&dst) == Block))
            {
                reply(&mut client, socks, false).await?;
                return Ok(());
            }
            let connect = async {
                if let (Some(plan), AppDecision::Direct(interface)) = (&apps, &app) {
                    return app_direct(
                        plan.driver.as_ref(),
                        &dst,
                        interface.as_deref(),
                        router.as_deref(),
                    )
                    .await;
                }
                match &dst {
                    Address::SocketAddress(a) => TcpStream::connect(*a).await,
                    Address::DomainNameAddress(name, port) => {
                        if let Some(r) = router.as_deref() {
                            let addresses = r.resolve_direct(name, *port, None, None).await?;
                            let safe: Vec<_> = addresses
                                .into_iter()
                                .filter(|a| {
                                    crate::datagram::allowed(*a)
                                        && a.port() == *port
                                        && r.decide(&Address::SocketAddress(*a)) != Block
                                })
                                .collect();
                            TcpStream::connect(&safe[..]).await
                        } else {
                            TcpStream::connect((name.as_str(), *port)).await
                        }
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
            copy_bidirectional(&mut Meter(&mut client, &traffic), &mut peer).await?;
            return Ok(());
        }
        Proxy => (),
    }
    let dst = if let Some(r) = router.as_deref() {
        r.proxy_address(dst, 1, None).await?
    } else {
        dst
    };
    let server = match &*cfg {
        Backend::WireGuard(_) => return Err(invalid()),
        Backend::Running(t) => match timeout(Duration::from_secs(15), t.connect(dst)).await {
            Ok(Ok(mut pipe)) => {
                if prefix.is_empty() {
                    reply(&mut client, socks, true).await?
                } else {
                    pipe.write_all(&prefix).await?
                }
                copy_bidirectional(&mut Meter(&mut client, &traffic), &mut pipe).await?;
                return Ok(());
            }
            _ => {
                reply(&mut client, socks, false).await?;
                return Err(io::ErrorKind::ConnectionRefused.into());
            }
        },
        #[cfg(windows)]
        Backend::Advanced(server) => {
            let result = timeout(Duration::from_secs(17), server.open(&dst, &egress)).await;
            let Ok(Ok(mut pipe)) = result else {
                reply(&mut client, socks, false).await?;
                return Err(io::ErrorKind::ConnectionRefused.into());
            };
            if prefix.is_empty() {
                reply(&mut client, socks, true).await?
            } else {
                pipe.write_all(&prefix).await?
            }
            copy_bidirectional(&mut Meter(&mut client, &traffic), &mut pipe).await?;
            return Ok(());
        }
        Backend::Gateway(server) => {
            let result = timeout(Duration::from_secs(17), server.open(&dst, &egress)).await;
            let Ok(Ok(mut pipe)) = result else {
                reply(&mut client, socks, false).await?;
                return Err(io::ErrorKind::ConnectionRefused.into());
            };
            if prefix.is_empty() {
                reply(&mut client, socks, true).await?
            } else {
                pipe.write_all(&prefix).await?
            }
            copy_bidirectional(&mut Meter(&mut client, &traffic), &mut pipe).await?;
            return Ok(());
        }
        Backend::Stream(s) => {
            let result = timeout(Duration::from_secs(12), s.open(&dst, &egress)).await;
            let Ok(Ok(stream)) = result else {
                reply(&mut client, socks, false).await?;
                return Err(io::ErrorKind::ConnectionRefused.into());
            };
            if prefix.is_empty() {
                reply(&mut client, socks, true).await?
            }
            return stream
                .relay(&mut Meter(&mut client, &traffic), prefix)
                .await;
        }
        Backend::Shadowsocks(s) => s,
    };
    let mut remote = match timeout(Duration::from_secs(10), async {
        let sock = egress
            .tcp(&server.addr().host(), server.addr().port())
            .await?;
        Ok::<_, io::Error>(ProxyClientStream::from_stream(
            ctx,
            sock,
            server.as_ref(),
            dst,
        ))
    })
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
    copy_bidirectional(&mut Meter(&mut client, &traffic), &mut remote).await?;
    Ok(())
}
pub struct Listener {
    pub(crate) datagrams: crate::datagram::Relay,
    pub traffic: Arc<Traffic>,
    pub address: SocketAddr,
    pub wireguard: Option<Arc<crate::tunnel::Counters>>,
    stop: oneshot::Sender<()>,
    task: tokio::task::JoinHandle<()>,
}
impl Listener {
    pub fn stopped(&self) -> bool {
        self.task.is_finished()
            || self
                .wireguard
                .as_ref()
                .is_some_and(|wg| wg.failure().is_some())
    }
    pub async fn bind(cfg: impl Into<Backend>) -> io::Result<Self> {
        Self::routed(cfg.into(), None, 0).await
    }
    pub async fn routed(
        cfg: Backend,
        router: Option<crate::routing::Router>,
        port: u16,
    ) -> io::Result<Self> {
        Self::on(cfg, router, port, crate::egress::Egress::default()).await
    }
    pub async fn on(
        cfg: Backend,
        router: Option<crate::routing::Router>,
        port: u16,
        egress: crate::egress::Egress,
    ) -> io::Result<Self> {
        Self::with_apps(cfg, router, port, egress, None).await
    }
    pub async fn with_apps(
        cfg: Backend,
        router: Option<crate::routing::Router>,
        port: u16,
        egress: crate::egress::Egress,
        apps: Option<crate::tun::Apps>,
    ) -> io::Result<Self> {
        Self::listen(cfg, router, port, egress, apps, false).await
    }
    #[cfg(windows)]
    pub(crate) async fn internal(cfg: Backend, egress: crate::egress::Egress) -> io::Result<Self> {
        Self::listen(cfg, None, 0, egress, None, true).await
    }
    async fn listen(
        cfg: Backend,
        router: Option<crate::routing::Router>,
        port: u16,
        egress: crate::egress::Egress,
        apps: Option<crate::tun::Apps>,
        _internal: bool,
    ) -> io::Result<Self> {
        if apps.as_ref().is_some_and(|a| a.policy.vpn.is_some()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let apps = apps.map(Arc::new);
        let router = router.map(Arc::new);
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
        let address = socket.local_addr()?;
        let (stop, mut cancel) = oneshot::channel();
        let cfg = Arc::new(match cfg {
            Backend::WireGuard(opts) => {
                Backend::Running(crate::tunnel::Tunnel::start(*opts, &egress).await?)
            }
            other => other,
        });
        let wireguard = if let Backend::Running(t) = &*cfg {
            Some(t.counters.clone())
        } else {
            None
        };
        let ctx = Context::new_shared(ServerType::Local);
        let traffic = Arc::new(Traffic::default());
        let counters = traffic.clone();
        let datagrams = crate::datagram::Relay {
            cfg: cfg.clone(),
            egress: egress.clone(),
            traffic: traffic.clone(),
        };
        let task = tokio::spawn(async move {
            let mut sessions = JoinSet::new();
            loop {
                tokio::select! {
                    biased;
                    _=&mut cancel=>break,
                    Some(_)=sessions.join_next(),if !sessions.is_empty()=>{},
                    accepted=socket.accept(),if sessions.len()<64=>{
                        match accepted{
                            Ok((s,addr)) if addr.ip().is_loopback()=>{
                                #[cfg(windows)]
                                if _internal && crate::uplink::pid(addr,address)!=Some(std::process::id()){continue}
                                sessions.spawn(relay(apps.clone(),egress.clone(),counters.clone(),s,cfg.clone(),ctx.clone(),router.clone()));},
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
            datagrams,
            wireguard,
            traffic,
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

#[cfg(windows)]
pub fn local_peer(
    cfg: &mut Backend,
    p: &Profile,
    link: &crate::egress::Egress,
    probe: Option<&crate::library::LocalPeer>,
) -> Result<bool> {
    if let Backend::WireGuard(opts) = cfg {
        if let Some(peer) = probe {
            opts.set_local_peer(peer);
            return Ok(true);
        }
        if let Some(peer) = crate::library::LocalPeer::read(p, link)? {
            opts.set_local_peer(&peer);
            return Ok(true);
        }
    }
    Ok(false)
}
