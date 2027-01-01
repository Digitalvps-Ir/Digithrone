//! Optional per-listener outer socket binding. Direct rules still use the OS.
use std::io;
use tokio::net::{TcpStream, UdpSocket};
#[derive(Default, Clone)]
pub struct Egress {
    #[cfg(windows)]
    pub(crate) binding: Option<crate::uplink::Binding>,
}
impl Egress {
    #[cfg(windows)]
    pub fn select(alias: &str) -> crate::store::Result<Self> {
        Ok(Self {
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
    pub(crate) async fn tcp(&self, host: &str, port: u16) -> io::Result<TcpStream> {
        #[cfg(windows)]
        if let Some(ref binding) = self.binding {
            let mut last = io::ErrorKind::AddrNotAvailable.into();
            for addr in tokio::net::lookup_host((host, port))
                .await?
                .filter(|a| a.is_ipv4())
            {
                let socket = tokio::net::TcpSocket::new_v4()?;
                binding.bind(&socket)?;
                match socket.connect(addr).await {
                    Ok(s) => return Ok(s),
                    Err(e) => last = e,
                }
            }
            return Err(last);
        }
        TcpStream::connect((host, port)).await
    }
}
