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
type Pair = (SocketAddr, SocketAddr);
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
            .send((self.pair, self.id, data))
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
    pub(crate) async fn serve(&self, remote: SocketAddr, mut channel: Channel) -> io::Result<()> {
        let dest = Address::SocketAddress(remote);
        match &*self.cfg {
            Backend::Shadowsocks(server) => {
                let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await?;
                self.egress.bind_udp(&socket)?;
                let peer =
                    tokio::net::lookup_host((server.addr().host().as_str(), server.addr().port()))
                        .await?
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
            Backend::Stream(s) => {
                let session = s.session(&dest, &self.egress, true).await?;
                let (client, mut pipe) = tokio::io::duplex(64 * 1024);
                tokio::select! {r=channel.framed(client)=>r,r=session.packets(&mut pipe)=>r}
            }
            #[cfg(windows)]
            Backend::Advanced(s) => s.packets(remote, &self.egress, channel).await,
            Backend::Running(wg) => wg.datagrams(remote, channel).await,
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
fn allowed(remote: SocketAddr) -> bool {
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
    let (mut reader, mut writer) = socket.split();
    let mut flows: HashMap<Pair, Flow> = HashMap::new();
    let (replies, mut incoming) = mpsc::channel::<Reply>(128);
    let mut sessions = JoinSet::new();
    let mut queries = JoinSet::new();
    let mut next = 0u64;
    let mut reap = tokio::time::interval(Duration::from_secs(5));
    let max = usize::from(mtu) - 28;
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
                if !allowed(remote)||data.len()>max{continue}
                let path=router.as_ref().map(|r|r.decide(&Address::SocketAddress(remote))).unwrap_or(PathChoice::Proxy);
                if path==PathChoice::Block{continue}
                if remote.port()==53{
                    if queries.len()<64{queries.spawn(async move{
                        let answer=timeout(Duration::from_secs(5),dns(proxy,remote,&data)).await.ok()?.ok()?;
                        Some((answer,remote,local))
                    });}
                    continue
                }
                let pair=(local,remote);
                let action=match apps.classify_udp(local) {
                    AppDecision::Block=>{flows.remove(&pair);continue}
                    AppDecision::Routed if path==PathChoice::Direct=>AppDecision::Direct(None),
                    a=>a
                };
                if flows.get(&pair).is_some_and(|f| f.input.is_closed() || f.action!=action || f.last.elapsed()>=IDLE){flows.remove(&pair);}
                if !flows.contains_key(&pair){
                    if flows.len()>=LIMIT||sessions.len()>=LIMIT{continue}
                    let (input,rx)=mpsc::channel(24);
                    next=next.wrapping_add(1);
                    let channel=Channel{input:rx,output:Output{pair,id:next,replies:replies.clone()}};
                    let route=action.clone();
                    let driver=apps.driver.clone();
                    let via=relay.clone();
                    let task=sessions.spawn(async move{
                        match route{
                            AppDecision::Routed=>via.ok_or(io::ErrorKind::Unsupported)?.serve(remote,channel).await,
                            AppDecision::Direct(alias)=>{
                                let s=driver.direct_udp(remote,alias.as_deref()).await?;
                                channel.direct(s).await
                            }
                            AppDecision::Block=>Err(io::ErrorKind::PermissionDenied.into())
                        }
                    });
                    flows.insert(pair,Flow{id:next,action,input,task,last:Instant::now()});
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
                pair: (self.address, remote),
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
    #[test]
    fn refuse_unsafe_destinations() {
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
