//! Bounded UDP sessions. One carrier per original socket pair and routing decision.
//! Nothing falls back to the system route on a proxy or ownership failure.
use crate::{
    egress::Egress,
    policy::AppDecision,
    routing::{PathChoice, Router},
    transport::{Backend, Traffic},
    tun::{Apps, dns},
};
use futures_util::{SinkExt, StreamExt};
use shadowsocks::{
    config::ServerType,
    context::Context,
    relay::{
        socks5::Address,
        udprelay::{ProxySocket, proxy_socket::UdpSocketType},
    },
};
use std::{
    collections::HashMap,
    io,
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::UdpSocket,
    sync::mpsc,
    task::{AbortHandle, JoinSet},
    time::{Instant, timeout},
};
type Pair = (SocketAddr, Address);
type Reply = (Pair, u64, Vec<u8>);
const LIMIT: usize = 128;
const IDLE: Duration = Duration::from_secs(60);
#[derive(Clone)]
pub(crate) struct Relay {
    pub cfg: Arc<Backend>,
    pub egress: Egress,
    pub traffic: Arc<Traffic>,
}
pub(crate) struct Output {
    pair: Pair,
    id: u64,
    replies: mpsc::Sender<Reply>,
}
impl Output {
    pub async fn send(&self, data: Vec<u8>) -> io::Result<()> {
        self.replies
            .send((self.pair.clone(), self.id, data))
            .await
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}
pub(crate) struct Channel {
    pub input: mpsc::Receiver<Vec<u8>>,
    pub output: Output,
}
impl Channel {
    pub async fn framed<T: AsyncRead + AsyncWrite + Unpin>(mut self, stream: T) -> io::Result<()> {
        let (mut r, mut w) = tokio::io::split(stream);
        let upload = async {
            while let Some(data) = self.input.recv().await {
                w.write_u16(u16::try_from(data.len()).map_err(|_| io::ErrorKind::InvalidInput)?)
                    .await?;
                w.write_all(&data).await?;
                w.flush().await?;
            }
            Ok::<(), io::Error>(())
        };
        // A concurrent write must never cancel a partially read length or payload.
        let download = async {
            loop {
                let n = r.read_u16().await? as usize;
                let mut data = vec![0; n];
                r.read_exact(&mut data).await?;
                self.output.send(data).await?;
            }
        };
        tokio::select! {r=upload=>r,r=download=>r}
    }
    async fn direct(mut self, socket: UdpSocket) -> io::Result<()> {
        let mut buf = vec![0; 65536];
        loop {
            tokio::select! {
                data=self.input.recv()=>match data {Some(b)=>{socket.send(&b).await?;},None=>return Ok(())},
                n=socket.recv(&mut buf)=>self.output.send(buf[..n?].to_vec()).await?,
            }
        }
    }
}
impl Relay {
    pub(crate) async fn serve(&self, remote: SocketAddr, channel: Channel) -> io::Result<()> {
        self.serve_address(Address::SocketAddress(remote), channel)
            .await
    }
    async fn serve_address(&self, dest: Address, mut channel: Channel) -> io::Result<()> {
        match &*self.cfg {
            Backend::Shadowsocks(server) => {
                let socket = self.egress.udp(0).await?;
                let peer = self
                    .egress
                    .resolve(&server.addr().host(), server.addr().port())
                    .await?
                    .into_iter()
                    .find(SocketAddr::is_ipv4)
                    .ok_or(io::ErrorKind::AddrNotAvailable)?;
                socket.connect(peer).await?;
                let socket = ProxySocket::from_socket(
                    UdpSocketType::Client,
                    Context::new_shared(ServerType::Local),
                    server,
                    shadowsocks::net::UdpSocket::from(socket),
                );
                let mut buf = vec![0; 65536];
                loop {
                    tokio::select! {
                        data=channel.input.recv()=>match data{Some(b)=>{socket.send(&dest,&b).await.map_err(io::Error::other)?;},None=>return Ok(())},
                        res=socket.recv(&mut buf)=>{
                            let (n,from,_)=res.map_err(io::Error::other)?;
                            if from==dest{channel.output.send(buf[..n].to_vec()).await?;}
                        }
                    }
                }
            }
            Backend::Gateway(g) => g.udp(&dest, &self.egress, channel).await,
            Backend::Stream(s) => {
                let session = s.session(&dest, &self.egress, true).await?;
                let (client, mut pipe) = tokio::io::duplex(64 * 1024);
                tokio::select! {r=channel.framed(client)=>r,r=session.packets(&mut pipe)=>r}
            }
            #[cfg(windows)]
            Backend::Advanced(s) => s.packets(&dest, &self.egress, channel).await,
            Backend::Running(wg) => wg.datagrams(dest, channel).await,
            Backend::WireGuard(_) => Err(io::ErrorKind::NotConnected.into()),
        }
    }
}
struct Flow {
    id: u64,
    action: AppDecision,
    input: mpsc::Sender<Vec<u8>>,
    task: AbortHandle,
    last: Instant,
}
impl Drop for Flow {
    fn drop(&mut self) {
        self.task.abort()
    }
}
pub(crate) fn allowed(remote: SocketAddr) -> bool {
    matches!(remote,std::net::SocketAddr::V4(v) if v.port()!=0 && !v.ip().is_loopback() && !v.ip().is_unspecified() && !v.ip().is_broadcast() && !v.ip().is_multicast() && !v.ip().is_link_local())
}
pub(crate) async fn run(
    socket: netstack_smoltcp::UdpSocket,
    proxy: SocketAddr,
    apps: Arc<Apps>,
    router: Option<Arc<Router>>,
    relay: Option<Relay>,
    mtu: u16,
) -> io::Result<()> {
    let (reader, writer) = socket.split();
    forward(
        reader.map(|(data, local, remote)| (data, local, Address::SocketAddress(remote))),
        Box::pin(writer.with(|(data, from, to): Packet| async move {
            let Address::SocketAddress(ip) = from else {
                return Err(io::Error::from(io::ErrorKind::InvalidInput));
            };
            Ok((data, ip, to))
        })),
        Path {
            dns_proxy: Some(proxy),
            apps: Some(apps),
            router,
            relay,
            mtu,
            fixed: None,
        },
    )
    .await
}
type Packet = (Vec<u8>, Address, SocketAddr);
struct Path {
    dns_proxy: Option<SocketAddr>,
    apps: Option<Arc<Apps>>,
    router: Option<Arc<Router>>,
    relay: Option<Relay>,
    fixed: Option<AppDecision>,
    mtu: u16,
}

fn decode(frame: &[u8]) -> Option<(Address, Vec<u8>)> {
    if frame.get(..3)? != [0, 0, 0] {
        return None;
    }
    let (remote, start) = match frame.get(3)? {
        1 => {
            let ip = Ipv4Addr::from(<[u8; 4]>::try_from(frame.get(4..8)?).ok()?);
            (
                Address::SocketAddress(
                    (ip, u16::from_be_bytes(frame.get(8..10)?.try_into().ok()?)).into(),
                ),
                10,
            )
        }
        3 => {
            let end = 5 + usize::from(*frame.get(4)?);
            let host = std::str::from_utf8(frame.get(5..end)?).ok()?;
            if !host.is_ascii() || host.trim() != host {
                return None;
            }
            let port = u16::from_be_bytes(frame.get(end..end + 2)?.try_into().ok()?);
            if port == 0 {
                return None;
            }
            let name = crate::profile_edit::valid_host(host).ok()?;
            let dest = if let Ok(ip) = name.parse::<std::net::IpAddr>() {
                Address::SocketAddress((ip, port).into())
            } else {
                if name == "localhost" || name.ends_with(".localhost") {
                    return None;
                }
                Address::DomainNameAddress(name, port)
            };
            (dest, end + 2)
        }
        _ => return None,
    };
    if let Address::SocketAddress(ip) = &remote
        && !allowed(*ip)
    {
        return None;
    }
    Some((remote, frame[start..].to_vec()))
}

/// RFC 1928 UDP for IPv4 and hostnames. Control lifetime, source endpoint
/// and Windows owner are pinned. A SOCKS request never invokes the TUN DNS shim.
pub(crate) async fn associate(
    mut control: tokio::net::TcpStream,
    requested: Address,
    apps: Option<Arc<Apps>>,
    router: Option<Arc<Router>>,
    relay: Relay,
    decision: AppDecision,
) -> io::Result<()> {
    let peer = control.peer_addr()?;
    let permitted = matches!(&requested, Address::SocketAddress(SocketAddr::V4(a)) if a.ip().is_unspecified() || a.ip().is_loopback() && std::net::IpAddr::V4(*a.ip())==peer.ip());
    if !permitted || decision == AppDecision::Block {
        control.write_all(&[5, 2, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
        return Ok(());
    }
    #[cfg(windows)]
    let owner =
        crate::uplink::pid(peer, control.local_addr()?).ok_or(io::ErrorKind::PermissionDenied)?;
    let socket = Arc::new(UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?);
    let [a, b] = socket.local_addr()?.port().to_be_bytes();
    control.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, a, b]).await?;
    let port = requested.port();
    let input = socket.clone();
    let reader = futures_util::stream::unfold(
        (input, vec![0u8; 65536], None),
        move |(s, mut buf, mut pinned)| async move {
            loop {
                let (n, from) = s.recv_from(&mut buf).await.ok()?;
                if from.ip() != peer.ip()
                    || (port != 0 && port != from.port())
                    || pinned.is_some_and(|x| x != from)
                {
                    continue;
                }
                let Some((dest, data)) = decode(&buf[..n]) else {
                    continue;
                };
                if pinned.is_none() {
                    #[cfg(windows)]
                    if crate::uplink::udp_pid(from) != Some(owner) {
                        continue;
                    }
                    s.connect(from).await.ok()?;
                    pinned = Some(from);
                }
                return Some(((data, from, dest), (s, buf, pinned)));
            }
        },
    );
    let writer =
        futures_util::sink::unfold(socket, |s, (data, from, _client): Packet| async move {
            let mut frame = vec![0, 0, 0];
            match from {
                Address::SocketAddress(SocketAddr::V4(a)) => {
                    frame.push(1);
                    frame.extend_from_slice(&a.ip().octets());
                    frame.extend_from_slice(&a.port().to_be_bytes());
                }
                Address::DomainNameAddress(name, port) => {
                    frame.extend_from_slice(&[3, name.len() as u8]);
                    frame.extend_from_slice(name.as_bytes());
                    frame.extend_from_slice(&port.to_be_bytes());
                }
                _ => return Err(io::ErrorKind::Unsupported.into()),
            }
            frame.extend_from_slice(&data);
            s.send(&frame).await?;
            Ok::<_, io::Error>(s)
        });
    let path = Path {
        apps,
        router,
        relay: Some(relay),
        fixed: Some(decision),
        dns_proxy: None,
        mtu: 1500,
    };
    tokio::select! {
        _=control.read_u8()=>Ok(()),
        result=forward(Box::pin(reader),Box::pin(writer),path)=>result
    }
}
// Only translate DNS to TCP if it would keep exactly the same proxy route.
// Windows may own DNS on behalf of an application. Never guess a missing owner.
fn destination(dst: &Address, router: Option<&Router>, owner: AppDecision) -> (AppDecision, bool) {
    let path = router.map_or(PathChoice::Proxy, |r| {
        if let Address::SocketAddress(a) = dst
            && a.port() != 53
            && r.dns.reverse
        {
            return r.hinted(*a, r.names.observed(a.ip()).as_deref(), 2);
        }
        r.decide_udp(dst)
    });
    let action = match (path, owner) {
        (PathChoice::Block, _) | (_, AppDecision::Block) => AppDecision::Block,
        (_, d @ AppDecision::Direct(_)) => d,
        (PathChoice::Direct, AppDecision::Routed) => AppDecision::Direct(None),
        (PathChoice::Proxy, AppDecision::Routed) => AppDecision::Routed,
    };
    let translate = dst.port() == 53
        && action == AppDecision::Routed
        && router.is_none_or(|r| r.decide(dst) == PathChoice::Proxy);
    // A conflicting TCP rule must not send a proxied DNS request in
    // plaintext when an encrypted resolver was explicitly selected.
    if dst.port() == 53
        && action == AppDecision::Routed
        && !translate
        && router.is_some_and(|r| r.dns.inspect_queries())
    {
        return (AppDecision::Block, false);
    }
    (action, translate)
}
// Only reached after a Direct decision. A domain decision must not turn
// into an IP block bypass or a lookup on another adapter.
async fn direct_address(
    dst: &Address,
    driver: Option<&dyn crate::tun::Underlay>,
    alias: Option<&str>,
    router: Option<&Router>,
) -> io::Result<SocketAddr> {
    let candidates = match dst {
        Address::SocketAddress(a) => vec![*a],
        Address::DomainNameAddress(name, port) => {
            let lookup = async {
                if let Some(r) = router {
                    r.resolve_direct(name, *port, driver, alias).await
                } else if let Some(d) = driver {
                    d.resolve(name, *port, alias).await
                } else if alias.is_none() {
                    Egress::default().resolve(name, *port).await
                } else {
                    Err(io::ErrorKind::NetworkUnreachable.into())
                }
            };
            timeout(Duration::from_secs(5), lookup).await??
        }
    };
    candidates
        .into_iter()
        .find(|a| {
            a.port() == dst.port()
                && allowed(*a)
                && router
                    .is_none_or(|r| r.decide_udp(&Address::SocketAddress(*a)) != PathChoice::Block)
        })
        .ok_or(io::ErrorKind::PermissionDenied.into())
}
async fn forward(
    mut reader: impl futures_util::Stream<Item = (Vec<u8>, SocketAddr, Address)> + Unpin,
    mut writer: impl futures_util::Sink<Packet, Error = io::Error> + Unpin,
    path: Path,
) -> io::Result<()> {
    let Path {
        apps,
        router,
        relay,
        mtu,
        dns_proxy,
        fixed,
    } = path;
    let limit = if fixed.is_some() { 16 } else { LIMIT };

    let mut flows: HashMap<Pair, Flow> = HashMap::new();
    let (replies, mut incoming) = mpsc::channel::<Reply>(128);
    let mut sessions = JoinSet::new();
    let mut queries = JoinSet::new();
    let mut next = 0u64;
    let mut reap = tokio::time::interval(Duration::from_secs(5));
    let max = usize::from(mtu) - 28;
    #[cfg(windows)]
    let max = if fixed.is_none() {
        max.max(crate::fragments::PAYLOAD)
    } else {
        max
    };
    loop {
        tokio::select! {
            _=reap.tick()=>flows.retain(|_,f|!f.task.is_finished()&&f.last.elapsed()<IDLE),
            Some(_)=sessions.join_next(),if !sessions.is_empty()=>(),
            Some(result)=queries.join_next(),if !queries.is_empty()=>{
                if let Ok(Some(message))=result{writer.send(message).await?;}
            }
            Some((pair,id,data))=incoming.recv()=>{
                if let Some(flow)=flows.get_mut(&pair) && flow.id==id && data.len()<=max {
                    flow.last=Instant::now();
                    if let Some(ref r)=relay{r.traffic.down.fetch_add(data.len() as u64,Relaxed);}
                    writer.send((data,pair.1,pair.0)).await?;
                }
            }
            message=reader.next()=>{
                let Some((data,local,remote))=message else{break};
                if matches!(&remote,Address::SocketAddress(a) if !allowed(*a))||data.len()>max{continue}
                let pair=(local,remote.clone());
                let remote=if dns_proxy.is_some() && let Some(r)=router.as_deref() && r.dns.fake_ip
                    && let Address::SocketAddress(ip)=&remote && crate::dns::names::reserved(ip.ip()){
                    let Ok(host)=r.names.mapped(ip.ip()) else {continue};
                    Address::DomainNameAddress(host,ip.port())
                } else {remote};
                let owner=fixed.clone().unwrap_or_else(||apps.as_ref().map_or(AppDecision::Block,|a|a.classify_udp(local)));
                let (action,translate)=if matches!(remote,Address::DomainNameAddress(..)) && router.is_some(){(owner,false)}else{destination(&remote,router.as_deref(),owner)};
                if action==AppDecision::Block {flows.remove(&pair);continue}
                if flows.get(&pair).is_some_and(|f| f.input.is_closed() || f.action!=action || f.last.elapsed()>=IDLE){flows.remove(&pair);}
                if translate && let Some(proxy)=dns_proxy && let Address::SocketAddress(ip)=remote {
                    let Ok(ip)=router.as_deref().map_or(Ok(ip),|r|r.remote_dns(ip)) else {continue};
                    if queries.len()<64{
                        let secure=router.as_ref().and_then(|r|r.dns.handler(ip));
                        let rules=router.clone();
                        queries.spawn(async move{
                        if let Some(r)=rules.as_deref() && r.dns.fake_ip && let Some(answer)=r.names.synthesize(&data).ok()?{
                            return Some((answer,remote,local));
                        }
                        let answer=timeout(Duration::from_secs(5),dns(proxy,ip,secure.as_ref(),&data)).await.ok()?.ok()?;
                        if let Some(r)=rules.as_deref() && r.dns.reverse {r.names.observe(&data,&answer)}
                        Some((answer,remote,local))
                    });}
                    continue
                }
                if !flows.contains_key(&pair){
                    if flows.len()>=limit||sessions.len()>=limit{continue}
                    let (input,rx)=mpsc::channel(24);
                    next=next.wrapping_add(1);
                    let channel=Channel{input:rx,output:Output{pair:pair.clone(),id:next,replies:replies.clone()}};
                    let route=action.clone();
                    let driver=apps.as_ref().map(|a|a.driver.clone());
                    let via=relay.clone();
                    let rules=router.clone();
                    let task=sessions.spawn(async move{
                        // One DNS decision per UDP association, never stall the shared ingress loop.
                        let (route,target)=if let Some(r)=rules.as_deref() && matches!(remote,Address::DomainNameAddress(..)){
                            let alias=match &route{AppDecision::Direct(name)=>name.as_deref(),_=>None};
                            let via_driver=if dns_proxy.is_some() || matches!(route,AppDecision::Direct(_)){driver.as_deref()}else{None};let (choice,addr)=r.select(&remote,2,via_driver,alias).await?;
                            let effective=match (choice,route){
                                (PathChoice::Block,_)=>AppDecision::Block,
                                (_,d @ AppDecision::Direct(_))=>d,
                                (PathChoice::Direct,_)=>AppDecision::Direct(None),
                                _=>AppDecision::Routed
                            };
                            (effective,addr)
                        }else{(route,None)};
                        match route{
                            AppDecision::Routed=>{
                                let driver=if dns_proxy.is_some(){driver.as_deref()}else{None};
                                let remote=if let Some(r)=rules.as_deref(){r.proxy_address(remote,2,driver).await?}else{remote};
                                via.ok_or(io::ErrorKind::Unsupported)?.serve_address(remote,channel).await
                            },
                            AppDecision::Direct(alias)=>{
                                let remote=target.map(Address::SocketAddress).unwrap_or(remote);
                                let remote=direct_address(&remote, driver.as_deref(),alias.as_deref(),rules.as_deref()).await?;
                                if dns_proxy.is_some() && rules.as_ref().is_some_and(|r| r.dns.fake_ip) && crate::dns::names::reserved(remote.ip()){return Err(io::ErrorKind::PermissionDenied.into())}
                                let s=if let Some(driver)=driver{driver.direct_udp(remote,alias.as_deref()).await?}
                                else if alias.is_none(){
                                    let s=UdpSocket::bind((Ipv4Addr::UNSPECIFIED,0)).await?;
                                    s.connect(remote).await?;s
                                }else{return Err(io::ErrorKind::PermissionDenied.into())};
                                channel.direct(s).await
                            }
                            AppDecision::Block=>Err(io::ErrorKind::PermissionDenied.into())
                        }
                    });
                    flows.insert(pair.clone(),Flow{id:next,action,input,task,last:Instant::now()});
                }
                if let Some(flow)=flows.get_mut(&pair){
                    let len=data.len();
                    if flow.input.try_send(data).is_ok(){
                        flow.last=Instant::now();
                        if let Some(ref r)=relay{r.traffic.up.fetch_add(len as u64,Relaxed);}
                    }
                }
            }
        }
    }
    Ok(())
}

impl crate::transport::Listener {
    /// An explicit one-shot carrier diagnostic. No raw datagram socket is
    /// exposed to other processes and the system resolver is not consulted.
    pub async fn check_udp(&self, remote: SocketAddr, packet: Vec<u8>) -> io::Result<Vec<u8>> {
        if !allowed(remote) || packet.len() > 1472 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let (input, rx) = mpsc::channel(1);
        let (replies, mut incoming) = mpsc::channel(1);
        let channel = Channel {
            input: rx,
            output: Output {
                pair: (self.address, Address::SocketAddress(remote)),
                id: 0,
                replies,
            },
        };
        input
            .send(packet)
            .await
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        timeout(Duration::from_secs(8),async{
            tokio::select!{
                biased;
                Some((_,_,bytes))=incoming.recv()=>Ok(bytes),
                done=self.datagrams.serve(remote,channel)=>{done?;Err(io::ErrorKind::UnexpectedEof.into())}
            }
        }).await?
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::Listener;
    use shadowsocks::{config::ServerConfig, crypto::CipherKind};
    #[test]
    fn rejects_bad_domain_frames() {
        for name in [
            "localhost",
            "x.localhost",
            "127.0.0.1",
            "127.1",
            "255.255.255.255",
            "not a name",
            "a.b#c",
            "::1",
            "224.0.0.9",
            "169.254.1.1",
        ] {
            let mut data = vec![0, 0, 0, 3, name.len() as u8];
            data.extend_from_slice(name.as_bytes());
            data.extend_from_slice(&53u16.to_be_bytes());
            assert!(decode(&data).is_none(), "{name}");
        }
    }
    #[tokio::test]
    async fn direct_dns_propagates_the_binding_and_checks_numeric_denies() {
        struct Driver;
        impl crate::tun::Underlay for Driver {
            fn owner(&self, _: SocketAddr, _: SocketAddr) -> Option<String> {
                None
            }
            fn resolve<'a>(
                &'a self,
                host: &'a str,
                port: u16,
                alias: Option<&'a str>,
            ) -> crate::tun::Resolution<'a> {
                Box::pin(async move {
                    assert_eq!((host, port), ("demo.invalid", 443));
                    if alias != Some("test-wifi") {
                        return Err(io::ErrorKind::NetworkUnreachable.into());
                    }
                    Ok([
                        "127.0.0.1:443",
                        "198.51.100.1:2443",
                        "192.0.2.7:443",
                        "198.51.100.2:443",
                    ]
                    .map(|s| s.parse().unwrap())
                    .into())
                })
            }
            fn direct<'a>(
                &'a self,
                _: SocketAddr,
                _: Option<&'a str>,
            ) -> std::pin::Pin<
                Box<
                    dyn std::future::Future<Output = io::Result<tokio::net::TcpStream>> + Send + 'a,
                >,
            > {
                unreachable!()
            }
        }
        let d = Address::DomainNameAddress("demo.invalid".into(), 443);
        let r=Router::load(&serde_json::json!({"final":-2,"rules":[{"action":"reject","network":"udp","ip_cidr":["192.0.2.0/24"]}]}),std::path::Path::new(".")).unwrap();
        assert_eq!(
            direct_address(&d, Some(&Driver), Some("test-wifi"), Some(&r))
                .await
                .unwrap(),
            "198.51.100.2:443".parse().unwrap()
        );
        for driver in [None, Some(&Driver as &dyn crate::tun::Underlay)] {
            assert_eq!(
                direct_address(&d, driver, Some("gone"), None)
                    .await
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::NetworkUnreachable
            );
        }
    }
    #[test]
    fn dns_honors_blocks_pins_and_network_specific_routes() {
        use AppDecision::{Block, Direct, Routed};
        let remote = &Address::SocketAddress("192.0.2.2:53".parse().unwrap());
        let pinned = Direct(Some("ethernet".into()));
        let r = |network: &str, action: &str| {
            let mut rule = serde_json::json!({"action":action,"network":network,"port":53});
            if action == "route" {
                rule["outbound"] = serde_json::json!(-2);
            }
            Router::load(
                &serde_json::json!({"final":-1,"rules":[rule]}),
                std::path::Path::new("."),
            )
            .unwrap()
        };
        let mut conflict = r("tcp", "route");
        conflict
            .dns
            .edit(3, "https://dns.example@192.0.2.9/dns-query")
            .unwrap();
        assert_eq!(destination(remote, Some(&conflict), Routed), (Block, false));
        assert_eq!(
            destination(remote, Some(&conflict), pinned.clone()),
            (pinned.clone(), false)
        );
        assert_eq!(destination(remote, None, Block), (Block, false));
        assert_eq!(destination(remote, None, Routed), (Routed, true));
        assert_eq!(
            destination(remote, None, pinned.clone()),
            (pinned.clone(), false)
        );
        assert_eq!(
            destination(remote, Some(&r("udp", "reject")), pinned),
            (Block, false)
        );
        assert_eq!(
            destination(remote, Some(&r("udp", "route")), Routed),
            (Direct(None), false)
        );
        assert_eq!(
            destination(remote, Some(&r("tcp", "route")), Routed),
            (Routed, false)
        );
        assert_eq!(
            destination(remote, Some(&r("tcp", "reject")), Routed),
            (Routed, false)
        );
    }
    #[tokio::test]
    async fn encrypted_udp_round_trip() {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let server = ServerConfig::new(
            socket.local_addr().unwrap(),
            "fixture",
            CipherKind::CHACHA20_POLY1305,
        )
        .unwrap();
        let peer = ProxySocket::from_socket(
            UdpSocketType::Server,
            Context::new_shared(ServerType::Server),
            &server,
            shadowsocks::net::UdpSocket::from(socket),
        );
        let listener = Listener::bind(server).await.unwrap();
        let remote = "198.51.100.8:443".parse().unwrap();
        let responder = async {
            let mut buf = [0; 2000];
            let (n, from, dst, _) = peer.recv_from(&mut buf).await.unwrap();
            assert_eq!(dst, Address::SocketAddress(remote));
            assert_eq!(&buf[..n], b"query");
            peer.send_to(from, &dst, b"answer").await.unwrap();
        };
        let request = async {
            assert_eq!(
                listener.check_udp(remote, b"query".to_vec()).await.unwrap(),
                b"answer"
            );
        };
        timeout(Duration::from_secs(5), async {
            tokio::join!(responder, request);
        })
        .await
        .unwrap();
        listener.shutdown().await
    }
    #[tokio::test]
    async fn socks_udp_source_framing_and_shutdown() {
        use tokio::net::TcpStream;
        timeout(Duration::from_secs(8), async {
            let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let server = ServerConfig::new(
                socket.local_addr().unwrap(),
                "fixture",
                CipherKind::CHACHA20_POLY1305,
            )
            .unwrap();
            let peer = ProxySocket::from_socket(
                UdpSocketType::Server,
                Context::new_shared(ServerType::Server),
                &server,
                shadowsocks::net::UdpSocket::from(socket),
            );
            let listener = Listener::bind(server).await.unwrap();
            let mut ctl = TcpStream::connect(listener.address).await.unwrap();
            let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let [a, b] = udp.local_addr().unwrap().port().to_be_bytes();
            ctl.write_all(&[5, 1, 0, 5, 3, 0, 1, 0, 0, 0, 0, a, b])
                .await
                .unwrap();
            let mut reply = [0; 12];
            ctl.read_exact(&mut reply).await.unwrap();
            assert_eq!(&reply[..10], &[5, 0, 5, 0, 0, 1, 127, 0, 0, 1]);
            let dest = (
                Ipv4Addr::LOCALHOST,
                u16::from_be_bytes([reply[10], reply[11]]),
            );
            let alien = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let mut pkt = [0, 0, 0, 1, 198, 51, 100, 8, 1, 187, 7];
            alien.send_to(&pkt, dest).await.unwrap();
            pkt[2] = 1;
            udp.send_to(&pkt, dest).await.unwrap();
            let mut buf = [0u8; 256];
            assert!(
                timeout(Duration::from_millis(100), peer.recv_from(&mut buf))
                    .await
                    .is_err()
            );
            pkt[2] = 0;
            for i in [3, 4, 5] {
                pkt[10] = i;
                udp.send_to(&pkt, dest).await.unwrap();
                let (n, from, to, _) = peer.recv_from(&mut buf).await.unwrap();
                assert_eq!(to.to_string(), "198.51.100.8:443");
                assert_eq!(&buf[..n], &[i]);
                peer.send_to(from, &to, &[i + 1]).await.unwrap();
                let (n, _) = udp.recv_from(&mut buf).await.unwrap();
                pkt[10] += 1;
                assert_eq!(&buf[..n], &pkt);
            }
            let mut domain = vec![0, 0, 0, 3, 12];
            domain.extend_from_slice(b"test.invalid");
            domain.extend_from_slice(&[1, 187, 42]);
            udp.send_to(&domain, dest).await.unwrap();
            let (n, from, to, _) = peer.recv_from(&mut buf).await.unwrap();
            assert_eq!(to, Address::DomainNameAddress("test.invalid".into(), 443));
            assert_eq!(&buf[..n], &[42]);
            peer.send_to(from, &to, &[43]).await.unwrap();
            let (n, _) = udp.recv_from(&mut buf).await.unwrap();
            *domain.last_mut().unwrap() = 43;
            assert_eq!(&buf[..n], domain.as_slice());
            drop(ctl);
            for _ in 0..50 {
                if UdpSocket::bind(dest).await.is_ok() {
                    listener.shutdown().await;
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("association still listening after TCP closed")
        })
        .await
        .unwrap()
    }
    #[test]
    fn refuse_unsafe_destinations() {
        for name in [
            "localhost",
            "bad.localhost",
            "127.0.0.1",
            "127.1",
            "0",
            "0x7f000001",
            "x/y",
            "",
            "a..b",
            "::1",
            "name@host",
        ] {
            let mut bytes = vec![0, 0, 0, 3, name.len() as u8];
            bytes.extend_from_slice(name.as_bytes());
            bytes.extend_from_slice(&[0, 53, 1]);
            assert!(decode(&bytes).is_none());
        }
        let d = b"\0\0\0\x03\x0ctest.invalid\x01\xbb";
        for n in 0..d.len() {
            assert!(decode(&d[..n]).is_none())
        }
        assert!(decode(d).is_some());
        for value in [
            "127.0.0.1:80",
            "224.0.0.1:5353",
            "0.0.0.0:123",
            "255.255.255.255:67",
            "192.0.2.1:0",
            "[::1]:443",
            "169.254.1.1:80",
        ] {
            assert!(!allowed(value.parse().unwrap()));
        }
    }
}
