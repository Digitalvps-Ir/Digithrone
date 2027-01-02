//! Windows IPv4 route ownership. Every row is created on a new temporary
//! Wintun interface. Existing routes are never edited or removed.
use std::{io, net::Ipv4Addr};
use windows_sys::Win32::{NetworkManagement::IpHelper::*, Networking::WinSock::*};
fn addr(ip: Ipv4Addr) -> SOCKADDR_INET {
    SOCKADDR_INET {
        Ipv4: SOCKADDR_IN {
            sin_family: AF_INET,
            sin_port: 0,
            sin_zero: [0; 8],
            sin_addr: IN_ADDR {
                S_un: IN_ADDR_0 {
                    S_addr: u32::from_ne_bytes(ip.octets()),
                },
            },
        },
    }
}
#[derive(Default)]
pub(crate) struct Owned(Vec<MIB_IPFORWARD_ROW2>);
impl Owned {
    pub fn capture(index: u32) -> io::Result<Self> {
        let mut routes = Self::default();
        for first in [0, 128] {
            let mut row = MIB_IPFORWARD_ROW2::default();
            // The initializer supplies Windows' default lifetimes and protocol.
            unsafe { InitializeIpForwardEntry(&mut row) }
            row.InterfaceIndex = index;
            row.Metric = 0;
            row.DestinationPrefix.Prefix = addr(Ipv4Addr::new(first, 0, 0, 0));
            row.DestinationPrefix.PrefixLength = 1;
            row.SitePrefixLength = 1;
            row.NextHop = addr(Ipv4Addr::UNSPECIFIED);
            let err = unsafe { CreateIpForwardEntry2(&row) };
            if err != 0 {
                return Err(io::Error::from_raw_os_error(err as i32));
            }
            routes.0.push(row);
            let err = unsafe { GetIpForwardEntry2(&mut row) };
            if err != 0 {
                return Err(io::Error::from_raw_os_error(err as i32));
            }
        }
        Ok(routes)
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        for row in self.0.drain(..).rev() {
            // The adapter and its unique index stay alive until this runs.
            unsafe { DeleteIpForwardEntry2(&row) };
        }
    }
}
pub fn check_conflict() -> io::Result<()> {
    check_table(false, false)
}
pub fn require_isolated_lab() -> io::Result<()> {
    check_table(true, false)
}
pub(crate) fn check_virtual_range() -> io::Result<()> {
    check_table(false, true)
}
fn check_table(lab: bool, fake: bool) -> io::Result<()> {
    // Refuse to race an existing Stable tunnel even with nonstandard prefixes.
    let mut luid = windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH::default();
    if unsafe { ConvertInterfaceAliasToLuid(windows_sys::core::w!("throne-tun"), &mut luid) } == 0 {
        return Err(io::ErrorKind::AddrInUse.into());
    }
    let mut routes = vec![0u32; 16384];
    let mut rlen = 65536;
    // Reject another VPN's /1 pair, even when it has a different interface.
    unsafe {
        let err = GetIpForwardTable(routes.as_mut_ptr().cast(), &mut rlen, 0);
        if err != 0 {
            return Err(io::Error::from_raw_os_error(err as i32));
        }
        let count = routes[0] as usize;
        if count > 65532 / size_of::<MIB_IPFORWARDROW>() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let rows =
            std::slice::from_raw_parts(routes.as_ptr().add(1).cast::<MIB_IPFORWARDROW>(), count);
        if rows.iter().any(|r| {
            let mask = u32::from_be(r.dwForwardMask);
            let dst = u32::from_be(r.dwForwardDest);
            let shared = mask & 0xfffe0000;
            (fake && mask != 0 && (dst & shared) == (0xc6120000 & shared))
                || lab && r.dwForwardMask == 0
                || r.dwForwardMask == u32::from_ne_bytes([128, 0, 0, 0])
                || r.dwForwardDest == u32::from_ne_bytes([192, 0, 2, 0])
        }) {
            return Err(io::ErrorKind::AddrInUse.into());
        }
    }
    Ok(())
}
