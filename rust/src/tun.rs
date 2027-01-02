//! IPv4 TCP and DNS packet ingress shared by adapter and in-memory tests.
//! No adapter is installed by this layer. The caller supplies process resolution
//! and a direct dialer which MUST bind a real non-tunnel interface.
use crate::policy::{AppDecision, Plan};
use crate::routing::{PathChoice, Router};
use futures_util::StreamExt;
use netstack_smoltcp::{Stack, StackBuilder};
use std::{future::Future, io, net::SocketAddr, pin::Pin, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional},
    net::TcpStream,
    task::JoinSet,
    time::timeout,
};

pub type Resolution<'a> = Pin<Box<dyn Future<Output = io::Result<Vec<SocketAddr>>> + Send + 'a>>;
pub trait Underlay: Send + Sync + 'static {
    /// Resolve on exactly the path that will open the socket. Unsupported
    /// drivers must reject this request instead of using a global resolver.
    fn resolve<'a>(
        &'a self,
        _host: &'a str,
        _port: u16,
        _interface: Option<&'a str>,
    ) -> Resolution<'a> {
        Box::pin(async { Err(io::ErrorKind::Unsupported.into()) })
    }
    fn owner(&self, local: SocketAddr, remote: SocketAddr) -> Option<String>;
    fn udp_owner(&self, _local: SocketAddr) -> Option<String> {
        None
    }
    fn direct_udp<'a>(
        &'a self,
        _remote: SocketAddr,
        _interface: Option<&'a str>,
    ) -> Pin<Box<dyn Future<Output = io::Result<tokio::net::UdpSocket>> + Send + 'a>> {
        Box::pin(async { Err(io::ErrorKind::Unsupported.into()) })
    }
    fn direct<'a>(
        &'a self,
        remote: SocketAddr,
        interface: Option<&'a str>,
    ) -> Pin<Box<dyn Future<Output = io::Result<TcpStream>> + Send + 'a>>;
}
#[cfg(test)]
mod tests;
pub struct Apps {
    pub policy: Plan,
    pub driver: Arc<dyn Underlay>,
}
use crate::dns::names::{hostname, reserved};
use shadowsocks::relay::socks5::Address;

// Bound buffering and latency. Forward every consumed byte exactly once, including
// unrecognized and timed-out inputs. Never replace the dial address with SNI.
async fn peek_name<S: tokio::io::AsyncRead + Unpin>(
    s: &mut S,
) -> io::Result<(Vec<u8>, Option<String>)> {
    use marmo_proto::sniff::{SNIFF_MAX, detect};
    let mut prefix = Vec::new();
    let mut block = [0u8; 2048];
    let deadline = tokio::time::Instant::now() + Duration::from_millis(300);
    let name = loop {
        let n = block.len().min(SNIFF_MAX - prefix.len());
        if n == 0 {
            break None;
        }
        let Ok(read) = tokio::time::timeout_at(deadline, s.read(&mut block[..n])).await else {
            break None;
        };
        let count = read?;
        if count == 0 {
            break None;
        }
        prefix.extend_from_slice(&block[..count]);
        if let Ok(name) = detect(&prefix, true, true, true) {
            break name.as_deref().and_then(hostname);
        }
    };
    Ok((prefix, name))
}

