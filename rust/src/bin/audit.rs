#[cfg(windows)]
#[path = "../udp_probe.rs"]
mod udp_probe;
#[cfg(windows)]
fn run() -> digithrone::store::Result<()> {
    use digithrone::{policy, transport, windows::installed};
    let mut snap = installed()?;
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--verify-feeds") => {
            println!("Sources {}", snap.feed_urls.len());
            for id in snap.feed_urls.keys() {
                let n = digithrone::library::feeds::verify(&snap, *id)?;
                println!("Validated {} profiles in memory", n);
            }
        }
        Some("--verify-migration") => {
            digithrone::library::verify_migration()?;
            println!("In-memory migration and invalid replacement check PASS");
        }
        Some(mode @ ("--local" | "--udp" | "--udp-session")) => {
            let id = args
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or("Specify one profile id")?;
            let mut cfg = transport::for_snapshot(&snap, id)?;
            let binding = args
                .next()
                .map(|n| digithrone::egress::Egress::select(&n))
                .transpose()?
                .unwrap_or_default();
            let mut trial = None;
            let mut remember = false;
            if let Some(exe) = args.next() {
                if exe == "--lan-test" || exe == "--lan-save" {
                    remember = exe == "--lan-save";
                    let addr = args
                        .next()
                        .ok_or("Expected private peer address")?
                        .parse()
                        .map_err(|_| "Invalid peer address")?;
                    trial = Some(digithrone::library::LocalPeer::candidate(
                        &snap.profiles[&id],
                        &binding,
                        addr,
                    )?);
                } else {
                    let name = args.next().ok_or("Expected application interface")?;
                    snap.workspace["paths"] =
                        serde_json::json!({"rules":[{"app":exe,"interface":name}]});
                }
            }
            let (binding, apps) = digithrone::uplink::WindowsUnderlay::prepare(&snap, binding)?;
            let lan =
                transport::local_peer(&mut cfg, &snap.profiles[&id], &binding, trial.as_ref())?;
            let router = digithrone::windows::router(&snap)?;
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(|_| "Runtime failed")?;
            let session = rt
                .block_on(transport::Listener::with_apps(
                    cfg,
                    Some(router),
                    0,
                    binding,
                    apps,
                ))
                .map_err(|_| "Bind failed")?;
            if mode == "--udp" || mode == "--udp-session" {
                let result = if mode == "--udp" {
                    Ok(rt.block_on(udp_probe::measure(&session, udp_probe::TARGET)))
                } else {
                    rt.block_on(association(&session))
                };
                if let Some(stats) = &session.wireguard {
                    println!("WG sent/received/inner/tcp {:?}", stats.read())
                }
                rt.block_on(session.shutdown());
                let samples = result.map_err(|_| "UDP association failed")?;
                println!("UDP samples {}/{}", samples.len(), udp_probe::COUNT);
                if samples.len() != udp_probe::COUNT {
                    return Err("Incomplete UDP responses");
                }
                println!("UDP query PASS");
                return Ok(());
            }
            println!("{}", session.address);
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
            if let Some(stats) = &session.wireguard {
                println!("LAN endpoint selected={lan}");
                if remember && let Some(candidate) = &trial {
                    candidate.remember(stats)?;
                    println!("Saved authenticated LAN peer in Rust library")
                }
                println!(
                    "WG sent/received/inner/tcp {:?} retries={} failure={:?}",
                    stats.read(),
                    stats.resets(),
                    stats.failure()
                )
            }
            rt.block_on(session.shutdown());
        }
        Some("--check") => {
            // Receive compatibility expectations on stdin, never emit profile data.
            let expected: serde_json::Value =
                serde_json::from_reader(std::io::stdin()).map_err(|_| "Invalid comparison")?;
            let rows = snap
                .profiles
                .iter()
                .map(|(i, p)| (i.to_string(), p.fingerprint()))
                .collect::<std::collections::BTreeMap<_, _>>();
            if expected["rows"] != serde_json::json!(rows) {
                return Err("Profile mismatch");
            }
            if expected["groups"] != serde_json::json!(snap.groups) {
                return Err("Group mismatch");
            }
            if expected["settings"] != serde_json::json!(snap.settings) {
                return Err("Settings mismatch");
            }
            if expected["workspace"] != snap.workspace
                || expected["preferences"] != snap.preferences
            {
                return Err("Workspace mismatch");
            }
            let routes = snap
                .routes
                .iter()
                .map(|(i, r)| (i.to_string(), (&r.name, &r.raw, r.rule_count)))
                .collect::<std::collections::BTreeMap<_, _>>();
            if expected["routes"] != serde_json::json!(routes) {
                return Err("Routing mismatch");
            }
            println!("v3 compatibility PASS");
        }
        None => {
            match digithrone::uplink::WindowsUnderlay::plan(&snap) {
                Ok((u, p)) => println!(
                    "IPv4 uplinks={} bindings={} fallback={}",
                    u.count(),
                    p.bindings.len(),
                    p.bindings.iter().filter(|v| v.fallback).count()
                ),
                Err(e) => println!("Interface plan: {e}"),
            }
            println!(
                "WinINet empty direct = {:?}",
                digithrone::proxy::Lease::status()
            );
            let router = digithrone::windows::router(&snap)?;
            for target in [
                "192.168.70.1:80",
                "example.ir:443",
                "example.org:443",
                "aparat.com:443",
                "2.57.3.1:443",
                "8.8.8.8:443",
            ] {
                println!(
                    "{target} {:?}",
                    router.decide(&target.parse().map_err(|_| "Target")?)
                )
            }
            println!(
                "profiles={} groups={} settings={} routes={} uplinks={}",
                snap.profiles.len(),
                snap.groups.len(),
                snap.settings.len(),
                snap.routes.len(),
                policy::paths(&snap)?["rules"]
                    .as_array()
                    .ok_or("Invalid rules")?
                    .len()
            );
            for p in snap.profiles.values() {
                if p.protocol == "wireguard" {
                    digithrone::wireguard::Peer::from_profile(p)?;
                    println!("WireGuard parser PASS");
                }
                println!(
                    "id={} protocol={} endpoint={} local_tcp={}",
                    p.id,
                    match p.protocol.as_str() {
                        "socks" | "http" | "https" | "trojan" | "vmess" | "shadowsocks"
                        | "wireguard" | "xrayvless" => &p.protocol,
                        _ => "other",
                    },
                    p.endpoint().is_ok(),
                    transport::for_snapshot(&snap, p.id).is_ok()
                );
            }
        }
        _ => return Err("Invalid argument"),
    }
    Ok(())
}
#[cfg(windows)]
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("This utility requires Windows");
    std::process::exit(1)
}
// An explicit end-to-end SOCKS5 check. Keep one control connection open for
// all samples. Late replies cannot be mistaken for the next DNS transaction.
#[cfg(windows)]
async fn association(listener: &digithrone::transport::Listener) -> std::io::Result<Vec<u128>> {
    use std::{
        io,
        net::Ipv4Addr,
        time::{Duration, Instant},
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpStream, UdpSocket},
        time::timeout,
    };
    let mut ctl = TcpStream::connect(listener.address).await?;
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let [hi, lo] = socket.local_addr()?.port().to_be_bytes();
    ctl.write_all(&[5, 1, 0, 5, 3, 0, 1, 127, 0, 0, 1, hi, lo])
        .await?;
    let mut response = [0; 12];
    timeout(Duration::from_secs(5), ctl.read_exact(&mut response)).await??;
    if response[..10] != [5, 0, 5, 0, 0, 1, 127, 0, 0, 1] {
        return Err(io::ErrorKind::InvalidData.into());
    }
    socket
        .connect((
            Ipv4Addr::LOCALHOST,
            u16::from_be_bytes([response[10], response[11]]),
        ))
        .await?;
    let mut samples = Vec::new();
    let std::net::SocketAddr::V4(target) = udp_probe::TARGET else {
        return Err(io::ErrorKind::Unsupported.into());
    };
    let mut header = vec![0, 0, 0, 1];
    header.extend_from_slice(&target.ip().octets());
    header.extend_from_slice(&target.port().to_be_bytes());
    let mut buffer = [0; 2048];
    let id = getrandom::u32().map_err(|_| io::ErrorKind::Other)? as u16;
    for i in 0..udp_probe::COUNT {
        let mut query = udp_probe::query();
        query[..2].copy_from_slice(&id.wrapping_add(i as u16).to_be_bytes());
        let start = Instant::now();
        socket
            .send(&[header.as_slice(), query.as_slice()].concat())
            .await?;
        let read = async {
            loop {
                let n = socket.recv(&mut buffer).await?;
                if buffer[..n].starts_with(&header)
                    && udp_probe::valid(&buffer[header.len()..n], &query)
                {
                    return Ok::<_, io::Error>(());
                }
            }
        };
        if let Ok(result) = timeout(Duration::from_secs(4), read).await {
            result?;
            samples.push(start.elapsed().as_millis());
        }
    }
    drop(ctl);
    Ok(samples)
}
