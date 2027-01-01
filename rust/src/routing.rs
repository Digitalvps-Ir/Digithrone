//! Ordered routing for explicit proxy requests. Domain matching never calls the OS resolver.
use crate::store::{Result, Snapshot};
use flate2::read::ZlibDecoder;
use serde_json::Value;
use shadowsocks::relay::socks5::Address;
use std::{
    collections::HashMap,
    io::Read,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    path::Path,
};
const BAD: &str = "Unsupported or malformed rule set";
const LIMIT: usize = 16 * 1024 * 1024;
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n).ok_or(BAD)?;
        self.0 = b;
        Ok(a)
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.bytes(1)?[0])
    }
    fn word(&mut self) -> Result<u64> {
        Ok(u64::from_be_bytes(
            self.bytes(8)?.try_into().map_err(|_| BAD)?,
        ))
    }
    fn count(&mut self) -> Result<usize> {
        let mut n = 0;
        for i in 0..4 {
            let b = self.byte()?;
            n |= ((b & 127) as usize) << (7 * i);
            if b < 128 {
                return (n <= LIMIT).then_some(n).ok_or(BAD);
            }
        }
        Err(BAD)
    }
    fn bitmap(&mut self) -> Result<Vec<u64>> {
        let n = self.count()?;
        if n > self.0.len() / 8 {
            return Err(BAD);
        }
        (0..n).map(|_| self.word()).collect()
    }
    fn ip(&mut self) -> Result<IpAddr> {
        match self.byte()? {
            4 => Ok(IpAddr::V4(Ipv4Addr::from(
                <[u8; 4]>::try_from(self.bytes(4)?).map_err(|_| BAD)?,
            ))),
            16 => Ok(IpAddr::V6(Ipv6Addr::from(
                <[u8; 16]>::try_from(self.bytes(16)?).map_err(|_| BAD)?,
            ))),
            _ => Err(BAD),
        }
    }
}
fn bit(words: &[u64], n: usize) -> bool {
    words
        .get(n / 64)
        .is_some_and(|v| v & (1u64 << (n % 64)) != 0)
}
enum Set {
    Domains {
        end: Vec<u32>,
        leaves: Vec<u64>,
        labels: Vec<u8>,
    },
    Ranges(Vec<(IpAddr, IpAddr)>),
}
impl Set {
    fn read(file: &[u8]) -> Result<Self> {
        if !file.starts_with(b"SRS\x01") || file.len() > LIMIT {
            return Err(BAD);
        }
        let mut bytes = Vec::new();
        ZlibDecoder::new(&file[4..])
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| BAD)?;
        if bytes.len() > LIMIT {
            return Err(BAD);
        }
        let mut r = Reader(&bytes);
        if r.count()? != 1 || r.byte()? != 0 {
            return Err(BAD);
        }
        let set = match (r.byte()?, r.byte()?) {
            (2, 1) => {
                let leaves = r.bitmap()?;
                let boundaries = r.bitmap()?;
                let n = r.count()?;
                if n > 2_000_000 || leaves.len() * 64 < n + 1 || boundaries.len() * 64 < 2 * n + 1 {
                    return Err(BAD);
                }
                let labels = r.bytes(n)?.to_vec();
                // The compact trie groups each parent's children in breadth-first order.
                let mut end = Vec::with_capacity(n + 2);
                end.push(0);
                let mut edges = 0;
                for k in 0..=2 * n {
                    if bit(&boundaries, k) {
                        if end.len() > edges + 1 || edges > n {
                            return Err(BAD);
                        }
                        end.push(edges as u32);
                    } else {
                        edges += 1
                    }
                }
                if edges != n || end.len() != n + 2 || end.last() != Some(&(n as u32)) {
                    return Err(BAD);
                }
                Set::Domains {
                    end,
                    labels,
                    leaves,
                }
            }
            (6, 1) => {
                let n = r.word()?;
                if n > 500_000 {
                    return Err(BAD);
                }
                let mut ranges = Vec::new();
                for _ in 0..n {
                    let (a, b) = (r.ip()?, r.ip()?);
                    if a > b || a.is_ipv4() != b.is_ipv4() {
                        return Err(BAD);
                    }
                    ranges.push((a, b))
                }
                ranges.sort_unstable();
                if ranges.windows(2).any(|p| p[0].1 >= p[1].0) {
                    return Err(BAD);
                }
                Set::Ranges(ranges)
            }
            _ => return Err(BAD),
        };
        if r.0 != [255, 0] {
            return Err(BAD);
        }
        Ok(set)
    }
    fn matches(&self, host: &str, ip: Option<IpAddr>) -> bool {
        match self {
            Set::Ranges(list) => ip.is_some_and(|ip| {
                let i = list.partition_point(|(start, _)| *start <= ip);
                i > 0 && ip <= list[i - 1].1
            }),
            Set::Domains {
                end,
                labels,
                leaves,
            } => {
                if ip.is_some() || host.is_empty() {
                    return false;
                }
                let mut node = 0;
                for c in host.bytes().rev().map(Some).chain([None]) {
                    if c.is_none() && bit(leaves, node) {
                        return true;
                    }
                    let mut next = None;
                    for i in end[node]..end[node + 1] {
                        let ch = labels[i as usize];
                        if ch == 13 || ch == 10 && matches!(c, None | Some(b'.')) {
                            return true;
                        }
                        if Some(ch) == c {
                            next = Some(i as usize + 1)
                        }
                    }
                    let Some(idx) = next else { return false };
                    node = idx;
                }
                false
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathChoice {
    Proxy,
    Direct,
    Block,
}
use PathChoice::*;
fn choice(v: &Value) -> Result<PathChoice> {
    match v.as_i64() {
        Some(-1) => Ok(Proxy),
        Some(-2) => Ok(Direct),
        _ => Err("Unknown outbound"),
    }
}
enum Condition {
    Private,
    Names(Vec<String>, bool),
    Sets(Vec<String>),
    Nets(Vec<ipnet::IpNet>),
}
pub struct Router {
    rules: Vec<(Condition, PathChoice)>,
    sets: HashMap<String, Set>,
    fallback: PathChoice,
}
fn strings(v: &Value) -> Result<Vec<String>> {
    v.as_array()
        .filter(|x| !x.is_empty())
        .ok_or(BAD)?
        .iter()
        .map(|x| {
            x.as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or(BAD)
        })
        .collect()
}
fn private(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(),
        IpAddr::V6(v) => v.is_unique_local() || v.is_loopback() || v.is_unicast_link_local(),
    }
}
impl Router {
    pub fn from_snapshot(s: &Snapshot, dir: &Path) -> Result<Self> {
        let id = s
            .settings
            .get("current_route_id")
            .and_then(|v| v.parse().ok())
            .ok_or("Missing route id")?;
        let route = s.routes.get(&id).ok_or("Missing route")?;
        Self::load(
            route.raw.as_ref().ok_or("Structured routing unavailable")?,
            dir,
        )
    }
    pub fn load(doc: &Value, dir: &Path) -> Result<Self> {
        let mut sets = HashMap::new();
        if let Some(items) = doc.get("rule_set") {
            for item in items.as_array().ok_or(BAD)? {
                if item["type"] != "local" || item["format"] != "binary" {
                    return Err(BAD);
                }
                let file = item["path"]
                    .as_str()
                    .ok_or(BAD)?
                    .rsplit(['\\', '/'])
                    .next()
                    .ok_or(BAD)?;
                if !file.ends_with(".srs")
                    || !file
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                {
                    return Err(BAD);
                }
                let tag = item["tag"].as_str().ok_or(BAD)?;
                let mut bytes = vec![];
                std::fs::File::open(dir.join(file))
                    .map_err(|_| "Local rule set missing")?
                    .take((LIMIT + 1) as u64)
                    .read_to_end(&mut bytes)
                    .map_err(|_| BAD)?;
                if sets.insert(tag.to_string(), Set::read(&bytes)?).is_some() {
                    return Err(BAD);
                }
            }
        }
        let mut rules = vec![];
        for v in doc["rules"].as_array().ok_or(BAD)? {
            if v["action"] == "sniff" && v.as_object().is_some_and(|m| m.len() == 1) {
                continue;
            }
            let path = match v["action"].as_str() {
                Some("route") => choice(&v["outbound"])?,
                Some("reject") if v.get("outbound").is_none() => Block,
                _ => return Err(BAD),
            };
            let mut keys = v
                .as_object()
                .ok_or(BAD)?
                .keys()
                .filter(|k| k.as_str() != "action" && k.as_str() != "outbound");
            let key = keys.next().ok_or(BAD)?;
            if keys.next().is_some() {
                return Err(BAD);
            }
            let condition = match key.as_str() {
                "ip_is_private" if v[key] == true => Condition::Private,
                "domain" | "domain_suffix" => Condition::Names(
                    strings(&v[key])?
                        .iter()
                        .map(|x| x.to_ascii_lowercase())
                        .collect(),
                    key == "domain_suffix",
                ),
                "ip_cidr" => Condition::Nets(
                    strings(&v[key])?
                        .into_iter()
                        .map(|s| s.parse().map_err(|_| BAD))
                        .collect::<Result<_>>()?,
                ),
                "rule_set" => {
                    let tags = strings(&v[key])?;
                    if tags.iter().any(|k| !sets.contains_key(k)) {
                        return Err(BAD);
                    }
                    Condition::Sets(tags)
                }
                _ => return Err(BAD),
            };
            rules.push((condition, path));
        }
        Ok(Self {
            rules,
            sets,
            fallback: choice(&doc["final"])?,
        })
    }
    pub fn decide(&self, addr: &Address) -> PathChoice {
        let (host, ip) = match addr {
            Address::SocketAddress(a) => (String::new(), Some(a.ip().to_canonical())),
            Address::DomainNameAddress(name, _) => {
                let s = name.trim_end_matches('.').to_ascii_lowercase();
                let ip = s.parse::<IpAddr>().ok().map(|a| a.to_canonical());
                (s, ip)
            }
        };
        for (condition, path) in &self.rules {
            let hit = match condition {
                Condition::Private => ip.is_some_and(private),
                Condition::Names(names, suffix) => {
                    ip.is_none()
                        && names.iter().any(|v| {
                            host == *v
                                || *suffix
                                    && host.strip_suffix(v).is_some_and(|left| {
                                        v.starts_with('.') || left.ends_with('.')
                                    })
                        })
                }
                Condition::Sets(tags) => tags.iter().any(|k| self.sets[k].matches(&host, ip)),
                Condition::Nets(nets) => ip.is_some_and(|ip| nets.iter().any(|n| n.contains(&ip))),
            };
            if hit {
                return *path;
            }
        }
        self.fallback
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn ordered_boundary_and_ipv4() {
        let doc = json!({"final":-1,"rules":[{"action":"reject","domain":["x.ir"]},{"action":"route","ip_is_private":true,"outbound":-2},{"action":"route","domain_suffix":["ir"],"outbound":-2}]});
        let r = Router::load(&doc, Path::new(".")).unwrap();
        for (host, want) in [
            ("x.ir", Block),
            ("A.iR.", Direct),
            ("air", Proxy),
            ("x.ir.net", Proxy),
            ("192.168.70.1", Direct),
            ("8.8.8.8", Proxy),
        ] {
            assert_eq!(r.decide(&Address::from((host.to_owned(), 443))), want)
        }
    }
    #[test]
    fn malformed_rules_fail_closed() {
        for rule in [
            json!({"action":"route","domain":["a"],"outbound":12}),
            json!({"action":"route","outbound":-2,"rule_set":["missing"]}),
            json!({"action":"route","ip_is_private":true,"outbound":-2,"process_name":["x"]}),
        ] {
            assert!(Router::load(&json!({"final":-1,"rules":[rule]}), Path::new(".")).is_err());
        }
        for n in 0..128 {
            assert!(Set::read(&vec![0; n]).is_err());
        }
    }
}