async fn inspect<S: tokio::io::AsyncRead + Unpin>(
    flow: &mut S,
    remote: SocketAddr,
    r: Option<&Router>,
) -> io::Result<(Vec<u8>, Option<String>)> {
    let Some(r) = r else {
        return Ok((vec![], None));
    };
    if remote.port() == 53 || (r.dns.fake_ip && reserved(remote.ip())) {
        return Ok((vec![], None));
    }
    let (data, mut name) = if r.dns.sniff && matches!(remote.port(), 80 | 443 | 8080 | 8443) {
        peek_name(flow).await?
    } else {
        (vec![], None)
    };
    if r.dns.reverse && name.is_none() {
        name = r.names.observed(remote.ip())
    }
    Ok((data, name))
}
impl Apps {
    async fn mapped_session(
        &self,
        proxy: SocketAddr,
        local: SocketAddr,
        remote: SocketAddr,
        r: &Router,
    ) -> io::Result<Session> {
        let name = r.names.mapped(remote.ip())?;
        let owner = self.classify(local, remote);
        let deny = || io::Error::from(io::ErrorKind::PermissionDenied);
        if matches!(owner, AppDecision::Block) {
            return Err(deny());
        }
        let alias = match &owner {
            AppDecision::Direct(s) => s.as_deref(),
            _ => None,
        };
        let addr = Address::DomainNameAddress(name.clone(), remote.port());
        let driver = Some(self.driver.as_ref());
        let (choice, ip) = r.select(&addr, 1, driver, alias).await?;
        if choice == PathChoice::Block {
            return Err(deny());
        }
        if choice == PathChoice::Direct || matches!(owner, AppDecision::Direct(_)) {
            let candidates = if let Some(ip) = ip {
                vec![ip]
            } else {
                r.resolve_direct(&name, remote.port(), driver, alias)
                    .await?
            };
            let target = candidates
                .into_iter()
                .find(|a| {
                    a.port() == remote.port()
                        && crate::datagram::allowed(*a)
                        && !reserved(a.ip())
                        && r.decide(&Address::SocketAddress(*a)) != PathChoice::Block
                })
                .ok_or_else(deny)?;
            return self.driver.direct(target, alias).await.map(Session::Socket);
        }
        let target = r.proxy_address(addr, 1, driver).await?;
        open_target(proxy, &target).await.map(Session::Socket)
    }
}

