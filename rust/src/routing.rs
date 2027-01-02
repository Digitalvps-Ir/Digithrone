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
    Keyword(Vec<String>),
    Sets(Vec<String>),
    Nets(Vec<ipnet::IpNet>),
}
#[derive(Default)]
struct MatchRule {
    destination: Vec<Condition>,
    ports: Vec<std::ops::RangeInclusive<u16>>,
    network: u8,
    version: Option<u64>,
    invert: bool,
}
fn list(v: &Value) -> Result<&[Value]> {
    match v {
        Value::Array(a) if !a.is_empty() => Ok(a),
        Value::Number(_) | Value::String(_) => Ok(std::slice::from_ref(v)),
        _ => Err(BAD),
    }
}
fn number(s: &str) -> Result<u16> {
    if !s.bytes().all(|c| c.is_ascii_digit()) {
        return Err(BAD);
    }
    s.parse().ok().filter(|n| *n > 0).ok_or(BAD)
}
impl MatchRule {
    fn parse(v: &Value, sets: &HashMap<String, Set>) -> Result<Self> {
        let mut rule = Self::default();
        for (key, value) in v.as_object().ok_or(BAD)? {
            match key.as_str() {
                "outbound" | "action" => (),
                "invert" => rule.invert = value.as_bool().ok_or(BAD)?,
                "ip_version" => {
                    rule.version = Some(value.as_u64().filter(|n| matches!(n, 4 | 6)).ok_or(BAD)?)
                }
                "network" => {
                    for item in strings(value)? {
                        rule.network |= match item.as_str() {
                            "tcp" => 1,
                            "udp" => 2,
                            _ => return Err(BAD),
                        };
                    }
                }
                "port" => {
                    for p in list(value)? {
                        let n = if let Some(s) = p.as_str() {
                            number(s)?
                        } else {
                            p.as_u64()
                                .and_then(|i| u16::try_from(i).ok())
                                .filter(|n| *n > 0)
                                .ok_or(BAD)?
                        };
                        rule.ports.push(n..=n)
                    }
                }
                "port_range" => {
                    for p in strings(value)? {
                        let (lo, hi) = p.split_once(':').ok_or(BAD)?;
                        if lo.is_empty() && hi.is_empty() {
                            return Err(BAD);
                        }
                        let a = if lo.is_empty() { 1 } else { number(lo)? };
                        let b = if hi.is_empty() { 65535 } else { number(hi)? };
                        if b < a {
                            return Err(BAD);
                        }
                        rule.ports.push(a..=b)
                    }
                }
                "ip_is_private" if value == true => rule.destination.push(Condition::Private),
                "domain" | "domain_suffix" | "domain_keyword" => {
                    let names = strings(value)?
                        .into_iter()
                        .map(|name| {
                            if name.trim() != name || name.contains(char::is_whitespace) {
                                return Err(BAD);
                            }
                            let n = if key == "domain_keyword" {
                                name.as_str()
                            } else {
                                name.trim_end_matches('.')
                            };
                            if n.is_empty() {
                                return Err(BAD);
                            }
                            Ok(n.to_ascii_lowercase())
                        })
                        .collect::<Result<Vec<_>>>()?;
                    rule.destination.push(if key == "domain_keyword" {
                        Condition::Keyword(names)
                    } else {
                        Condition::Names(names, key == "domain_suffix")
                    });
                }
                "ip_cidr" => rule.destination.push(Condition::Nets(
                    strings(value)?
                        .into_iter()
                        .map(|s| {
                            s.parse()
                                .or_else(|_| s.parse::<IpAddr>().map(ipnet::IpNet::from))
                                .map_err(|_| BAD)
                        })
                        .collect::<Result<_>>()?,
                )),
                "rule_set" => {
                    let tags = strings(value)?;
                    if tags.iter().any(|k| !sets.contains_key(k)) {
                        return Err(BAD);
                    }
                    rule.destination.push(Condition::Sets(tags))
                }
                _ => return Err(BAD),
            }
        }
        if rule.destination.is_empty()
            && rule.ports.is_empty()
            && rule.network == 0
            && rule.version.is_none()
        {
            return Err(BAD);
        }
        // A binary rule set can carry additional semantics. Never merge its scope with a literal filter.
        if rule.destination.len() > 1
            && rule
                .destination
                .iter()
                .any(|c| matches!(c, Condition::Sets(_)))
        {
            return Err(BAD);
        }
        Ok(rule)
    }
}
pub struct Router {
    pub dns: crate::dns::Settings,
    direct_cache: crate::dns::Cache,
    pub(crate) names: crate::dns::names::Names,
    rules: Vec<(MatchRule, PathChoice)>,
    sets: HashMap<String, Set>,
    fallback: PathChoice,
}
fn strings(v: &Value) -> Result<Vec<String>> {
    list(v)?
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
            route
                .raw
                .as_ref()
                .or(route.structured.as_ref())
                .ok_or("Unsupported structured routing policy")?,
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
            rules.push((MatchRule::parse(v, &sets)?, path));
        }
        Ok(Self {
            rules,
            sets,
            fallback: choice(&doc["final"])?,
            dns: Default::default(),
            direct_cache: Default::default(),
            names: Default::default(),
        })
    }
    pub(crate) fn hinted(
        &self,
        dst: std::net::SocketAddr,
        name: Option<&str>,
        network: u8,
    ) -> PathChoice {
        let plain = self.evaluate(&Address::SocketAddress(dst), network);
        let Some(host) = name else { return plain };
        if plain == Block {
            return Block;
        }
        let named = Address::DomainNameAddress(host.to_owned(), dst.port());
        if self
            .first(&named, network, None)
            .is_some_and(|(_, path)| path == Block)
        {
            return Block;
        }
        self.first(&named, network, Some(dst.ip()))
            .map_or(self.fallback, |(_, p)| p)
    }
    pub(crate) async fn proxy_address(
        &self,
        dest: Address,
        network: u8,
        driver: Option<&dyn crate::tun::Underlay>,
    ) -> std::io::Result<Address> {
        if self.dns.proxy_ipv4
            && let Address::DomainNameAddress(name, port) = &dest
        {
            let addr = self
                .resolve_direct(name, *port, driver, None)
                .await?
                .into_iter()
                .find(|a| {
                    a.port() == *port
                        && crate::datagram::allowed(*a)
                        && !crate::dns::names::reserved(a.ip())
                        && self.evaluate(&Address::SocketAddress(*a), network) != Block
                })
                .ok_or(std::io::ErrorKind::PermissionDenied)?;
            return Ok(Address::SocketAddress(addr));
        }
        Ok(dest)
    }
    pub fn decide(&self, addr: &Address) -> PathChoice {
        self.evaluate(addr, 1)
    }
    pub fn decide_udp(&self, addr: &Address) -> PathChoice {
        self.evaluate(addr, 2)
    }
    fn evaluate(&self, addr: &Address, network: u8) -> PathChoice {
        self.first(addr, network, None)
            .map_or(self.fallback, |(_, path)| path)
    }
    // IP rules become eligible in their original positions. Matching a hostname
    // must not lose a higher-priority explicit domain rule or turn a deny into a dial.
    pub(crate) async fn select(
        &self,
        addr: &Address,
        network: u8,
        driver: Option<&dyn crate::tun::Underlay>,
        alias: Option<&str>,
    ) -> std::io::Result<(PathChoice, Option<std::net::SocketAddr>)> {
        use crate::dns::Strategy::*;
        let hit = self.first(addr, network, None);
        let base = hit.map_or(self.fallback, |(_, path)| path);
        let Address::DomainNameAddress(host, port) = addr else {
            return Ok((base, None));
        };
        if self.dns.strategy == AsIs
            || host.parse::<IpAddr>().is_ok()
            || (base == Block && hit.is_some())
            || (self.dns.strategy == IPIfNonMatch && hit.is_some())
        {
            return Ok((base, None));
        }
        let until = hit.map_or(self.rules.len(), |(n, _)| n + 1);
        if !self.rules[..until].iter().any(|(rule, _)| {
            (rule.network == 0 || rule.network & network != 0)
                && (rule.ports.is_empty() || rule.ports.iter().any(|r| r.contains(port)))
                && (rule.version.is_some()
                    || rule.destination.iter().any(|item| match item {
                        Condition::Private | Condition::Nets(_) => true,
                        Condition::Sets(tags) => {
                            tags.iter().any(|k| matches!(self.sets[k], Set::Ranges(_)))
                        }
                        _ => false,
                    }))
        }) {
            return Ok((base, None));
        }
        let ips = self.resolve_direct(host, *port, driver, alias).await?;
        let mut best = None;
        for a in ips.into_iter().filter(|a| a.is_ipv4() && a.port() == *port) {
            let (rank, path) = self
                .first(addr, network, Some(a.ip()))
                .unwrap_or((usize::MAX, self.fallback));
            if best.is_none_or(|(n, _, _)| rank < n) {
                best = Some((rank, path, a))
            }
        }
        let (_, path, a) = best.ok_or(std::io::ErrorKind::AddrNotAvailable)?;
        Ok((path, Some(a)))
    }
    pub(crate) async fn resolve_direct(
        &self,
        host: &str,
        port: u16,
        driver: Option<&dyn crate::tun::Underlay>,
        alias: Option<&str>,
    ) -> std::io::Result<Vec<std::net::SocketAddr>> {
        if let Some(ip) = self.dns.host(host) {
            return Ok(vec![(ip, port).into()]);
        }
        if let Some(server) = &self.dns.direct {
            let ip = Address::SocketAddress(server.address());
            if self.decide(&ip) == Block || (server.udp() && self.decide_udp(&ip) == Block) {
                return Err(std::io::ErrorKind::PermissionDenied.into());
            }
        }
        tokio::time::timeout(
            self.dns.limit(),
            self.direct_cache
                .resolve(&self.dns, host, port, driver, alias),
        )
        .await?
    }
    pub(crate) fn remote_dns(
        &self,
        original: std::net::SocketAddr,
    ) -> std::io::Result<std::net::SocketAddr> {
        if original.port() != 53 {
            return Ok(original);
        }
        if let Some(target) = self.dns.remote.as_ref().map(crate::dns::Server::address) {
            let dst = Address::SocketAddress(target);
            if self.decide(&dst) != Proxy || self.decide_udp(&dst) == Block {
                return Err(std::io::ErrorKind::PermissionDenied.into());
            }
            return Ok(target);
        }
        Ok(original)
    }
    fn first(
        &self,
        addr: &Address,
        network: u8,
        resolved: Option<IpAddr>,
    ) -> Option<(usize, PathChoice)> {
        let (host, literal) = match addr {
            Address::SocketAddress(a) => (String::new(), Some(a.ip().to_canonical())),
            Address::DomainNameAddress(name, _) => {
                let s = name.trim_end_matches('.').to_ascii_lowercase();
                let ip = s.parse::<IpAddr>().ok().map(|a| a.to_canonical());
                (s, ip)
            }
        };
        let ip = literal.or(resolved);
        for (rank, (rule, path)) in self.rules.iter().enumerate() {
            let hit = (rule.network == 0 || rule.network & network != 0)
                && rule
                    .version
                    .is_none_or(|v| ip.is_some_and(|i| i.is_ipv4() == (v == 4)))
                && (rule.ports.is_empty() || rule.ports.iter().any(|r| r.contains(&addr.port())))
                && (rule.destination.is_empty()
                    || rule.destination.iter().any(|condition| match condition {
                        Condition::Keyword(words) => {
                            literal.is_none() && words.iter().any(|w| host.contains(w))
                        }
                        Condition::Private => ip.is_some_and(private),
                        Condition::Names(names, suffix) => {
                            literal.is_none()
                                && names.iter().any(|v| {
                                    host == *v
                                        || *suffix
                                            && host.strip_suffix(v).is_some_and(|left| {
                                                v.starts_with('.') || left.ends_with('.')
                                            })
                                })
                        }
                        Condition::Sets(tags) => tags.iter().any(|k| {
                            self.sets[k].matches(&host, ip)
                                || (resolved.is_some() && self.sets[k].matches(&host, None))
                        }),
                        Condition::Nets(nets) => {
                            ip.is_some_and(|ip| nets.iter().any(|n| n.contains(&ip)))
                        }
                    }));
            if hit != rule.invert {
                return Some((rank, *path));
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn udp_and_tcp_do_not_share_port_policy() {
        let r=Router::load(&json!({"final":-1,"rules":[
            {"action":"reject","network":"udp","port":[53,"443"],"ip_version":4},
            {"action":"route","outbound":-2,"network":["tcp"],"port_range":["80:82","8443:"],"port":443,"domain_suffix":"example.org","domain_keyword":"localhost"},
            {"action":"route","outbound":-2,"ip_cidr":"192.168.1.1","port_range":":53"}
        ]}),Path::new(".")).unwrap();
        let addr = |s: &str, p| Address::from((s.to_string(), p));
        assert_eq!(r.decide_udp(&addr("192.168.1.1", 53)), Block);
        assert_eq!(r.decide(&addr("192.168.1.1", 53)), Direct);
        assert_eq!(r.decide_udp(&addr("192.168.1.1", 54)), Proxy);
        assert_eq!(r.decide_udp(&addr("::ffff:192.168.1.1", 443)), Block);
        assert_eq!(r.decide_udp(&addr("::1", 443)), Proxy);
        for p in [80, 81, 82, 443, 8443, 65535] {
            assert_eq!(r.decide(&addr("A.EXAMPLE.ORG.", p)), Direct);
            assert_eq!(r.decide(&addr("my-localhost", p)), Direct);
            assert_eq!(r.decide(&addr("notexample.org", p)), Proxy);
            assert_eq!(r.decide_udp(&addr("a.example.org", p)), Proxy);
        }
        assert_eq!(r.decide(&addr("example.org", 83)), Proxy);
    }
    #[test]
    fn invert_whole_policy_and_reject_invalid_filters() {
        let r=Router::load(&json!({"final":-1,"rules":[{"action":"reject","network":"tcp","port":443,"invert":true}]}),Path::new(".")).unwrap();
        let a = Address::from(("test".to_owned(), 443));
        assert_eq!(r.decide(&a), Proxy);
        assert_eq!(r.decide_udp(&a), Block);
        for item in [
            json!({"port":0}),
            json!({"port":[80,65536]}),
            json!({"port_range":"100:99"}),
            json!({"port_range":":"}),
            json!({"network":["tcp","bad"]}),
            json!({"invert":true}),
            json!({"ip_version":5}),
            json!({"domain_suffix":"."}),
        ] {
            let mut item = item;
            item["action"] = json!("reject");
            assert!(Router::load(&json!({"final":-1,"rules":[item]}), Path::new(".")).is_err());
        }
    }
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
