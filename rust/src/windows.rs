//! Per-user Windows adapters. No elevated privileges, services or registry writes.
use crate::store::{MAX_BYTES, Result, Snapshot, decode};
use std::{
    io::Read,
    net::ToSocketAddrs,
    path::PathBuf,
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*, NetworkManagement::IpHelper::*, Security::Cryptography::*,
};
use zeroize::{Zeroize, Zeroizing};

pub(crate) fn path() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?)
            .join("DigiThronePulseDesktop")
            .join("digithrone-v3.dpapi"),
    )
}
pub fn installed() -> Result<Snapshot> {
    decode(unprotect(source()?)?)
}
pub(crate) fn source() -> Result<Vec<u8>> {
    let path = path()?;
    let mut input = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| "No DigiThrone v3 store for this user")?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut input)
        .map_err(|_| "Unable to read v3 store")?;
    if input.is_empty() || input.len() > MAX_BYTES {
        return Err("Invalid v3 size");
    }
    Ok(input)
}
pub(crate) fn unprotect(mut input: Vec<u8>) -> Result<Zeroizing<Vec<u8>>> {
    if input.is_empty() || input.len() > MAX_BYTES {
        return Err("Bad encrypted data");
    }
    let src = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_mut_ptr(),
    };
    let mut dst = CRYPT_INTEGER_BLOB::default();
    // SAFETY: src remains live throughout the call. DPAPI gives us a LocalAlloc
    // buffer which must be freed exactly once, after copying and erasing it.
    let bytes = unsafe {
        if CryptUnprotectData(
            &src,
            null_mut(),
            null(),
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut dst,
        ) == 0
            || dst.pbData.is_null()
        {
            return Err("Windows could not unlock this store");
        }
        let buf = std::slice::from_raw_parts_mut(dst.pbData, dst.cbData as usize);
        let copy = Zeroizing::new(buf.to_vec());
        buf.zeroize();
        LocalFree(dst.pbData.cast());
        copy
    };
    Ok(bytes)
}

pub fn measure(host: &str, probes: u8, timeout_ms: u16) -> Result<crate::policy::Quality> {
    let ip = (host, 0)
        .to_socket_addrs()
        .map_err(|_| "DNS")?
        .find(|a| a.is_ipv4())
        .ok_or("No IPv4")?;
    let std::net::IpAddr::V4(ip) = ip.ip() else {
        return Err("No IPv4");
    };
    let addr = u32::from_ne_bytes(ip.octets());
    let mut samples = Vec::new();
    // SAFETY: IP Helper consumes the request synchronously. The reply area is
    // aligned and larger than ICMP_ECHO_REPLY plus the payload and error data.
    unsafe {
        let h = IcmpCreateFile();
        if h == INVALID_HANDLE_VALUE {
            return Err("ICMP unavailable");
        }
        for _ in 0..probes.clamp(5, 20) {
            let mut buf = [0u64; 64];
            let n = IcmpSendEcho(
                h,
                addr,
                b"DigiThrone".as_ptr().cast(),
                10,
                null(),
                buf.as_mut_ptr().cast(),
                512,
                u32::from(timeout_ms.clamp(200, 5000)),
            );
            let status = if n == 0 {
                GetLastError()
            } else {
                (buf[0] >> 32) as u32
            };
            match status {
                0 if n != 0 && buf[0] as u32 == addr => samples.push(Some(buf[1] as u32)),
                11010 => samples.push(None),
                _ => {
                    IcmpCloseHandle(h);
                    return Err("ICMP error");
                }
            }
            std::thread::sleep(Duration::from_millis(160));
        }
        IcmpCloseHandle(h);
    }
    Ok(crate::policy::quality(&samples))
}

