//! TCP packet ingress shared by adapter and in-memory tests.
//! No adapter is installed by this layer. The caller supplies process resolution
//! and a direct dialer which MUST bind a real non-tunnel interface.
use crate::policy::{AppDecision, Plan};
use futures_util::StreamExt;
use netstack_smoltcp::{Stack, StackBuilder};
use std::{future::Future, io, net::SocketAddr, pin::Pin, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional},
    net::TcpStream,
    task::JoinSet,
    time::timeout,
};

pub trait Underlay: Send + Sync + 'static {
    fn owner(&self, local: SocketAddr, remote: SocketAddr) -> Option<String>;
    fn direct<'a>(
        &'a self,
        remote: SocketAddr,
        interface: Option<&'a str>,
    ) -> Pin<Box<dyn Future<Output = io::Result<TcpStream>> + Send + 'a>>;
}
pub struct Ingress {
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
impl Ingress {
    pub fn start(
        proxy: SocketAddr,
        plan: Plan,
        underlay: Arc<dyn Underlay>,
        mtu: u16,
    ) -> io::Result<Self> {
        if !proxy.ip().is_loopback() || proxy.port() == 0 || !(1280..=9000).contains(&mtu) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // An unsupported VPN pin must never turn into an arbitrary uplink.
        if plan.vpn.is_some() {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let (packets, runner, _, tcp) = StackBuilder::default()
            .enable_tcp(true)
            .enable_udp(false)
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
        let mut tcp = tcp.ok_or(io::ErrorKind::Unsupported)?;
        workers.spawn(async move{
        let mut jobs=JoinSet::new();
        loop{
            tokio::select!{
                Some(_)=jobs.join_next(),if !jobs.is_empty()=>(),
                item=tcp.next(),if jobs.len()<128=>{
                    let Some((mut flow,local,remote))=item else{break};
                    let driver=underlay.clone();
                    let action=plan.decision(driver.owner(local,remote).as_deref());
                    jobs.spawn(async move{
                        let dial=async{match action{
                            AppDecision::Block=>Err(io::ErrorKind::PermissionDenied.into()),
                            AppDecision::Routed=>outbound(proxy,remote).await,
                            AppDecision::Direct(name)=>driver.direct(remote,name.as_deref()).await,
                        }};
                        if let Ok(Ok(mut socket))=timeout(Duration::from_secs(20),dial).await{
                            let _=copy_bidirectional(&mut flow,&mut socket).await;
                        }
                    });
                }
            }
        }
        jobs.shutdown().await;Ok(())
    });
        Ok(Self { packets, workers })
    }
    pub async fn shutdown(mut self) {
        self.workers.shutdown().await;
    }
}
