//! Windows interface identity and TCP ownership for Split Apps.
mod resolver;
use crate::{
    policy::{self, Adapter, Plan},
    store::{Result, Snapshot},
    tun::Underlay,
};
use std::{
    ffi::CStr, future::Future, io, net::SocketAddr, os::windows::io::AsRawSocket, pin::Pin,
    ptr::null,
};
use tokio::net::{TcpSocket, TcpStream};
use windows_sys::Win32::{
    Foundation::*, NetworkManagement::IpHelper::*, Networking::WinSock::*, System::Threading::*,
};
#[derive(Clone)]
struct Nic {
    alias: String,
    id: String,
    index: u32,
    metric: u32,
}
fn inventory() -> Result<Vec<Nic>> {
    interfaces(false)
}
pub fn check_vpn_idle() -> Result<()> {
    interfaces(true).map(|_| ())
}
fn interfaces(check_vpn: bool) -> Result<Vec<Nic>> {
    let mut bytes = 16384;
    for _ in 0..3 {
        if bytes > 4 * 1024 * 1024 {
            return Err("Adapter table too large");
        }
        let mut data = vec![0u64; (bytes as usize).div_ceil(8)];
        let mut cur = data.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: IP Helper populates a linked list and all strings inside the
        // live aligned allocation. Copy all referenced fields before returning.
        unsafe {
            match GetAdaptersAddresses(AF_INET.into(), 0x8e, null(), cur, &mut bytes) {
                ERROR_BUFFER_OVERFLOW => continue,
                NO_ERROR => (),
                _ => return Err("Cannot list Windows adapters"),
            }
            let mut list = vec![];
            while !cur.is_null() {
                let n = &*cur;
                cur = n.Next;
                if check_vpn {
                    if n.OperStatus != 1 {
                        continue;
                    }
                    let mut vpn = matches!(n.IfType, 23 | 131);
                    for p in [n.FriendlyName, n.Description] {
                        if p.is_null() {
                            continue;
                        }
                        let mut len = 0;
                        while len < 1024 && *p.add(len) != 0 {
                            len += 1
                        }
                        if len == 1024 {
                            return Err("Invalid adapter label");
                        }
                        let label = String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
                            .to_ascii_lowercase();
                        vpn |= [
                            "wintun",
                            "wireguard",
                            "tap-windows",
                            "sing-tun",
                            "throne-tun",
                            "zeltun",
                            "ovpn-dco",
                            "openvpn",
                        ]
                        .iter()
                        .any(|key| label.contains(key));
                    }
                    if vpn {
                        return Err("ابتدا اتصال VPN دیگر را متوقف کنید");
                    }
                    continue;
                }
                if !matches!(n.IfType, 6 | 71)
                    || n.OperStatus != 1
                    || n.FirstGatewayAddress.is_null()
                    || n.FirstUnicastAddress.is_null()
                    || n.FriendlyName.is_null()
                    || n.AdapterName.is_null()
                {
                    continue;
                }
                let index = n.Anonymous1.Anonymous.IfIndex;
                let id = CStr::from_ptr(n.AdapterName.cast())
                    .to_string_lossy()
                    .to_ascii_lowercase();
                let mut len = 0;
                while len < 1024 && *n.FriendlyName.add(len) != 0 {
                    len += 1
                }
                if len == 0 || len == 1024 || index == 0 || id.is_empty() {
                    continue;
                }
                let alias =
                    String::from_utf16_lossy(std::slice::from_raw_parts(n.FriendlyName, len));
                list.push(Nic {
                    alias,
                    id,
                    index,
                    metric: n.Ipv4Metric,
                })
            }
            list.sort_by_key(|n| (n.metric, n.index));
            return Ok(list);
        }
    }
    Err("Adapter list changed")
}
pub(crate) fn pid(local: SocketAddr, remote: SocketAddr) -> Option<u32> {
    let (SocketAddr::V4(l), SocketAddr::V4(r)) = (local, remote) else {
        return None;
    };
    let mut size = 16384;
    for _ in 0..3 {
        if size > 16 * 1024 * 1024 {
            return None;
        }
        let mut buf = vec![0u32; (size as usize).div_ceil(4)];
        // SAFETY: MIB_TCPTABLE_OWNER_PID begins with one DWORD and contains
        // DWORD-aligned entries. Check the returned count against capacity.
        unsafe {
            match GetExtendedTcpTable(
                buf.as_mut_ptr().cast(),
                &mut size,
                0,
                AF_INET.into(),
                TCP_TABLE_OWNER_PID_ALL,
                0,
            ) {
                ERROR_INSUFFICIENT_BUFFER => continue,
                NO_ERROR => (),
                _ => return None,
            }
            let n = buf[0] as usize;
            if n > (buf.len() - 1) * 4 / size_of::<MIB_TCPROW_OWNER_PID>() {
                return None;
            }
            let rows =
                std::slice::from_raw_parts(buf.as_ptr().add(1).cast::<MIB_TCPROW_OWNER_PID>(), n);
            let mut hits = rows.iter().filter(|row| {
                row.dwLocalAddr.to_ne_bytes() == l.ip().octets()
                    && row.dwRemoteAddr.to_ne_bytes() == r.ip().octets()
                    && u16::from_be(row.dwLocalPort as u16) == l.port()
                    && u16::from_be(row.dwRemotePort as u16) == r.port()
                    && matches!(row.dwState, 3..=5)
            });
            let hit = hits.next()?;
            return (hit.dwOwningPid != 0 && hits.next().is_none()).then_some(hit.dwOwningPid);
        }
    }
    None
}
pub(crate) fn udp_pid(local: SocketAddr) -> Option<u32> {
    let SocketAddr::V4(addr) = local else {
        return None;
    };
    let mut size = 16384;
    for _ in 0..3 {
        if size > 16 * 1024 * 1024 {
            return None;
        }
        let mut storage = vec![0u32; (size as usize).div_ceil(4)];
        // The owner-PID table starts with a DWORD and contains DWORD-aligned entries.
        unsafe {
            match GetExtendedUdpTable(
                storage.as_mut_ptr().cast(),
                &mut size,
                0,
                AF_INET.into(),
                UDP_TABLE_OWNER_PID,
                0,
            ) {
                ERROR_INSUFFICIENT_BUFFER => continue,
                NO_ERROR => (),
                _ => return None,
            }
            let n = storage[0] as usize;
            if n > (storage.len() - 1) * 4 / size_of::<MIB_UDPROW_OWNER_PID>() {
                return None;
            }
            let rows = std::slice::from_raw_parts(
                storage.as_ptr().add(1).cast::<MIB_UDPROW_OWNER_PID>(),
                n,
            );
            let mut rows = rows.iter().filter(|r| {
                u16::from_be(r.dwLocalPort as u16) == addr.port()
                    && (r.dwLocalAddr == 0 || r.dwLocalAddr.to_ne_bytes() == addr.ip().octets())
            });
            let id = rows.next()?.dwOwningPid;
            return (id != 0 && rows.all(|r| r.dwOwningPid == id)).then_some(id);
        }
    }
    None
}
pub fn adapter_id(alias: &str) -> Result<String> {
    Ok(Binding::select(alias)?.id().to_owned())
}
pub fn aliases() -> Result<Vec<String>> {
    Ok(inventory()?.into_iter().map(|n| n.alias).collect())
}
#[derive(Clone)]
pub(crate) struct Binding(Nic);
impl Binding {
    pub(crate) fn select(alias: &str) -> Result<Self> {
        let mut items = inventory()?.into_iter().filter(|n| n.alias == alias);
        let nic = items
            .next()
            .ok_or("Requested network interface unavailable")?;
        if items.next().is_some() {
            return Err("Ambiguous network interface");
        }
        Ok(Self(nic))
    }
    pub(crate) fn id(&self) -> &str {
        &self.0.id
    }
    pub(crate) fn from_guid(guid: &str) -> Result<Self> {
        let mut found = inventory()?
            .into_iter()
            .filter(|n| n.id.eq_ignore_ascii_case(guid));
        let n = found.next().ok_or("Selected adapter is offline")?;
        if found.next().is_some() {
            return Err("Adapter identity is ambiguous");
        }
        Ok(Self(n))
    }
    pub(crate) fn alias(&self) -> &str {
        &self.0.alias
    }
    pub(crate) fn index(&self) -> u32 {
        self.0.index
    }
    pub(crate) async fn lookup(&self, host: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
        self.validate()?;
        let results = resolver::lookup(host, port, self.index()).await?;
        self.validate()?;
        Ok(results)
    }
    fn validate(&self) -> io::Result<()> {
        if !inventory()
            .map_err(io::Error::other)?
            .iter()
            .any(|n| n.index == self.0.index && n.id == self.0.id)
        {
            return Err(io::ErrorKind::NetworkUnreachable.into());
        }
        Ok(())
    }
    pub(crate) fn bind(&self, socket: &impl AsRawSocket) -> io::Result<()> {
        self.validate()?;
        bind_interface(socket, self.0.index)
    }
}
// Pin the source as well as IP_UNICAST_IF on a single-address NIC. Re-read
// after DHCP changes. For multiple addresses Windows chooses on that NIC.
pub(crate) fn udp_source(index: u32) -> io::Result<std::net::Ipv4Addr> {
    use std::net::Ipv4Addr;
    let mut storage = vec![0u32; 16384];
    let mut size = 65536;
    // SAFETY: IP Helper writes a DWORD count followed by DWORD-aligned rows.
    let rows = unsafe {
        let code = GetIpAddrTable(storage.as_mut_ptr().cast(), &mut size, 0);
        if code != 0 {
            return Err(io::Error::from_raw_os_error(code as i32));
        }
        let count = storage[0] as usize;
        if count > (65536 - 4) / size_of::<MIB_IPADDRROW_XP>() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        std::slice::from_raw_parts(storage.as_ptr().add(1).cast::<MIB_IPADDRROW_XP>(), count)
    };
    let mut ips = rows
        .iter()
        .filter(|r| r.dwIndex == index)
        .map(|r| Ipv4Addr::from(r.dwAddr.to_ne_bytes()))
        .filter(|a| !a.is_unspecified() && !a.is_loopback() && !a.is_link_local());
    let first = ips.next().ok_or(io::ErrorKind::AddrNotAvailable)?;
    Ok(if ips.next().is_some() {
        Ipv4Addr::UNSPECIFIED
    } else {
        first
    })
}
fn bind_interface(socket: &impl AsRawSocket, index: u32) -> io::Result<()> {
    let idx = index.to_be_bytes();
    // Windows IP_UNICAST_IF takes an IPv4 interface index in network byte order.
    // The socket and buffer are valid throughout this synchronous call.
    if unsafe {
        setsockopt(
            socket.as_raw_socket() as usize,
            IPPROTO_IP,
            IP_UNICAST_IF,
            idx.as_ptr(),
            4,
        )
    } != 0
    {
        return Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }));
    }
    Ok(())
}
pub struct WindowsUnderlay {
    nics: Vec<Nic>,
}
impl WindowsUnderlay {
    pub fn inspect_only() -> Self {
        Self { nics: Vec::new() }
    }
    pub fn plan(s: &Snapshot) -> Result<(Self, Plan)> {
        let nics = inventory()?;
        let adapters = nics
            .iter()
            .map(|n| Adapter {
                id: &n.id,
                name: &n.alias,
            })
            .collect::<Vec<_>>();
        let plan = policy::compile(s, &adapters)?;
        Ok((Self { nics }, plan))
    }
    pub fn prepare(
        snapshot: &Snapshot,
        mut link: crate::egress::Egress,
    ) -> Result<(crate::egress::Egress, Option<crate::tun::Apps>)> {
        let (driver, mut policy) = Self::plan(snapshot)?;
        if let Some(vpn) = policy.vpn.take() {
            if link.name().is_some_and(|name| name != vpn) {
                return Err("VPN and profile interface rules conflict");
            }
            if link.name().is_none() {
                link = crate::egress::Egress::select(&vpn)?
            }
        }
        let apps = if policy.bindings.is_empty() && matches!(policy.mode.as_str(), "" | "off") {
            None
        } else {
            Some(crate::tun::Apps {
                driver: std::sync::Arc::new(driver),
                policy,
            })
        };
        Ok((link, apps))
    }
    pub fn count(&self) -> usize {
        self.nics.len()
    }
    fn index(&self, alias: Option<&str>) -> io::Result<u32> {
        let nic = self
            .nics
            .iter()
            .find(|n| alias.is_none_or(|a| n.alias == a))
            .ok_or(io::ErrorKind::NetworkUnreachable)?;
        let live = inventory().map_err(io::Error::other)?;
        live.iter()
            .find(|n| n.id == nic.id && n.index == nic.index)
            .map(|n| n.index)
            .ok_or(io::ErrorKind::NetworkUnreachable.into())
    }
}
fn image_name(process: u32, check: impl FnOnce() -> Option<u32>) -> Option<String> {
    let mut len = 32768;
    let mut path = vec![0u16; len as usize];
    // SAFETY: query only the image path. Close the handle even if the process exits.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if h.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(h, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
    }
    if check() != Some(process) {
        return None;
    }
    String::from_utf16(&path[..len as usize]).ok()
}
impl Underlay for WindowsUnderlay {
    fn resolve<'a>(
        &'a self,
        host: &'a str,
        port: u16,
        interface: Option<&'a str>,
    ) -> crate::tun::Resolution<'a> {
        Box::pin(async move {
            let idx = self.index(interface)?;
            let answers = resolver::lookup(host, port, idx).await?;
            if self.index(interface)? != idx {
                return Err(io::ErrorKind::NetworkUnreachable.into());
            }
            Ok(answers)
        })
    }
    fn owner(&self, local: SocketAddr, remote: SocketAddr) -> Option<String> {
        let process = pid(local, remote)?;
        image_name(process, || pid(local, remote))
    }
    fn udp_owner(&self, local: SocketAddr) -> Option<String> {
        image_name(udp_pid(local)?, || udp_pid(local))
    }
    fn direct_udp<'a>(
        &'a self,
        remote: SocketAddr,
        alias: Option<&'a str>,
    ) -> Pin<Box<dyn Future<Output = io::Result<tokio::net::UdpSocket>> + Send + 'a>> {
        Box::pin(async move {
            let idx = self.index(alias)?;
            let socket = tokio::net::UdpSocket::bind((udp_source(idx)?, 0)).await?;
            bind_interface(&socket, self.index(alias)?)?;
            socket.connect(remote).await?;
            Ok(socket)
        })
    }
    fn direct<'a>(
        &'a self,
        remote: SocketAddr,
        interface: Option<&'a str>,
    ) -> Pin<Box<dyn Future<Output = io::Result<TcpStream>> + Send + 'a>> {
        Box::pin(async move {
            if remote.is_ipv6() {
                return Err(io::ErrorKind::Unsupported.into());
            }
            let socket = TcpSocket::new_v4()?;
            bind_interface(&socket, self.index(interface)?)?;
            socket.connect(remote).await
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn owns_loopback_connection() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let c = std::net::TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (_peer, _) = l.accept().unwrap();
        let local = c.local_addr().unwrap();
        let remote = c.peer_addr().unwrap();
        let driver = WindowsUnderlay { nics: vec![] };
        assert_eq!(pid(local, remote), Some(std::process::id()));
        let name = driver.owner(local, remote).unwrap();
        assert!(name.to_lowercase().ends_with(".exe"));
        assert!(driver.index(Some("unavailable")).is_err());
        let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        assert_eq!(driver.udp_owner(udp.local_addr().unwrap()), Some(name));
    }
}
