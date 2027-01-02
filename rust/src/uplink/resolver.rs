//! Windows interface-scoped IPv4 lookups. No fallback to a different NIC.
//! https://learn.microsoft.com/windows/win32/api/windns/ns-windns-dns_query_request
use std::{
    io,
    net::{Ipv4Addr, SocketAddr},
    time::Duration,
};
use tokio::{sync::Semaphore, time::timeout};
use windows_sys::Win32::NetworkManagement::Dns::*;

static JOBS: Semaphore = Semaphore::const_new(16);
fn request(name: &[u16], index: u32) -> io::Result<DNS_QUERY_REQUEST> {
    if index == 0
        || name.len() < 2
        || name.last() != Some(&0)
        || name[..name.len() - 1].contains(&0)
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(DNS_QUERY_REQUEST {
        Version: DNS_QUERY_REQUEST_VERSION1,
        QueryName: name.as_ptr(),
        QueryType: DNS_TYPE_A,
        QueryOptions: (DNS_QUERY_WIRE_ONLY
            | DNS_QUERY_TREAT_AS_FQDN
            | DNS_QUERY_NO_MULTICAST
            | DNS_QUERY_NO_NETBT
            | DNS_QUERY_NO_HOSTS_FILE
            | DNS_QUERY_NO_LOCAL_NAME)
            .into(),
        InterfaceIndex: index,
        ..Default::default()
    })
}
struct List(*mut DNS_RECORDA);
impl Drop for List {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: this is the original list returned by a synchronous query.
            unsafe {
                DnsFree(self.0.cast(), DnsFreeRecordList);
            }
        }
    }
}
fn query(host: &str, port: u16, index: u32) -> io::Result<Vec<SocketAddr>> {
    let name: Vec<_> = host.encode_utf16().chain([0]).collect();
    let req = request(&name, index)?;
    let mut res = DNS_QUERY_RESULT {
        Version: DNS_QUERY_RESULTS_VERSION1,
        ..Default::default()
    };
    // SAFETY: no completion callback means synchronous completion. The request,
    // host buffer and result all stay live through DnsQueryEx.
    let rc = unsafe { DnsQueryEx(&req, &mut res, std::ptr::null_mut()) };
    let records = List(res.pQueryRecords);
    if rc != 0 || res.QueryStatus != 0 {
        return Err(io::Error::from_raw_os_error(if rc != 0 {
            rc
        } else {
            res.QueryStatus
        }));
    }
    let mut cursor = records.0;
    let mut addresses = Vec::new();
    // SAFETY: only follow records belonging to the live WinDNS result. A and
    // Flags.DW have no character-set dependent fields. Ignore additional glue.
    unsafe {
        while let Some(record) = cursor.as_ref() {
            if record.wType == DNS_TYPE_A
                && record.wDataLength as usize >= size_of::<DNS_A_DATA>()
                && record.Flags.DW & 3 == DnsSectionAnswer as u32
            {
                let ip = Ipv4Addr::from(record.Data.A.IpAddress.to_ne_bytes());
                let addr = SocketAddr::from((ip, port));
                if !addresses.contains(&addr) {
                    addresses.push(addr);
                }
                if addresses.len() == 32 {
                    break;
                }
            }
            cursor = record.pNext;
        }
    }
    if addresses.is_empty() {
        Err(io::ErrorKind::AddrNotAvailable.into())
    } else {
        Ok(addresses)
    }
}
pub(super) async fn lookup(host: &str, port: u16, index: u32) -> io::Result<Vec<SocketAddr>> {
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return Ok(vec![(ip, port).into()]);
    }
    let host = crate::profile_edit::valid_host(host.trim_end_matches('.'))
        .map_err(|_| io::ErrorKind::InvalidInput)?;
    if host.contains(':') || host == "localhost" || host.ends_with(".localhost") {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // A caller timeout does not cancel a running blocking Windows call. Hold
    // its permit in the worker until Windows returns, even if the flow is gone.
    let permit = JOBS.try_acquire().map_err(|_| io::ErrorKind::WouldBlock)?;
    timeout(
        Duration::from_secs(5),
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            query(&host, port, index)
        }),
    )
    .await
    .map_err(|_| io::ErrorKind::TimedOut)?
    .map_err(io::Error::other)?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pins_interface_and_disallows_windows_fallback() {
        let name: Vec<_> = "example.invalid".encode_utf16().chain([0]).collect();
        assert!(request(&name, 0).is_err());
        assert!(request(&[65, 0, 66, 0], 7).is_err());
        let r = request(&name, 7).unwrap();
        assert_eq!(r.InterfaceIndex, 7);
        assert!(r.pQueryCompletionCallback.is_none());
        assert_eq!(r.QueryType, DNS_TYPE_A);
        for flag in [
            DNS_QUERY_WIRE_ONLY,
            DNS_QUERY_NO_MULTICAST,
            DNS_QUERY_NO_NETBT,
            DNS_QUERY_TREAT_AS_FQDN,
        ] {
            assert_ne!(r.QueryOptions & u64::from(flag), 0);
        }
    }
}
