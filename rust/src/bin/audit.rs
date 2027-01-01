#[cfg(windows)]
fn run() -> digithrone::store::Result<()> {
    use digithrone::{policy, transport, windows::installed};
    let snap = installed()?;
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--local") => {
            let id = args
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or("Specify one profile id")?;
            let cfg = transport::config(snap.profiles.get(&id).ok_or("Profile missing")?)?;
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(|_| "Runtime failed")?;
            let session = rt
                .block_on(transport::Listener::bind(cfg))
                .map_err(|_| "Bind failed")?;
            println!("{}", session.address);
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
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
                    "id={} protocol={} endpoint={} local_AEAD={}",
                    p.id,
                    match p.protocol.as_str() {
                        "vmess" | "shadowsocks" | "wireguard" | "xrayvless" => &p.protocol,
                        _ => "other",
                    },
                    p.endpoint().is_ok(),
                    transport::config(p).is_ok()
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
