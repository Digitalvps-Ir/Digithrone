use crate::store::{Result, Snapshot};
use ipnet::IpNet;
use serde_json::{Value as V, json};
use std::net::{IpAddr, SocketAddr};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    pub ping: Option<f64>,
    pub jitter: Option<f64>,
    pub loss: Option<f64>,
}
pub fn quality(samples: &[Option<u32>]) -> Quality {
    fn mean(xs: impl Iterator<Item = u32>) -> Option<f64> {
        let (n, sum) = xs.fold((0u64, 0u64), |(n, s), x| (n + 1, s + x as u64));
        if n == 0 {
            None
        } else {
            Some(sum as f64 / n as f64)
        }
    }
    Quality {
        ping: mean(samples.iter().flatten().copied()),
        jitter: mean(
            samples
                .windows(2)
                .filter_map(|p| Some(p[0]?.abs_diff(p[1]?))),
        ),
        loss: (!samples.is_empty()).then(|| {
            100. * samples.iter().filter(|v| v.is_none()).count() as f64 / samples.len() as f64
        }),
    }
}

fn app(s: &str) -> Result<String> {
    let name = s.trim().replace('/', "\\").to_lowercase();
    let parts: Vec<_> = name.split('\\').collect();
    if name.len() > 1024
        || !name.ends_with(".exe")
        || parts.last() == Some(&".exe")
        || name
            .chars()
            .any(|c| c.is_control() || "*?\"<>|".contains(c))
        || parts.iter().any(|s| matches!(*s, "" | "." | ".."))
        || ((parts.len() > 1 || name.contains(':'))
            && !(name.as_bytes()[0].is_ascii_alphabetic()
                && name[1..].starts_with(":\\")
                && !name[2..].contains(':')))
    {
        return Err("Invalid Windows executable");
    }
    Ok(name)
}
fn overlaps(a: &str, b: &str) -> bool {
    a == b
        || ((!a.contains('\\') || !b.contains('\\'))
            && a.rsplit('\\').next() == b.rsplit('\\').next())
}
pub struct Adapter<'a> {
    pub id: &'a str,
    pub name: &'a str,
}
pub struct Binding {
    pub executable: String,
    pub interface: String,
    pub fallback: bool,
}
pub struct Plan {
    pub vpn: Option<String>,
    pub bindings: Vec<Binding>,
    pub selected: Vec<String>,
    pub mode: String,
}
fn lookup(rule: &V, key: &str, nics: &[Adapter]) -> Option<String> {
    let id = rule[format!("{key}Id")].as_str().unwrap_or_default();
    let name = rule[key].as_str().unwrap_or_default();
    if name.is_empty() {
        return None;
    }
    let mut found = nics.iter().filter(|n| {
        if id.is_empty() {
            n.name == name
        } else {
            n.id.eq_ignore_ascii_case(id)
        }
    });
    let item = found.next()?;
    found.next().is_none().then(|| item.name.to_string())
}
pub fn paths(s: &Snapshot) -> Result<V> {
    if let Some(p) = s.workspace.get("paths") {
        return Ok(p.clone());
    }
    let raw = s
        .settings
        .get("app_uplink_rules")
        .map(String::as_str)
        .unwrap_or("[]");
    let rules: Vec<String> = serde_json::from_str(raw).map_err(|_| "Invalid uplinks")?;
    let rules: Vec<V> = rules
        .iter()
        .map(|v| serde_json::from_str(v))
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| "Invalid uplink")?;
    Ok(json!({"vpn":s.settings.get("vpn_uplink_interface"),"rules":rules}))
}
pub fn compile(s: &Snapshot, nics: &[Adapter]) -> Result<Plan> {
    let paths = paths(s)?;
    let mode = s
        .settings
        .get("split_tunnel_mode")
        .cloned()
        .unwrap_or("off".into());
    let mut selected = vec![];
    match mode.as_str() {
        "include" | "exclude" => {
            let list: Vec<String> = serde_json::from_str(
                s.settings
                    .get("split_tunnel_apps")
                    .ok_or("Missing Split list")?,
            )
            .map_err(|_| "Invalid Split list")?;
            for path in list {
                if !path.trim().is_empty() {
                    selected.push(app(&path)?)
                }
            }
            if selected.is_empty() {
                return Err("Empty Split list");
            }
        }
        "off" | "" => (),
        _ => return Err("Unknown Split mode"),
    }
    let vpn = if paths["vpn"].as_str().unwrap_or("").is_empty() {
        None
    } else {
        Some(lookup(&paths, "vpn", nics).ok_or("VPN uplink unavailable")?)
    };
    let mut bindings: Vec<Binding> = vec![];
    for rule in paths["rules"].as_array().ok_or("Invalid app paths")? {
        if rule.get("enabled").is_some_and(|v| v == false) {
            continue;
        }
        let executable = app(rule["app"].as_str().ok_or("Invalid app")?)?;
        if selected.iter().any(|p| overlaps(p, &executable))
            || bindings
                .iter()
                .any(|b| overlaps(&b.executable, &executable))
        {
            return Err("Split and interface rules overlap");
        }
        let primary = lookup(rule, "interface", nics);
        let fallback = primary.is_none();
        let interface = primary
            .or_else(|| lookup(rule, "backup", nics))
            .ok_or("App uplink unavailable")?;
        bindings.push(Binding {
            executable,
            interface,
            fallback,
        })
    }
    Ok(Plan {
        vpn,
        bindings,
        selected,
        mode,
    })
}

