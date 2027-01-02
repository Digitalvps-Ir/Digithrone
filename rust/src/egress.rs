//! Optional per-listener outer socket binding. Direct rules still use the OS.
use std::io;
use tokio::net::{TcpStream, UdpSocket};
#[derive(Default, Clone)]
pub struct Egress {
    pub(crate) bootstrap: Option<crate::dns::Server>,
    #[cfg(windows)]
    pub(crate) binding: Option<crate::uplink::Binding>,
}
impl Egress {
    pub fn bootstrap_dns(&mut self, value: Option<crate::dns::Server>) {
        self.bootstrap = value;
    }
    pub(crate) async fn dial(&self, addr: std::net::SocketAddr) -> io::Result<TcpStream> {
        #[cfg(windows)]
        if let Some(ref binding) = self.binding {
            let socket = tokio::net::TcpSocket::new_v4()?;
            binding.bind(&socket)?;
            return socket.connect(addr).await;
        }
        TcpStream::connect(addr).await
    }

    #[cfg(windows)]
    pub fn select(alias: &str) -> crate::store::Result<Self> {
        Ok(Self {
            bootstrap: None,
            binding: Some(crate::uplink::Binding::select(alias)?),
        })
    }
    #[cfg(windows)]
    pub fn for_profile(
        p: &crate::store::Profile,
        pins: &crate::library::Pins,
    ) -> crate::store::Result<Self> {
        let Some((hash, guid, _)) = pins.get(&p.id) else {
            return Ok(Self::default());
        };
        if p.fingerprint() != *hash {
            return Err("Profile changed. Reselect its interface before connecting");
        }
        Ok(Self {
            bootstrap: None,
            binding: Some(crate::uplink::Binding::from_guid(guid)?),
        })
    }
    #[cfg(windows)]
    pub fn name(&self) -> Option<&str> {
        self.binding.as_ref().map(|n| n.alias())
    }
    #[cfg(windows)]
    pub(crate) fn index(&self) -> Option<u32> {
        self.binding.as_ref().map(|n| n.index())
    }
    pub(crate) async fn udp(&self, port: u16) -> io::Result<UdpSocket> {
        #[cfg(windows)]
        if let Some(ref binding) = self.binding {
            let socket =
                UdpSocket::bind((crate::uplink::udp_source(binding.index())?, port)).await?;
            binding.bind(&socket)?;
            return Ok(socket);
        }
        UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, port)).await
    }
    pub(crate) async fn resolve(
        &self,
        host: &str,
        port: u16,
    ) -> io::Result<Vec<std::net::SocketAddr>> {
        if let Some(ref dns) = self.bootstrap {
            return dns.lookup(host, port, self, None, None).await;
        }
        #[cfg(windows)]
        if let Some(ref binding) = self.binding {
            return binding.lookup(host, port).await;
        }
        Ok(tokio::net::lookup_host((host, port))
            .await?
            .filter(std::net::SocketAddr::is_ipv4)
            .take(32)
            .collect())
    }
    pub(crate) async fn tcp(&self, host: &str, port: u16) -> io::Result<TcpStream> {
        #[cfg(windows)]
        let bound = self.binding.is_some();
        #[cfg(not(windows))]
        let bound = false;
        if bound || self.bootstrap.is_some() {
            let mut last = io::ErrorKind::AddrNotAvailable.into();
            for dest in self.resolve(host, port).await? {
                match self.dial(dest).await {
                    Ok(stream) => return Ok(stream),
                    Err(e) => last = e,
                }
            }
            return Err(last);
        }
        TcpStream::connect((host, port)).await
    }
}
