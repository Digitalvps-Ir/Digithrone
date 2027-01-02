//! Windows packet pump. Own only the adapter created by this invocation.
//! Capture uses temporary /1 routes. Never modify any physical adapter.
use crate::tun::Ingress;
use futures_util::{SinkExt, StreamExt};
use sha2::{Digest, Sha256};
use std::{io, net::Ipv4Addr, os::windows::fs::OpenOptionsExt, sync::Arc, time::Duration};
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinHandle,
};
use wintun::{Adapter, Session};
const DLL_SHA: &str = "e5da8447dc2c320edc0fc52fa01885c103de8c118481f683643cacc3220dafce";
fn failure(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}
pub fn driver() -> io::Result<wintun::Wintun> {
    let path = std::env::current_exe()?
        .with_file_name("wintun.dll")
        .canonicalize()?;
    // Refuse replacement or writes between verifying and loading the module.
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)?;
    if file.metadata()?.len() > 2_000_000 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut digest = Sha256::new();
    io::copy(&mut file, &mut digest)?;
    if format!("{:x}", digest.finalize()) != DLL_SHA {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // SAFETY: absolute path, verified amd64 Wintun 0.14.1 from the signed distribution.
    unsafe { wintun::load_from_path(&path) }.map_err(failure)
}
pub struct Device {
    routes: Option<crate::routes::Owned>,
    session: Arc<Session>,
    stop: Option<oneshot::Sender<()>>,
    pump: Option<JoinHandle<io::Result<()>>>,
    reader: Option<JoinHandle<()>>,
    pub index: u32,
}
impl Device {
    /// Scope the lab path to a documentation-only /30, never the default route.
    pub fn isolated(ingress: Ingress) -> io::Result<Self> {
        Self::open(ingress, false)
    }
    pub fn capture(ingress: Ingress) -> io::Result<Self> {
        Self::open(ingress, true)
    }
    pub fn stopped(&self) -> bool {
        self.pump.as_ref().is_none_or(|t| t.is_finished())
            || self.reader.as_ref().is_none_or(|t| t.is_finished())
    }
    fn open(mut ingress: Ingress, capture: bool) -> io::Result<Self> {
        if capture {
            crate::routes::check_conflict()?;
        }
        let driver = driver()?;
        let name = format!("DigiThrone-Rust-{}", std::process::id());
        let adapter = Adapter::create(&driver, &name, "DigiThrone", None).map_err(failure)?;
        let index = adapter.get_adapter_index().map_err(failure)?;
        let session = Arc::new(adapter.start_session(0x400000).map_err(failure)?);
        use windows_sys::Win32::{NetworkManagement::IpHelper::*, Networking::WinSock::*};
        // Configure only the newly created interface. Netsh can return success
        // before any IPv4 address is usable in Windows Sandbox.
        let mut row = MIB_UNICASTIPADDRESS_ROW::default();
        unsafe { InitializeUnicastIpAddressEntry(&mut row) };
        row.InterfaceIndex = index;
        row.Address = SOCKADDR_INET {
            Ipv4: SOCKADDR_IN {
                sin_family: AF_INET,
                sin_port: 0,
                sin_zero: [0; 8],
                sin_addr: IN_ADDR {
                    S_un: IN_ADDR_0 {
                        S_addr: u32::from_ne_bytes(Ipv4Addr::new(192, 0, 2, 1).octets()),
                    },
                },
            },
        };
        row.OnLinkPrefixLength = 30;
        row.DadState = IpDadStatePreferred;
        let err = unsafe { CreateUnicastIpAddressEntry(&row) };
        if err != 0 {
            return Err(io::Error::from_raw_os_error(err as i32));
        }
        let ready = (0..50).any(|_| {
            let mut probe = row;
            if unsafe { GetUnicastIpAddressEntry(&mut probe) } == 0
                && probe.DadState == IpDadStatePreferred
            {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
            false
        });
        if !ready {
            return Err(io::Error::other("Wintun address did not become ready"));
        }
        // Only the just-created Wintun adapter, before adding any routes.
        // SetIpInterfaceEntry requires SitePrefixLength=0 for IPv4.
        let mut iface = MIB_IPINTERFACE_ROW::default();
        unsafe { InitializeIpInterfaceEntry(&mut iface) };
        iface.Family = AF_INET;
        iface.InterfaceIndex = index;
        let err = unsafe { GetIpInterfaceEntry(&mut iface) };
        if err != 0 {
            return Err(io::Error::from_raw_os_error(err as i32));
        }
        if iface.NlMtu != u32::from(ingress.mtu) {
            iface.NlMtu = u32::from(ingress.mtu);
            iface.SitePrefixLength = 0;
            let err = unsafe { SetIpInterfaceEntry(&mut iface) };
            if err != 0 {
                return Err(io::Error::from_raw_os_error(err as i32));
            }
            if unsafe { GetIpInterfaceEntry(&mut iface) } != 0
                || iface.NlMtu != u32::from(ingress.mtu)
            {
                return Err(io::Error::other("Windows did not apply TUN MTU"));
            }
        }
        let routes = if capture {
            Some(crate::routes::Owned::capture(index)?)
        } else {
            None
        };
        let (send, mut incoming) = mpsc::channel(128);
        let source = session.clone();
        let reader = tokio::task::spawn_blocking(move || {
            let mut pieces = crate::fragments::Cache::default();
            while let Ok(packet) = source.receive_blocking() {
                let bytes = packet.bytes();
                if bytes.len() >= 20
                    && bytes[0] >> 4 == 4
                    && bytes[12..16] == [192, 0, 2, 1]
                    && (capture || bytes[16..20] == [192, 0, 2, 2])
                    && let Some(data) = pieces.accept(bytes, std::time::Instant::now())
                    && send.blocking_send(data).is_err()
                {
                    break;
                }
            }
        });
        let (stop, mut end) = oneshot::channel();
        let output = session.clone();
        let pump = tokio::spawn(async move {
            let mut packet_id = 0u16;
            let result=async{
                loop{
                    tokio::select!{
                        biased;
                        _=&mut end=>return Ok(()),
                        data=ingress.packets.next()=>{
                            let data=data.ok_or(io::ErrorKind::BrokenPipe)??;
                            if data.len()>usize::from(ingress.mtu) && data.get(9)==Some(&17){
                                packet_id=packet_id.wrapping_add(1);
                                for piece in crate::fragments::replies(&data,ingress.mtu,packet_id){
                                    let mut packet=output.allocate_send_packet(piece.len() as u16).map_err(failure)?;
                                    packet.bytes_mut().copy_from_slice(&piece);
                                    output.send_packet(packet);
                                }
                                continue
                            }
                            let len=u16::try_from(data.len()).map_err(failure)?;
                            let mut packet=output.allocate_send_packet(len).map_err(failure)?;
                            packet.bytes_mut().copy_from_slice(&data);
                            output.send_packet(packet);
                        }
                        bytes=incoming.recv()=>{
                            let bytes=bytes.ok_or(io::ErrorKind::BrokenPipe)?;
                            tokio::time::timeout(Duration::from_secs(2),ingress.packets.send(bytes)).await.map_err(failure)??;
                        }
                    }
                }
            }.await;
            drop(incoming);
            let _ = output.shutdown();
            ingress.shutdown().await;
            result
        });
        Ok(Self {
            routes,
            session,
            stop: Some(stop),
            pump: Some(pump),
            reader: Some(reader),
            index,
        })
    }
    pub async fn shutdown(mut self) -> io::Result<()> {
        drop(self.routes.take());
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        let result = self.pump.take().unwrap().await.map_err(failure)?;
        self.reader.take().unwrap().await.map_err(failure)?;
        result
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        drop(self.routes.take());
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        let _ = self.session.shutdown();
    }
}