pub fn wg_targets(doc: &V) -> Result<Vec<SocketAddr>> {
    let mut prefixes = vec![];
    let peers = doc["peers"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or("Missing peers")?;
    for p in peers {
        for net in p["allowed_ips"]
            .as_array()
            .filter(|v| !v.is_empty())
            .ok_or("Missing AllowedIPs")?
        {
            let n: IpNet = net
                .as_str()
                .ok_or("Invalid prefix")?
                .parse()
                .map_err(|_| "Invalid prefix")?;
            if n.addr() != n.network() {
                return Err("Host bits set");
            }
            prefixes.push(n);
        }
    }
    let locals: Vec<IpNet> = doc["address"]
        .as_array()
        .ok_or("Missing address")?
        .iter()
        .map(|a| {
            a.as_str()
                .ok_or("Invalid address")?
                .parse()
                .map_err(|_| "Invalid address")
        })
        .collect::<Result<_>>()?;
    let supported = |ip: IpAddr| locals.iter().any(|a| a.addr().is_ipv4() == ip.is_ipv4());
    if let Some(v) = doc.get("digithrone_probe") {
        let a: SocketAddr = v
            .as_str()
            .ok_or("Invalid probe")?
            .parse()
            .map_err(|_| "Invalid probe")?;
        let ip = a.ip();
        let link = match ip {
            IpAddr::V4(i) => i.is_link_local() || i.is_broadcast(),
            IpAddr::V6(i) => i.is_unicast_link_local() || i.to_ipv4_mapped().is_some(),
        };
        if !supported(ip)
            || link
            || a.port() == 0
            || ip.is_loopback()
            || ip.is_multicast()
            || ip.is_unspecified()
            || !prefixes.iter().any(|n| n.contains(&ip))
        {
            return Err("Unsafe or uncovered probe");
        }
        return Ok(vec![a]);
    }
    for v4 in [true, false] {
        if prefixes
            .iter()
            .any(|n| n.prefix_len() == 0 && n.addr().is_ipv4() == v4 && supported(n.addr()))
        {
            let list = if v4 {
                ["1.1.1.1:443", "9.9.9.9:443"]
            } else {
                ["[2606:4700:4700::1111]:443", "[2620:fe::fe]:443"]
            };
            return Ok(list.map(|s| s.parse().unwrap()).to_vec());
        }
    }
    Ok(vec![])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppDecision {
    Block,
    Routed,
    Direct(Option<String>),
}
impl Plan {
    pub fn decision(&self, executable: Option<&str>) -> AppDecision {
        use AppDecision::*;
        if self.bindings.is_empty() && matches!(self.mode.as_str(), "off" | "") {
            return Routed;
        }
        let Some(exe) = executable.and_then(|v| app(v).ok()) else {
            return Block;
        };
        let mut matching = self
            .bindings
            .iter()
            .filter(|r| overlaps(&exe, &r.executable));
        let selected = self.selected.iter().any(|e| overlaps(e, &exe));
        if let Some(hit) = matching.next() {
            if matching.next().is_some() || selected || hit.interface.is_empty() {
                return Block;
            }
            return Direct(Some(hit.interface.clone()));
        }
        match (self.mode.as_str(), selected) {
            ("include", false) | ("exclude", true) => Direct(None),
            ("include", true) | ("exclude", false) | ("off" | "", _) => Routed,
            _ => Block,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uncertain_owner_does_not_leak() {
        let mut p = Plan {
            vpn: None,
            bindings: vec![Binding {
                executable: "game.exe".into(),
                interface: "LAN".into(),
                fallback: false,
            }],
            selected: vec!["chat.exe".into()],
            mode: "include".into(),
        };
        assert_eq!(p.decision(None), AppDecision::Block);
        assert_eq!(
            p.decision(Some("C:/Work/GAME.exe")),
            AppDecision::Direct(Some("LAN".into()))
        );
        assert_eq!(p.decision(Some("chat.exe")), AppDecision::Routed);
        assert_eq!(p.decision(Some("other.exe")), AppDecision::Direct(None));
        p.mode = "exclude".into();
        assert_eq!(p.decision(Some("chat.exe")), AppDecision::Direct(None));
        p.selected.push("game.exe".into());
        assert_eq!(p.decision(Some("game.exe")), AppDecision::Block);
    }
}
