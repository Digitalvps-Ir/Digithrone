//! An isolated IPv4 stack per WireGuard session, shared by all TCP clients.
//! Outer traffic is sent to one connected UDP socket. No Windows route changes.
use crate::{
    store::{Profile, Result},
    wireguard::Peer,
};
use serde_json::Value;
use shadowsocks::relay::socks5::Address;
use smoltcp::{
    iface::{Config, Interface, SocketHandle, SocketSet},
    phy::{self, Device, DeviceCapabilities, Medium},
    socket::{dns, tcp, udp},
    time::Instant as Clock,
    wire::{DnsQueryType, HardwareAddress, IpAddress, IpCidr},
};
use std::{
    collections::VecDeque,
    io,
    net::{IpAddr, Ipv4Addr},
    pin::Pin,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, DuplexStream, ReadBuf},
    sync::{Notify, mpsc, oneshot},
    task::JoinHandle,
};

pub struct Options {
    peer: Peer,
    pin: Option<(std::net::SocketAddrV4, String)>,
    host: String,
    port: u16,
    local_port: u16,
    dns: Vec<Ipv4Addr>,
    ip: Ipv4Addr,
}
impl Options {
    #[cfg(windows)]
    pub(crate) fn set_address(&mut self, ip: std::net::IpAddr) {
        self.host = ip.to_string()
    }
    #[cfg(windows)]
    pub(crate) fn set_local_peer(&mut self, peer: &crate::library::LocalPeer) {
        self.pin = None;
        self.host = peer.addr.ip().to_string();
        self.port = peer.addr.port();
    }
    pub fn resolver(&mut self, v: &str) -> Result<()> {
        let ip = v.parse().map_err(|_| "Unsupported WireGuard DNS policy")?;
        if !self.peer.covers(ip) {
            return Err("Resolver outside AllowedIPs");
        }
        self.dns = vec![ip];
        Ok(())
    }
    pub fn parse(p: &Profile) -> Result<Self> {
        let d: Value = serde_json::from_str(&p.outbound).map_err(|_| "Invalid WireGuard")?;
        let peer = Peer::from_profile(p)?;
        let target = &d["peers"][0];
        let port = target["port"]
            .as_u64()
            .and_then(|v| u16::try_from(v).ok())
            .filter(|n| *n > 0)
            .ok_or("Invalid WireGuard port")?;
        let host = target["address"]
            .as_str()
            .filter(|h| !h.is_empty())
            .ok_or("Missing peer")?
            .to_owned();
        let ip = peer.ipv4().ok_or("No IPv4 tunnel address")?;
        let local_port = match d.get("listen_port") {
            None => 0,
            Some(n) => n
                .as_u64()
                .and_then(|v| u16::try_from(v).ok())
                .ok_or("Invalid listen port")?,
        };
        let dns = d["digithrone_dns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str()?.parse::<Ipv4Addr>().ok())
            .filter(|ip| peer.covers(*ip))
            .take(2)
            .collect();
        let pin = if let Some(g) = d.get("digithrone_gateway") {
            let addr = g["endpoint"]
                .as_str()
                .and_then(|v| v.parse::<std::net::SocketAddrV4>().ok())
                .filter(|a| a.ip().is_private() && a.port() > 0)
                .ok_or("Invalid gateway")?;
            Some((
                addr,
                g["identity"]
                    .as_str()
                    .ok_or("Missing gateway identity")?
                    .to_owned(),
            ))
        } else {
            None
        };
        Ok(Self {
            pin,
            peer,
            host,
            port,
            local_port,
            dns,
            ip,
        })
    }
}
struct Frame(Vec<u8>);
struct Emit<'a>(&'a mut Vec<Vec<u8>>);
impl phy::RxToken for Frame {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(&self.0)
    }
}
impl phy::TxToken for Emit<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut b = vec![0; len];
        let r = f(&mut b);
        self.0.push(b);
        r
    }
}
struct Link {
    rx: VecDeque<Vec<u8>>,
    tx: Vec<Vec<u8>>,
    mtu: usize,
}
impl Device for Link {
    type RxToken<'a> = Frame;
    type TxToken<'a> = Emit<'a>;
    fn receive(&mut self, _: Clock) -> Option<(Frame, Emit<'_>)> {
        Some((Frame(self.rx.pop_front()?), Emit(&mut self.tx)))
    }
    fn transmit(&mut self, _: Clock) -> Option<Emit<'_>> {
        (self.tx.len() < 128).then_some(Emit(&mut self.tx))
    }
    fn capabilities(&self) -> DeviceCapabilities {
        let mut c = DeviceCapabilities::default();
        c.medium = Medium::Ip;
        c.max_transmission_unit = self.mtu;
        c
    }
}
struct Ready(Notify);
impl Wake for Ready {
    fn wake(self: Arc<Self>) {
        self.0.notify_one()
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.notify_one()
    }
}
struct Request {
    address: Address,
    ready: Completion,
}
enum Completion {
    Tcp(oneshot::Sender<DuplexStream>),
    Resolve(oneshot::Sender<Ipv4Addr>),
}
impl Completion {
    fn is_closed(&self) -> bool {
        match self {
            Self::Tcp(tx) => tx.is_closed(),
            Self::Resolve(tx) => tx.is_closed(),
        }
    }
}
struct Flow {
    handle: SocketHandle,
    io: DuplexStream,
    waiting: Option<(oneshot::Sender<DuplexStream>, DuplexStream)>,
    closed: bool,
}
impl Flow {
    fn pump(&mut self, s: &mut tcp::Socket, cx: &mut Context<'_>) -> bool {
        if let Some((tx, _)) = &self.waiting {
            if tx.is_closed() {
                s.abort();
                return false;
            }
            if s.state() == tcp::State::Established {
                if let Some((tx, client)) = self.waiting.take()
                    && tx.send(client).is_err()
                {
                    s.abort();
                    return false;
                }
            } else {
                return s.is_open();
            }
        }
        while s.can_recv() {
            let n = s.recv(|bytes| match Pin::new(&mut self.io).poll_write(cx, bytes) {
                Poll::Ready(Ok(n)) => (n, Some(n)),
                Poll::Pending => (0, Some(0)),
                _ => (0, None),
            });
            match n {
                Ok(Some(0)) => break,
                Ok(Some(_)) => (),
                _ => {
                    s.abort();
                    return false;
                }
            }
        }
        if !s.may_recv() && !self.closed {
            self.closed = true;
            let _ = Pin::new(&mut self.io).poll_shutdown(cx);
        }
        while s.can_send() {
            let n = s.send(|bytes| {
                let mut buf = ReadBuf::new(bytes);
                match Pin::new(&mut self.io).poll_read(cx, &mut buf) {
                    Poll::Ready(Ok(())) => {
                        let n = buf.filled().len();
                        (n, Some(n))
                    }
                    Poll::Pending => (0, None),
                    Poll::Ready(Err(_)) => (0, Some(0)),
                }
            });
            match n {
                Ok(Some(0)) => {
                    s.close();
                    break;
                }
                Ok(Some(_)) => (),
                _ => break,
            }
        }
        s.is_open() || s.can_recv()
    }
}
struct Lookup {
    handle: dns::QueryHandle,
    req: Request,
}
struct Stack {
    dev: Link,
    iface: Interface,
    sockets: SocketSet<'static>,
    dns: SocketHandle,
    pending: Vec<Lookup>,
    flows: Vec<Flow>,
    start: Instant,
    port: u16,
}
fn tcp_socket() -> tcp::Socket<'static> {
    let buffer = || tcp::SocketBuffer::new(vec![0; 65536]);
    let mut tcp = tcp::Socket::new(buffer(), buffer());
    tcp.set_timeout(Some(smoltcp::time::Duration::from_secs(60)));
    tcp
}
impl Stack {
    fn new(ip: Ipv4Addr, mtu: usize, servers: &[Ipv4Addr]) -> io::Result<Self> {
        let mut dev = Link {
            rx: VecDeque::new(),
            tx: vec![],
            mtu,
        };
        let mut cfg = Config::new(HardwareAddress::Ip);
        cfg.random_seed = getrandom::u64().map_err(|_| io::Error::other("RNG unavailable"))?;
        let port = 49152 + (cfg.random_seed % 16384) as u16;
        let mut iface = Interface::new(cfg, &mut dev, Clock::ZERO);
        iface.update_ip_addrs(|ips| {
            let _ = ips.push(IpCidr::new(IpAddress::Ipv4(ip), 0));
        });
        let mut sockets = SocketSet::new(vec![]);
        let servers: Vec<_> = servers.iter().copied().map(IpAddress::Ipv4).collect();
        let dns = sockets.add(dns::Socket::new(&servers, vec![]));
        Ok(Self {
            dev,
            iface,
            sockets,
            dns,
            pending: vec![],
            flows: vec![],
            start: Instant::now(),
            port,
        })
    }
    fn poll(&mut self) {
        let t = Clock::from_millis(self.start.elapsed().as_millis() as i64);
        self.iface.poll(t, &mut self.dev, &mut self.sockets);
    }
    fn dial(&mut self, req: Request, ip: Ipv4Addr, peer: &Peer) {
        if !peer.covers(ip) || self.flows.len() >= 64 || req.ready.is_closed() {
            return;
        }
        let ready = match req.ready {
            Completion::Resolve(tx) => {
                let _ = tx.send(ip);
                return;
            }
            Completion::Tcp(tx) => tx,
        };
        let mut tcp = tcp_socket();
        self.port = self.port.checked_add(1).unwrap_or(49152);
        if tcp
            .connect(self.iface.context(), (ip, req.address.port()), self.port)
            .is_err()
        {
            return;
        }
        let (io, client) = tokio::io::duplex(65536);
        self.flows.push(Flow {
            handle: self.sockets.add(tcp),
            io,
            waiting: Some((ready, client)),
            closed: false,
        })
    }
    fn register(&mut self, req: Request, peer: &Peer, has_dns: bool) {
        if self.pending.len() + self.flows.len() >= 64 {
            return;
        }
        match &req.address {
            Address::SocketAddress(a) => {
                if let IpAddr::V4(ip) = a.ip() {
                    self.dial(req, ip, peer)
                }
            }
            Address::DomainNameAddress(name, _) => {
                if let Ok(ip) = name.parse::<Ipv4Addr>() {
                    self.dial(req, ip, peer);
                    return;
                }
                if has_dns
                    && let Ok(handle) = self.sockets.get_mut::<dns::Socket>(self.dns).start_query(
                        self.iface.context(),
                        name,
                        DnsQueryType::A,
                    )
                {
                    self.pending.push(Lookup { handle, req });
                }
            }
        }
    }
    fn progress(&mut self, peer: &Peer, waker: &Waker) {
        self.poll();
        for i in (0..self.pending.len()).rev() {
            let dns = self.sockets.get_mut::<dns::Socket>(self.dns);
            let q = &self.pending[i];
            if q.req.ready.is_closed() {
                dns.cancel_query(q.handle);
                self.pending.swap_remove(i);
                continue;
            }
            match dns.get_query_result(q.handle) {
                Ok(ips) => {
                    let item = self.pending.swap_remove(i);
                    if let Some(IpAddress::Ipv4(ip)) = ips.first() {
                        self.dial(item.req, *ip, peer)
                    }
                }
                Err(dns::GetQueryResultError::Pending) => (),
                Err(_) => {
                    self.pending.swap_remove(i);
                }
            }
        }
        let mut cx = Context::from_waker(waker);
        self.flows.retain_mut(|f| {
            let keep = f.pump(self.sockets.get_mut::<tcp::Socket>(f.handle), &mut cx);
            if !keep {
                self.sockets.remove(f.handle);
            }
            keep
        });
        self.poll();
    }
}
use std::sync::atomic::{AtomicU64, Ordering};
#[derive(Default)]
pub struct Counters {
    sent: AtomicU64,
    udp: AtomicU64,
    packets: AtomicU64,
    established: AtomicU64,
    resets: AtomicU64,
    terminal: std::sync::OnceLock<(io::ErrorKind, Option<i32>)>,
}
impl Counters {
    pub fn failure(&self) -> Option<(io::ErrorKind, Option<i32>)> {
        self.terminal.get().copied()
    }
    pub fn resets(&self) -> u64 {
        self.resets.load(Ordering::Relaxed)
    }
    pub fn read(&self) -> [u64; 4] {
        [&self.sent, &self.udp, &self.packets, &self.established].map(|v| v.load(Ordering::Relaxed))
    }
}
// Connected UDP can report a delayed error for a previous datagram. Leave
// retransmission to the WireGuard timer and keep the same pinned socket.
fn retry_delay(kind: io::ErrorKind, attempts: u8) -> Option<Duration> {
    match kind {
        io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionRefused if attempts < 3 => {
            Some(Duration::from_millis(125u64 << attempts))
        }
        _ => None,
    }
}
#[test]
fn udp_error_budget() {
    use io::ErrorKind::*;
    for kind in [ConnectionReset, ConnectionRefused] {
        assert_eq!(retry_delay(kind, 0), Some(Duration::from_millis(125)));
        assert_eq!(retry_delay(kind, 2), Some(Duration::from_millis(500)));
        assert_eq!(retry_delay(kind, 3), None);
    }
    for kind in [PermissionDenied, NetworkUnreachable, AddrNotAvailable] {
        assert_eq!(retry_delay(kind, 0), None);
    }
}
struct Datagram {
    remote: std::net::SocketAddrV4,
    payload: Vec<u8>,
    reply: mpsc::Sender<Vec<u8>>,
}
struct UdpFlow {
    remote: std::net::SocketAddrV4,
    handle: SocketHandle,
    reply: mpsc::Sender<Vec<u8>>,
}
fn udp_socket() -> udp::Socket<'static> {
    let buffer = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 16], vec![0; 32768]);
    udp::Socket::new(buffer(), buffer())
}
impl Stack {
    fn send_udp(&mut self, flows: &mut Vec<UdpFlow>, msg: Datagram, peer: &Peer) {
        if msg.reply.is_closed()
            || !peer.covers(*msg.remote.ip())
            || msg.payload.len() + 28 > peer.mtu()
        {
            return;
        }
        let handle = if let Some(flow) = flows
            .iter()
            .find(|f| f.reply.same_channel(&msg.reply) && f.remote == msg.remote)
        {
            flow.handle
        } else {
            if flows.len() >= 64 {
                return;
            }
            let mut socket = udp_socket();
            for _ in 0..=flows.len() {
                self.port = if self.port == 65535 {
                    49152
                } else {
                    self.port + 1
                };
                if flows
                    .iter()
                    .all(|f| self.sockets.get::<udp::Socket>(f.handle).endpoint().port != self.port)
                {
                    break;
                }
            }
            if socket.bind(self.port).is_err() {
                return;
            }
            let handle = self.sockets.add(socket);
            flows.push(UdpFlow {
                handle,
                remote: msg.remote,
                reply: msg.reply,
            });
            handle
        };
        let _ = self
            .sockets
            .get_mut::<udp::Socket>(handle)
            .send_slice(&msg.payload, (*msg.remote.ip(), msg.remote.port()));
    }
    fn receive_udp(&mut self, flows: &mut Vec<UdpFlow>) {
        flows.retain(|flow| {
            if flow.reply.is_closed() {
                self.sockets.remove(flow.handle);
                return false;
            }
            let socket = self.sockets.get_mut::<udp::Socket>(flow.handle);
            while let Ok((bytes, meta)) = socket.recv() {
                if meta.endpoint.addr == IpAddress::Ipv4(*flow.remote.ip())
                    && meta.endpoint.port == flow.remote.port()
                {
                    let _ = flow.reply.try_send(bytes.to_vec());
                }
            }
            true
        });
    }
}
pub struct Tunnel {
    packets: mpsc::Sender<Datagram>,
    pub counters: Arc<Counters>,
    tx: mpsc::Sender<Request>,
    driver: JoinHandle<io::Result<()>>,
}
impl Drop for Tunnel {
    fn drop(&mut self) {
        self.driver.abort()
    }
}
impl Tunnel {
    pub async fn start(o: Options, egress: &crate::egress::Egress) -> io::Result<Self> {
        let socket = egress.udp(o.local_port).await?;
        #[cfg(windows)]
        let selected = egress.index();
        let mut stack = Stack::new(o.ip, o.peer.mtu(), &o.dns)?;
        let (tx, mut requests) = mpsc::channel(64);
        let (packets, mut messages) = mpsc::channel(128);
        let mut udp_flows = vec![];
        let counters = Arc::new(Counters::default());
        let counts = counters.clone();
        let link = egress.clone();
        let worker = async move {
            let (host, port) = match o.pin {
                #[cfg(windows)]
                Some((addr, id))
                    if tokio::task::spawn_blocking({
                        let pin = id.clone();
                        let ip = *addr.ip();
                        move || crate::windows::matches_gateway(ip, &pin, selected)
                    })
                    .await
                    .unwrap_or(false) =>
                {
                    (addr.ip().to_string(), addr.port())
                }
                _ => (o.host, o.port),
            };
            let addr = link
                .resolve(&host, port)
                .await?
                .into_iter()
                .find(|a| a.is_ipv4())
                .ok_or(io::ErrorKind::AddrNotAvailable)?;
            socket.connect(addr).await?;
            let mut peer = o.peer;
            let ready = Arc::new(Ready(Notify::new()));
            let waker = Waker::from(ready.clone());
            let mut buf = vec![0u8; 65536];
            let mut consecutive = 0u8;
            let mut timer = tokio::time::interval(Duration::from_millis(250));
            timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                stack.progress(&peer, &waker);
                stack.receive_udp(&mut udp_flows);
                for packet in stack.dev.tx.drain(..) {
                    if let Ok(pkts) = peer.send(&packet) {
                        for b in pkts.udp {
                            socket.send(&b).await?;
                            counts.sent.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
                let t = Clock::from_millis(stack.start.elapsed().as_millis() as i64);
                let delay = stack
                    .iface
                    .poll_delay(t, &stack.sockets)
                    .map_or(250, |d| d.total_millis().min(250));
                tokio::select! {
                    msg=messages.recv()=>if let Some(msg)=msg{stack.send_udp(&mut udp_flows,msg,&peer)}else{return Ok(())},
                    req=requests.recv()=>if let Some(req)=req{stack.register(req,&peer,!o.dns.is_empty())}else{return Ok(())},
                    _=timer.tick()=>{if let Ok(pkts)=peer.tick(){for b in pkts.udp{socket.send(&b).await?;counts.sent.fetch_add(1,Ordering::Relaxed);}}},
                    _=ready.0.notified()=>{},
                    _=tokio::time::sleep(Duration::from_millis(delay.max(1)))=>{},
                    n=socket.recv(&mut buf)=>{
                        let n=match n {
                            Ok(n)=>n,
                            Err(e)=>{
                                let Some(delay)=retry_delay(e.kind(),consecutive) else {return Err(e)};
                                consecutive+=1;
                                counts.resets.fetch_add(1,Ordering::Relaxed);
                                tokio::time::sleep(delay).await;
                                continue;
                            }
                        };
                        counts.udp.fetch_add(1,Ordering::Relaxed);
                        if let Ok(pkts)=peer.receive(addr.ip(),&buf[..n]){
                            consecutive=0;
                            for b in pkts.udp{socket.send(&b).await?;counts.sent.fetch_add(1,Ordering::Relaxed);}
                            counts.packets.fetch_add(pkts.inbound.len() as u64,Ordering::Relaxed);stack.dev.rx.extend(pkts.inbound)
                        }
                    }
                }
            }
        };
        let report = counters.clone();
        let driver = tokio::spawn(async move {
            let outcome = worker.await;
            if let Err(e) = &outcome {
                let _ = report.terminal.set((e.kind(), e.raw_os_error()));
            }
            outcome
        });
        Ok(Self {
            tx,
            packets,
            driver,
            counters,
        })
    }
    pub(crate) async fn datagrams(
        &self,
        destination: Address,
        mut channel: crate::datagram::Channel,
    ) -> io::Result<()> {
        let remote = match destination {
            Address::SocketAddress(a) => a,
            address @ Address::DomainNameAddress(_, port) => {
                // Reuse the peer's own DNS and AllowedIPs checks. No system lookup.
                let (ready, rx) = oneshot::channel();
                self.tx
                    .send(Request {
                        address,
                        ready: Completion::Resolve(ready),
                    })
                    .await
                    .map_err(|_| io::ErrorKind::NotConnected)?;
                let ip = tokio::time::timeout(std::time::Duration::from_secs(8), rx)
                    .await?
                    .map_err(|_| io::ErrorKind::AddrNotAvailable)?;
                (ip, port).into()
            }
        };
        if !crate::datagram::allowed(remote) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let std::net::SocketAddr::V4(remote) = remote else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        let (reply, mut responses) = mpsc::channel(24);
        loop {
            tokio::select! {
                data=channel.input.recv()=>match data{
                    None=>return Ok(()),
                    Some(payload)=>self.packets.send(Datagram{remote,payload,reply:reply.clone()}).await.map_err(|_|io::ErrorKind::NotConnected)?,
                },
                Some(bytes)=responses.recv()=>channel.output.send(bytes).await?,
            }
        }
    }
    pub async fn connect(&self, address: Address) -> io::Result<DuplexStream> {
        let (ready, rx) = oneshot::channel();
        self.tx
            .send(Request {
                address,
                ready: Completion::Tcp(ready),
            })
            .await
            .map_err(|_| io::ErrorKind::NotConnected)?;
        let pipe = rx.await.map_err(|_| io::ErrorKind::ConnectionRefused)?;
        self.counters.established.fetch_add(1, Ordering::Relaxed);
        Ok(pipe)
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod integration;