pub fn router(s: &Snapshot) -> Result<crate::routing::Router> {
    let mut dir = std::env::current_exe()
        .map_err(|_| "Unknown install path")?
        .with_file_name("rule-sets");
    if !dir.is_dir() {
        dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("No LocalAppData")?)
            .join(r"Programs\DigiThrone-Pulse\Stable\engine\rule-sets")
    }
    let mut r = crate::routing::Router::from_snapshot(s, &dir)?;
    r.dns = crate::library::names::load()?;
    Ok(r)
}
// Only use the optional local endpoint when the pinned default gateway is present
// on exactly one adapter and its MAC matches. A reused IPv4 address is insufficient.
pub(crate) fn matches_gateway(
    ip: std::net::Ipv4Addr,
    expected: &str,
    selected: Option<u32>,
) -> bool {
    use sha2::{Digest, Sha256};
    if !ip.is_private() {
        return false;
    }
    let gateway = u32::from_ne_bytes(ip.octets());
    let mut routes = vec![0u32; 16384];
    let mut rlen = 65536;
    let mut addrs = vec![0u32; 16384];
    let mut alen = 65536;
    // Both IP Helper tables are DWORD-aligned with a leading DWORD count.
    unsafe {
        if GetIpForwardTable(routes.as_mut_ptr().cast(), &mut rlen, 0) != 0
            || GetIpAddrTable(addrs.as_mut_ptr().cast(), &mut alen, 0) != 0
        {
            return false;
        }
        let n = routes[0] as usize;
        let m = addrs[0] as usize;
        if n > (65536 - 4) / size_of::<MIB_IPFORWARDROW>()
            || m > (65536 - 4) / size_of::<MIB_IPADDRROW_XP>()
        {
            return false;
        }
        let rules =
            std::slice::from_raw_parts(routes.as_ptr().add(1).cast::<MIB_IPFORWARDROW>(), n);
        let ips = std::slice::from_raw_parts(addrs.as_ptr().add(1).cast::<MIB_IPADDRROW_XP>(), m);
        let mut hits = rules.iter().filter(|r| {
            r.dwForwardDest == 0
                && r.dwForwardMask == 0
                && r.dwForwardNextHop == gateway
                && selected.is_none_or(|id| r.dwForwardIfIndex == id)
        });
        let Some(rule) = hits.next() else {
            return false;
        };
        if hits.next().is_some() {
            return false;
        }
        let Some(src) = ips
            .iter()
            .find(|r| r.dwIndex == rule.dwForwardIfIndex && r.dwAddr != 0)
        else {
            return false;
        };
        let mut mac = [0u32; 2];
        let mut len = 8;
        if SendARP(gateway, src.dwAddr, mac.as_mut_ptr().cast(), &mut len) != 0 || len != 6 {
            return false;
        }
        let raw = std::slice::from_raw_parts(mac.as_ptr().cast::<u8>(), 6);
        raw[0] & 1 == 0
            && raw.iter().any(|b| *b != 0)
            && format!("{:x}", Sha256::digest(raw)) == expected
    }
}

// Identify the gateway of exactly the pinned LAN and verify that the private
// peer is on-link. The WireGuard handshake still authenticates the peer.
pub(crate) fn lan_key(index: u32, ip: std::net::Ipv4Addr) -> Option<String> {
    use sha2::{Digest, Sha256};
    if !ip.is_private() {
        return None;
    }
    let peer = u32::from_ne_bytes(ip.octets());
    let mut routes = vec![0u32; 16384];
    let mut addrs = vec![0u32; 16384];
    let (mut rlen, mut alen) = (65536, 65536);
    // IP Helper outputs DWORD-aligned count-prefixed tables. Both allocations
    // are live until all entries have been consumed.
    unsafe {
        if GetIpForwardTable(routes.as_mut_ptr().cast(), &mut rlen, 0) != 0
            || GetIpAddrTable(addrs.as_mut_ptr().cast(), &mut alen, 0) != 0
        {
            return None;
        }
        let (nr, na) = (routes[0] as usize, addrs[0] as usize);
        if nr > 65532 / size_of::<MIB_IPFORWARDROW>() || na > 65532 / size_of::<MIB_IPADDRROW_XP>()
        {
            return None;
        }
        let rules =
            std::slice::from_raw_parts(routes.as_ptr().add(1).cast::<MIB_IPFORWARDROW>(), nr);
        let ips = std::slice::from_raw_parts(addrs.as_ptr().add(1).cast::<MIB_IPADDRROW_XP>(), na);
        let mut defaults = rules.iter().filter(|r| {
            r.dwForwardIfIndex == index
                && r.dwForwardDest == 0
                && r.dwForwardMask == 0
                && r.dwForwardNextHop != 0
        });
        let gw = defaults.next()?.dwForwardNextHop;
        if defaults.next().is_some() {
            return None;
        }
        let src = ips.iter().find(|r| {
            let mask = r.dwMask;
            r.dwIndex == index
                && r.dwAddr != 0
                && r.dwAddr != peer
                && mask != 0
                && peer & mask == r.dwAddr & mask
                && gw & mask == peer & mask
                && peer & !mask != 0
                && peer | mask != u32::MAX
        })?;
        let mut mac = [0u32; 2];
        let mut len = 8;
        if SendARP(gw, src.dwAddr, mac.as_mut_ptr().cast(), &mut len) != 0 || len != 6 {
            return None;
        }
        let bytes = std::slice::from_raw_parts(mac.as_ptr().cast::<u8>(), 6);
        if bytes[0] & 1 != 0 || bytes.iter().all(|v| *v == 0) {
            return None;
        }
        Some(format!("{:x}", Sha256::digest(bytes)))
    }
}
