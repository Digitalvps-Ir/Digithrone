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

pub fn installed() -> Result<Snapshot> {
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?)
        .join("DigiThronePulseDesktop")
        .join("digithrone-v3.dpapi");
    let mut input = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| "No DigiThrone v3 store for this user")?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut input)
        .map_err(|_| "Unable to read v3 store")?;
    if input.is_empty() || input.len() > MAX_BYTES {
        return Err("Invalid v3 size");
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
    decode(bytes)
}

pub fn measure(host: &str) -> Result<crate::policy::Quality> {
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
        for _ in 0..10 {
            let mut buf = [0u64; 64];
            let n = IcmpSendEcho(
                h,
                addr,
                b"DigiThrone".as_ptr().cast(),
                10,
                null(),
                buf.as_mut_ptr().cast(),
                512,
                1100,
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
