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
pub struct Apps {
    pub policy: Plan,
    pub driver: Arc<dyn Underlay>,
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
        match self.session(proxy, local, remote, router).await? {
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
    ) -> io::Result<Session> {
        let path = router
            .map(|r| r.decide(&shadowsocks::relay::socks5::Address::SocketAddress(remote)))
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
    if target == proxy {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut pipe = TcpStream::connect(proxy).await?;
    pipe.write_all(&[5, 1, 0]).await?;
    if pipe.read_u16().await? != 0x500 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let SocketAddr::V4(v4) = target else {
        return Err(io::ErrorKind::Unsupported.into());
    };
    let mut connect = [5, 1, 0, 1, 0, 0, 0, 0, 0, 0];
    connect[4..8].copy_from_slice(&v4.ip().octets());
    connect[8..].copy_from_slice(&target.port().to_be_bytes());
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
        || (!server.encrypted() && server.filter == crate::dns::QueryFilter::Off)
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
) -> io::Result<()> {
    loop {
        let n = timeout(Duration::from_secs(30), flow.read_u16()).await??;
        if !(12..=4096).contains(&n) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut query = vec![0; n as usize];
        timeout(Duration::from_secs(12), async {
            flow.read_exact(&mut query).await?;
            let reply = dns_exchange(proxy, server, &query).await?;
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
                            let dial=apps.session(proxy,local,remote,router.as_deref());
                            if let Ok(Ok(session))=timeout(Duration::from_secs(20),dial).await{
                                match session{
                                    Session::Socket(mut socket)=>{let _=copy_bidirectional(&mut flow,&mut socket).await;}
                                    Session::DnsMessages(server)=>{let _=dns_tcp(&mut flow,proxy,&server).await;}
                                }
                            }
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
