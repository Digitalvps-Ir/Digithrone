//! Explicit experimental IPv4 capture for the Windows preview. Resolve the
//! server before taking routes and pin all outer sockets to the physical NIC.
use crate::{
    device::Device,
    egress::Egress,
    library,
    proxy::Lease,
    store::{Result, Snapshot},
    transport::{self, Backend, Listener},
    tun::Ingress,
    uplink::WindowsUnderlay,
};
use std::sync::Arc;
use tokio::time::{Duration, timeout};
pub async fn start(db: &Snapshot, id: i64, pins: &library::Pins) -> Result<(Listener, Device)> {
    crate::routes::check_conflict().map_err(|_| "Conflicting IPv4 route or active VPN")?;
    if !Lease::status()? {
        return Err("Turn off the existing system proxy before using TUN");
    }
    let profile = db.profiles.get(&id).ok_or("Missing profile")?;
    let (driver, mut plan) = WindowsUnderlay::plan(db)?;
    let explicit = Egress::for_profile(profile, pins)?;
    let (mut link, _) = WindowsUnderlay::prepare(db, explicit)?;
    if link.name().is_none() {
        let names = crate::uplink::aliases()?;
        if names.len() != 1 {
            return Err("Select the VPN server interface with U before starting TUN");
        }
        link = Egress::select(&names[0])?;
    }
    if plan
        .vpn
        .as_deref()
        .is_some_and(|alias| Some(alias) != link.name())
    {
        return Err("VPN uplink changed");
    }
    plan.vpn = None;
    let router = crate::windows::router(db)?;
    if router.dns.fake_ip {
        crate::routes::check_virtual_range()
            .map_err(|_| "مسیر دیگری با محدودهٔ FakeIP تداخل دارد")?;
    }
    link.bootstrap_dns(router.dns.bootstrap.clone());
    let mut cfg = transport::for_snapshot(db, id)?;
    if !transport::local_peer(&mut cfg, profile, &link, None)? {
        let host = profile.endpoint()?;
        let ip = timeout(Duration::from_secs(5), link.resolve(&host, 0))
            .await
            .map_err(|_| "Server lookup timeout")?
            .map_err(|_| "Server lookup failed")?
            .into_iter()
            .find(|a| a.is_ipv4() && !a.ip().is_loopback() && !a.ip().is_unspecified())
            .ok_or("IPv4 server address required")?
            .ip();
        match &mut cfg {
            Backend::Shadowsocks(server) => {
                server.set_addr(std::net::SocketAddr::new(ip, server.addr().port()))
            }
            Backend::Gateway(g) => g.set_address(ip),
            Backend::Stream(s) => s.set_address(ip),
            Backend::Advanced(s) => *s = crate::advanced::Advanced::resolved(profile, ip)?,
            Backend::WireGuard(opts) => opts.set_address(ip),
            Backend::Running(_) => return Err("Unexpected WireGuard state"),
        }
    }
    let mtu = library::tuning::Tuning::load()?.mtu;
    // The local proxy for this adapter never makes an unbound direct dial.
    // The original process, not this listener, determines the Split decision.
    let listener = Listener::internal(cfg, link)
        .await
        .map_err(|_| "Unable to start TUN listener")?;
    let ingress = Ingress::connected(&listener, plan, Arc::new(driver), mtu, Some(router))
        .map_err(|_| "Cannot start IPv4 packet processing")?;
    match Device::capture(ingress) {
        Ok(device) => Ok((listener, device)),
        Err(_) => {
            listener.shutdown().await;
            Err("TUN unavailable. Check administrator rights, driver and existing VPN routes")
        }
    }
}