async fn handle_tcp<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    flow: &mut S,
    apps: &Apps,
    proxy: SocketAddr,
    local: SocketAddr,
    remote: SocketAddr,
    r: Option<&Router>,
) -> io::Result<()> {
    let (data, hint) = inspect(flow, remote, r).await?;
    let session = timeout(
        Duration::from_secs(20),
        apps.session(proxy, local, remote, r, hint.as_deref()),
    )
    .await??;
    match session {
        Session::Socket(mut socket) => {
            if !data.is_empty() {
                timeout(Duration::from_secs(10), socket.write_all(&data)).await??;
            }
            copy_bidirectional(flow, &mut socket).await?;
        }
        Session::DnsMessages(server) => dns_tcp(flow, proxy, &server, r).await?,
    }
    Ok(())
}
enum Session {
    Socket(TcpStream),
    DnsMessages(crate::dns::Server),
}
impl Apps {
    pub fn classify(&self, local: SocketAddr, remote: SocketAddr) -> AppDecision {
        if self.policy.bindings.is_empty() && matches!(self.policy.mode.as_str(), "" | "off") {
            return AppDecision::Routed;
        }
        self.policy
            .decision(self.driver.owner(local, remote).as_deref())
    }
    pub fn classify_udp(&self, local: SocketAddr) -> AppDecision {
        if self.policy.bindings.is_empty() && matches!(self.policy.mode.as_str(), "" | "off") {
            return AppDecision::Routed;
        }
        self.policy
            .decision(self.driver.udp_owner(local).as_deref())
    }
    pub async fn dial(
        &self,
        proxy: SocketAddr,
        local: SocketAddr,
        remote: SocketAddr,
        router: Option<&Router>,
    ) -> io::Result<TcpStream> {
        match self.session(proxy, local, remote, router, None).await? {
            Session::Socket(s) => Ok(s),
            // Filtered or encrypted DNS needs per-message framing.
            Session::DnsMessages(_) => Err(io::ErrorKind::Unsupported.into()),
        }
    }
    async fn session(
        &self,
        proxy: SocketAddr,
        local: SocketAddr,
        remote: SocketAddr,
        router: Option<&Router>,
        hint: Option<&str>,
    ) -> io::Result<Session> {
        if let Some(r) = router
            && r.dns.fake_ip
            && reserved(remote.ip())
        {
            return self.mapped_session(proxy, local, remote, r).await;
        }
        let path = router
            .map(|r| r.hinted(remote, hint, 1))
            .unwrap_or(PathChoice::Proxy);
        if path == PathChoice::Block {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        match self.classify(local, remote) {
            AppDecision::Routed if path == PathChoice::Direct => {
                self.driver.direct(remote, None).await.map(Session::Socket)
            }
            AppDecision::Block => Err(io::ErrorKind::PermissionDenied.into()),
            AppDecision::Routed => {
                let target = match router {
                    Some(r) => r.remote_dns(remote)?,
                    None => remote,
                };
                if remote.port() == 53
                    && let Some(server) = router.and_then(|r| r.dns.handler(target))
                {
                    return Ok(Session::DnsMessages(server));
                }
                outbound(proxy, target).await.map(Session::Socket)
            }
            AppDecision::Direct(name) => self
                .driver
                .direct(remote, name.as_deref())
                .await
                .map(Session::Socket),
        }
    }
}
pub struct Ingress {
    #[cfg(windows)]
    pub(crate) mtu: u16,
    pub packets: Stack,
    workers: JoinSet<io::Result<()>>,
}
async fn outbound(proxy: SocketAddr, target: SocketAddr) -> io::Result<TcpStream> {
    open_target(proxy, &Address::SocketAddress(target)).await
}
async fn open_target(proxy: SocketAddr, target: &Address) -> io::Result<TcpStream> {
    if target == &Address::SocketAddress(proxy) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut pipe = TcpStream::connect(proxy).await?;
    pipe.write_all(&[5, 1, 0]).await?;
    if pipe.read_u16().await? != 0x500 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut connect = vec![5, 1, 0];
    match target {
        Address::SocketAddress(SocketAddr::V4(v4)) => {
            connect.push(1);
            connect.extend_from_slice(&v4.ip().octets());
        }
        Address::DomainNameAddress(host, _) if !host.is_empty() && host.len() <= 253 => {
            connect.extend_from_slice(&[3, host.len() as u8]);
            connect.extend_from_slice(host.as_bytes());
        }
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    }
    connect.extend_from_slice(&target.port().to_be_bytes());
    pipe.write_all(&connect).await?;
    let mut response = [0; 10];
    pipe.read_exact(&mut response).await?;
    if response[..4] != [5, 0, 0, 1] {
        return Err(io::ErrorKind::ConnectionRefused.into());
    }
    Ok(pipe)
}

// The resolver sees requests only after both the app and routing policy chose
// the proxy. Reuse the local mixed listener so its uplink pin is preserved.
async fn dns_exchange(
    proxy: SocketAddr,
    server: &crate::dns::Server,
    query: &[u8],
) -> io::Result<Vec<u8>> {
    use simple_dns::{OPCODE, Packet, PacketFlag};
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let req = Packet::parse(query).map_err(|_| invalid())?;
    if req.questions.len() != 1
        || req.has_flags(PacketFlag::RESPONSE)
        || req.opcode() != OPCODE::StandardQuery
    {
        return Err(invalid());
    }
    if let Some(reply) = server.filter.answer(&req)? {
        return Ok(reply);
    }
    let pipe = outbound(proxy, server.address()).await?;
    let msg = server.exchange(pipe, query).await?;
    let resp = Packet::parse(&msg).map_err(|_| invalid())?;
    if resp.id() != req.id()
        || resp.opcode() != req.opcode()
        || !resp.has_flags(PacketFlag::RESPONSE)
        || resp.questions.len() != 1
        || resp.questions[0].qname != req.questions[0].qname
        || resp.questions[0].qtype != req.questions[0].qtype
        || resp.questions[0].qclass != req.questions[0].qclass
        || resp.questions[0].unicast_response != req.questions[0].unicast_response
    {
        return Err(invalid());
    }
    Ok(msg)
}
async fn dns_tcp<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    flow: &mut S,
    proxy: SocketAddr,
    server: &crate::dns::Server,
    router: Option<&Router>,
) -> io::Result<()> {
    loop {
        let n = timeout(Duration::from_secs(30), flow.read_u16()).await??;
        if !(12..=4096).contains(&n) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut query = vec![0; n as usize];
        timeout(Duration::from_secs(12), async {
            flow.read_exact(&mut query).await?;
            let reply = if let Some(r) = router
                && r.dns.fake_ip
                && let Some(reply) = r.names.synthesize(&query)?
            {
                reply
            } else {
                let reply = dns_exchange(proxy, server, &query).await?;
                if let Some(r) = router
                    && r.dns.reverse
                {
                    r.names.observe(&query, &reply)
                }
                reply
            };
            flow.write_u16(u16::try_from(reply.len()).map_err(|_| io::ErrorKind::InvalidData)?)
                .await?;
            flow.write_all(&reply).await?;
            flow.flush().await
        })
        .await??;
    }
}
// DNS is forwarded through the same local proxy as tunneled TCP. A failed
// resolver never falls back to the machine's system resolver.
pub(crate) async fn dns(
    proxy: SocketAddr,
    remote: SocketAddr,
    secure: Option<&crate::dns::Server>,
    query: &[u8],
) -> io::Result<Vec<u8>> {
    if remote.port() == 0
        || !(12..=4096).contains(&query.len())
        || query[2] & 0x80 != 0
        || query[4..6] != [0, 1]
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if let Some(server) = secure {
        if server.address() != remote {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut msg = dns_exchange(proxy, server, query).await?;
        if msg.len() > 512 {
            msg.truncate(12);
            msg[2] |= 2;
            msg[4..].fill(0);
        }
        return Ok(msg);
    }
    let mut pipe = outbound(proxy, remote).await?;
    pipe.write_u16(query.len() as u16).await?;
    pipe.write_all(query).await?;
    let size = pipe.read_u16().await? as usize;
    if !(12..=65507).contains(&size) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut msg = vec![0; size];
    pipe.read_exact(&mut msg).await?;
    if msg[..2] != query[..2] || msg[2] & 0x80 == 0 || msg[4..6] != query[4..6] {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // Return a truncated reply for large messages, allowing the client to retry TCP.
    if size > 512 {
        msg.truncate(12);
        msg[2] |= 2;
        msg[4..].fill(0);
    }
    Ok(msg)
}
impl Ingress {
    pub fn start(
        proxy: SocketAddr,
        plan: Plan,
        underlay: Arc<dyn Underlay>,
        mtu: u16,
    ) -> io::Result<Self> {
        Self::routed(proxy, plan, underlay, mtu, None)
    }
    pub fn routed(
        proxy: SocketAddr,
        plan: Plan,
        underlay: Arc<dyn Underlay>,
        mtu: u16,
        router: Option<Router>,
    ) -> io::Result<Self> {
        Self::build(proxy, plan, underlay, mtu, router, None)
    }
    pub fn connected(
        listener: &crate::transport::Listener,
        plan: Plan,
        underlay: Arc<dyn Underlay>,
        mtu: u16,
        router: Option<Router>,
    ) -> io::Result<Self> {
        Self::build(
            listener.address,
            plan,
            underlay,
            mtu,
            router,
            Some(listener.datagrams.clone()),
        )
    }
    fn build(
        proxy: SocketAddr,
        plan: Plan,
        underlay: Arc<dyn Underlay>,
        mtu: u16,
        router: Option<Router>,
        relay: Option<crate::datagram::Relay>,
    ) -> io::Result<Self> {
        let router = router.map(Arc::new);
        if !proxy.ip().is_loopback() || proxy.port() == 0 || !(1280..=9000).contains(&mtu) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // An unsupported VPN pin must never turn into an arbitrary uplink.
        if plan.vpn.is_some() {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let (packets, runner, udp, tcp) = StackBuilder::default()
            .enable_tcp(true)
            .enable_udp(true)
            .enable_icmp(false)
            .tcp_recv_buffer_size(65536)
            .tcp_send_buffer_size(65536)
            .mtu(mtu.into())
            .add_ip_filter_fn(|src, dst| src.is_ipv4() && dst.is_ipv4() && !dst.is_loopback())
            .build()?;
        let mut workers = JoinSet::new();
        if let Some(task) = runner {
            workers.spawn(async move { task.await.map_err(io::Error::other) });
        }
        let apps = Arc::new(Apps {
            driver: underlay,
            policy: plan,
        });
        workers.spawn(crate::datagram::run(
            udp.ok_or(io::ErrorKind::Unsupported)?,
            proxy,
            apps.clone(),
            router.clone(),
            relay,
            mtu,
        ));
        let mut tcp = tcp.ok_or(io::ErrorKind::Unsupported)?;
        workers.spawn(async move {
            let mut jobs = JoinSet::new();
            loop {
                tokio::select! {
                    Some(_)=jobs.join_next(),if !jobs.is_empty()=>(),
                    item=tcp.next(),if jobs.len()<128=>{
                        let Some((mut flow,local,remote))=item else{break};
                        let apps=apps.clone();let router=router.clone();
                        jobs.spawn(async move{
                            let _=handle_tcp(&mut flow,&apps,proxy,local,remote,router.as_deref()).await;
                        });
                    }
                }
            }
            jobs.shutdown().await;
            Ok(())
        });
        Ok(Self {
            packets,
            workers,
            #[cfg(windows)]
            mtu,
        })
    }
    pub async fn shutdown(mut self) {
        self.workers.shutdown().await;
    }
}
