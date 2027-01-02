//! Resolver policy is immutable for a listener. No global address overrides.
use crate::{egress::Egress, store::Result, tun::Underlay};
use simple_dns::{CLASS, Name, OPCODE, Packet, PacketFlag, Question, RCODE, TYPE, rdata::RData};
use std::{
    io,
    net::{Ipv4Addr, SocketAddr},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    time::timeout,
};
use tokio_rustls::rustls::pki_types::ServerName;
mod cache;
mod document;
mod doh;
pub(crate) mod names;
pub(crate) use cache::Cache;

pub const PRESETS: [(&str, &str); 6] = [
    (
        "Cloudflare    ·    DoH",
        "https://cloudflare-dns.com@1.1.1.1/dns-query",
    ),
    ("Google    ·    DoH", "https://dns.google@8.8.8.8/dns-query"),
    (
        "Quad9    ·    DoH",
        "https://dns.quad9.net@9.9.9.9/dns-query",
    ),
    ("Cloudflare    ·    DoT", "tls://one.one.one.one@1.1.1.1"),
    ("Google    ·    DoT", "tls://dns.google@8.8.8.8"),
    ("Quad9    ·    DoT", "tls://dns.quad9.net@9.9.9.9"),
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Strategy {
    #[default]
    AsIs,
    IPIfNonMatch,
    IPOnDemand,
}
impl Strategy {
    pub fn label(self) -> &'static str {
        match self {
            Self::AsIs => "AsIs",
            Self::IPIfNonMatch => "IPIfNonMatch",
            Self::IPOnDemand => "IPOnDemand",
        }
    }
    pub fn advance(self) -> Self {
        match self {
            Self::AsIs => Self::IPIfNonMatch,
            Self::IPIfNonMatch => Self::IPOnDemand,
            Self::IPOnDemand => Self::AsIs,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueryFilter {
    #[default]
    Off,
    NoAaaa,
    NoBinding,
    Both,
}
impl QueryFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::NoAaaa => "AAAA",
            Self::NoBinding => "HTTPS + SVCB",
            Self::Both => "AAAA + HTTPS + SVCB",
        }
    }
    pub fn advance(self) -> Self {
        match self {
            Self::Off => Self::NoAaaa,
            Self::NoAaaa => Self::NoBinding,
            Self::NoBinding => Self::Both,
            Self::Both => Self::Off,
        }
    }
    pub(crate) fn answer(self, req: &Packet<'_>) -> io::Result<Option<Vec<u8>>> {
        let [q] = req.questions.as_slice() else {
            return Err(bad());
        };
        let blocked = (matches!(self, Self::NoAaaa | Self::Both) && q.qtype == TYPE::AAAA.into())
            || (matches!(self, Self::NoBinding | Self::Both)
                && (q.qtype == TYPE::HTTPS.into() || q.qtype == TYPE::SVCB.into()));
        if !blocked || q.qclass != CLASS::IN.into() {
            return Ok(None);
        }
        let mut reply = Packet::new_reply(req.id());
        reply.set_flags(PacketFlag::RECURSION_AVAILABLE);
        if req.has_flags(PacketFlag::RECURSION_DESIRED) {
            reply.set_flags(PacketFlag::RECURSION_DESIRED);
        }
        reply.questions.push(q.clone());
        reply.build_bytes_vec().map(Some).map_err(|_| bad())
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub query_filter: QueryFilter,
    pub udp_probe: Option<SocketAddr>,
    pub strategy: Strategy,
    pub direct: Option<Server>,
    pub bootstrap: Option<Server>,
    pub remote: Option<Server>,
    hosts: std::collections::BTreeMap<String, Ipv4Addr>,
    deadline: Option<u16>,
    cache_limit: u16,
    pub sniff: bool,
    pub fake_ip: bool,
    pub reverse: bool,
    pub proxy_ipv4: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    addr: SocketAddr,
    mode: Mode,
    pub(crate) filter: QueryFilter,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Mode {
    Udp,
    Tcp,
    Tls(String),
    Https(String, String),
}
const INVALID: &str = "نشانی DNS معتبر نیست. نمونهٔ درست 1.1.1.1 یا tcp://1.1.1.1:53 است";
fn addr(s: &str, port: u16) -> Result<SocketAddr> {
    let a = s
        .parse::<Ipv4Addr>()
        .map(|ip| SocketAddr::new(ip.into(), port))
        .or_else(|_| s.parse())
        .map_err(|_| INVALID)?;
    if a.ip().is_loopback() && a.is_ipv4() && a.port() != 0 || crate::datagram::allowed(a) {
        Ok(a)
    } else {
        Err(INVALID)
    }
}
impl Server {
    pub(crate) fn address(&self) -> SocketAddr {
        self.addr
    }
    pub(crate) fn udp(&self) -> bool {
        self.mode == Mode::Udp
    }
    fn parse(s: &str) -> Result<Option<Self>> {
        let s = s.trim();
        if s.is_empty() {
            return Ok(None);
        }
        let (addr, mode) = if let Some(d) = s.strip_prefix("https://") {
            doh::parse(d)?
        } else if let Some(t) = s.strip_prefix("tls://") {
            let (name, ip) = t.split_once('@').ok_or(INVALID)?;
            if name.len() > 253 || !matches!(ServerName::try_from(name), Ok(ServerName::DnsName(_)))
            {
                return Err(INVALID);
            }
            (addr(ip, 853)?, Mode::Tls(name.to_ascii_lowercase()))
        } else if let Some(ip) = s.strip_prefix("tcp://") {
            (addr(ip, 53)?, Mode::Tcp)
        } else {
            (addr(s.strip_prefix("udp://").unwrap_or(s), 53)?, Mode::Udp)
        };
        Ok(Some(Self {
            addr,
            mode,
            filter: QueryFilter::Off,
        }))
    }
    fn display(&self) -> String {
        match &self.mode {
            Mode::Https(name, path) if name == &self.addr.ip().to_string() => {
                format!("https://{}{path}", self.addr)
            }
            Mode::Https(name, path) => format!("https://{name}@{}{path}", self.addr),
            Mode::Udp => self.addr.to_string(),
            Mode::Tcp => format!("tcp://{}", self.addr),
            Mode::Tls(name) => format!("tls://{name}@{}", self.addr),
        }
    }
}
impl Settings {
    pub(crate) fn host(&self, name: &str) -> Option<Ipv4Addr> {
        self.hosts
            .get(&name.trim_end_matches('.').to_ascii_lowercase())
            .copied()
    }
    pub(crate) fn limit(&self) -> Duration {
        Duration::from_millis(u64::from(self.deadline.unwrap_or(5000)))
    }
    pub(crate) fn inspect_queries(&self) -> bool {
        self.fake_ip
            || self.reverse
            || self.query_filter != QueryFilter::Off
            || self.remote.as_ref().is_some_and(Server::encrypted)
    }
    pub(crate) fn handler(&self, target: SocketAddr) -> Option<Server> {
        if !self.inspect_queries() {
            return None;
        }
        let mut server = self.remote.clone().unwrap_or(Server {
            addr: target,
            mode: Mode::Tcp,
            filter: QueryFilter::Off,
        });
        server.filter = self.query_filter;
        Some(server)
    }
    pub fn value(&self, row: usize) -> String {
        match row {
            0 => self.strategy.label().into(),
            8 if self.cache_limit > 0 => self.cache_limit.to_string(),
            9..=12 => if [self.sniff, self.fake_ip, self.reverse, self.proxy_ipv4][row - 9] {
                "On"
            } else {
                "Off"
            }
            .into(),
            6 => self.query_filter.label().into(),
            7 => self.udp_probe.map(|a| a.to_string()).unwrap_or_default(),
            1 => self
                .direct
                .as_ref()
                .map(Server::display)
                .unwrap_or_default(),
            2 => self
                .bootstrap
                .as_ref()
                .map(Server::display)
                .unwrap_or_default(),
            3 => self
                .remote
                .as_ref()
                .map(|s| {
                    if s.mode == Mode::Tcp {
                        s.addr.to_string()
                    } else {
                        s.display()
                    }
                })
                .unwrap_or_default(),
            4 => self
                .hosts
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(","),
            5 => self.deadline.map(|n| n.to_string()).unwrap_or_default(),
            _ => String::new(),
        }
    }
    pub fn edit(&mut self, row: usize, text: &str) -> Result<()> {
        if text.len() > 144 {
            return Err(INVALID);
        }
        let s = text.trim();
        match row {
            0 => {
                self.strategy = match s {
                    "AsIs" => Strategy::AsIs,
                    "IPIfNonMatch" => Strategy::IPIfNonMatch,
                    "IPOnDemand" => Strategy::IPOnDemand,
                    _ => return Err(INVALID),
                }
            }
            9..=12 => {
                let v = match s {
                    "On" => true,
                    "Off" => false,
                    _ => return Err(INVALID),
                };
                match row {
                    9 => self.sniff = v,
                    10 => self.fake_ip = v,
                    11 => self.reverse = v,
                    _ => self.proxy_ipv4 = v,
                }
            }
            1 => self.direct = Server::parse(s)?,
            8 => {
                self.cache_limit = if s.is_empty() {
                    0
                } else {
                    s.parse::<u16>()
                        .ok()
                        .filter(|n| *n <= 1024)
                        .ok_or("ظرفیت کش باید بین صفر و ۱۰۲۴ باشد")?
                }
            }
            6 => {
                self.query_filter = [
                    QueryFilter::Off,
                    QueryFilter::NoAaaa,
                    QueryFilter::NoBinding,
                    QueryFilter::Both,
                ]
                .into_iter()
                .find(|f| f.label() == s)
                .ok_or(INVALID)?
            }
            7 => {
                self.udp_probe = if s.is_empty() {
                    None
                } else {
                    let target = addr(s.strip_prefix("udp://").unwrap_or(s), 53)?;
                    if !crate::datagram::allowed(target) {
                        return Err(INVALID);
                    }
                    Some(target)
                }
            }
            4 => {
                let mut hosts = std::collections::BTreeMap::new();
                const E: &str = "هر نام را یک بار، به شکل domain=IPv4 بنویسید";
                if !s.is_empty() {
                    for pair in s.split(',') {
                        let (name, ip) = pair.split_once('=').ok_or(E)?;
                        let key =
                            crate::profile_edit::valid_host(name.trim().trim_end_matches('.'))
                                .map_err(|_| E)?;
                        let a = ip.trim().parse::<Ipv4Addr>().map_err(|_| E)?;
                        if key.parse::<std::net::IpAddr>().is_ok()
                            || !crate::datagram::allowed((a, 53).into())
                            || hosts.insert(key, a).is_some()
                        {
                            return Err(E);
                        }
                    }
                }
                self.hosts = hosts
            }
            5 => {
                self.deadline = if s.is_empty() {
                    None
                } else {
                    Some(
                        s.parse::<u16>()
                            .ok()
                            .filter(|n| (200..=5000).contains(n))
                            .ok_or("مهلت DNS باید بین ۲۰۰ و ۵۰۰۰ میلی‌ثانیه باشد")?,
                    )
                }
            }
            2 => self.bootstrap = Server::parse(s)?,
            3 => {
                self.remote = if s.is_empty() {
                    None
                } else {
                    let target = if s.starts_with("tls://") || s.starts_with("https://") {
                        Server::parse(s)?.ok_or(INVALID)?
                    } else {
                        Server {
                            addr: addr(s.strip_prefix("tcp://").unwrap_or(s), 53)?,
                            mode: Mode::Tcp,
                            filter: QueryFilter::Off,
                        }
                    };
                    if !crate::datagram::allowed(target.addr) {
                        return Err("برای DNS داخل تونل یک مقصد IPv4 معتبر وارد کنید");
                    }
                    Some(target)
                }
            }
            _ => return Err(INVALID),
        }
        Ok(())
    }
}
fn bad() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn id() -> io::Result<u16> {
    let mut b = [0; 2];
    getrandom::fill(&mut b).map_err(|_| bad())?;
    Ok(u16::from_be_bytes(b))
}
fn request(host: &str, id: u16) -> io::Result<Vec<u8>> {
    let name = Name::new(host).map_err(|_| bad())?;
    let mut q = Packet::new_query(id);
    q.set_flags(PacketFlag::RECURSION_DESIRED);
    q.questions
        .push(Question::new(name, TYPE::A.into(), CLASS::IN.into(), false));
    q.build_bytes_vec().map_err(|_| bad())
}
fn answers(msg: &[u8], host: &str, port: u16, id: u16) -> io::Result<(Vec<SocketAddr>, Duration)> {
    let p = Packet::parse(msg).map_err(|_| bad())?;
    let [q] = p.questions.as_slice() else {
        return Err(bad());
    };
    if p.id() != id
        || p.opcode() != OPCODE::StandardQuery
        || !p.has_flags(PacketFlag::RESPONSE)
        || p.has_flags(PacketFlag::TRUNCATION)
        || p.rcode() != RCODE::NoError
        || q.qname != Name::new(host).map_err(|_| bad())?
        || q.qclass != CLASS::IN.into()
        || q.qtype != TYPE::A.into()
        || q.unicast_response
    {
        return Err(bad());
    }
    let mut name = &q.qname;
    // The full validated alias chain bounds the lifetime of the answer.
    let mut ttl = 300;
    for _ in 0..=8 {
        let mut out = vec![];
        let mut alias = None;
        for rr in p
            .answers
            .iter()
            .filter(|r| r.class == CLASS::IN && r.name == *name)
        {
            if matches!(rr.rdata, RData::A(_) | RData::CNAME(_)) {
                ttl = ttl.min(if rr.ttl > i32::MAX as u32 { 0 } else { rr.ttl });
            }
            match &rr.rdata {
                RData::A(a) if out.len() < 32 => {
                    out.push(SocketAddr::new(Ipv4Addr::from(a.address).into(), port))
                }
                RData::CNAME(_) if alias.is_some() => return Err(bad()),
                RData::CNAME(c) => alias = Some(&c.0),
                _ => (),
            }
        }
        if let Some(next) = alias {
            if !out.is_empty() {
                return Err(bad());
            }
            name = next
        } else if out.is_empty() {
            return Err(io::ErrorKind::AddrNotAvailable.into());
        } else {
            return Ok((out, Duration::from_secs(ttl.into())));
        }
    }
    Err(bad())
}
async fn framed(mut stream: impl AsyncRead + AsyncWrite + Unpin, q: &[u8]) -> io::Result<Vec<u8>> {
    stream.write_u16(q.len() as u16).await?;
    stream.write_all(q).await?;
    stream.flush().await?;
    let len = usize::from(stream.read_u16().await?);
    if !(12..=16384).contains(&len) {
        return Err(bad());
    }
    let mut b = vec![0; len];
    stream.read_exact(&mut b).await?;
    Ok(b)
}
/// Use the same physical adapter as the eventual connection. The OS is never
/// a fallback after the user selected a custom resolver.
impl Server {
    pub(crate) fn encrypted(&self) -> bool {
        matches!(self.mode, Mode::Https(..) | Mode::Tls(..))
    }
    pub(crate) async fn exchange(
        &self,
        stream: tokio::net::TcpStream,
        q: &[u8],
    ) -> io::Result<Vec<u8>> {
        match &self.mode {
            Mode::Tls(name) => {
                framed(crate::upstream::tls_stream(stream, name, &[]).await?, q).await
            }
            Mode::Https(name, path) => {
                let tls = crate::upstream::tls_stream(stream, name, &[b"h2", b"http/1.1"]).await?;
                match tls.get_ref().1.alpn_protocol() {
                    Some(b"h2") => doh::post_h2(tls, name, self.addr.port(), path, q).await,
                    None | Some(b"http/1.1") => {
                        doh::post(tls, name, self.addr.port(), path, q).await
                    }
                    _ => Err(bad()),
                }
            }
            _ => framed(stream, q).await,
        }
    }
    pub(crate) async fn lookup(
        &self,
        host: &str,
        port: u16,
        link: &Egress,
        driver: Option<&dyn Underlay>,
        alias: Option<&str>,
    ) -> io::Result<Vec<SocketAddr>> {
        self.lookup_timed(host, port, link, driver, alias)
            .await
            .map(|(addrs, _)| addrs)
    }
    async fn lookup_timed(
        &self,
        host: &str,
        port: u16,
        link: &Egress,
        driver: Option<&dyn Underlay>,
        alias: Option<&str>,
    ) -> io::Result<(Vec<SocketAddr>, Duration)> {
        if alias.is_some() && driver.is_none() {
            return Err(io::ErrorKind::NetworkUnreachable.into());
        }
        let host = host.strip_suffix('.').unwrap_or(host);
        if let Ok(ip) = host.parse::<Ipv4Addr>() {
            return Ok((vec![SocketAddr::new(ip.into(), port)], Duration::ZERO));
        }
        let id = id()?;
        let q = request(host, id)?;
        timeout(Duration::from_secs(5), async {
            if self.mode == Mode::Udp {
                let socket = if let Some(d) = driver {
                    d.direct_udp(self.addr, alias).await?
                } else {
                    let s = link.udp(0).await?;
                    s.connect(self.addr).await?;
                    s
                };
                socket.send(&q).await?;
                let mut b = [0; 4097];
                loop {
                    let n = socket.recv(&mut b).await?;
                    if n < 12 || b[..2] != id.to_be_bytes() {
                        continue;
                    }
                    if n > 4096 || b[2] & 2 != 0 {
                        break;
                    }
                    return answers(&b[..n], host, port, id);
                }
            }
            let stream = if let Some(d) = driver {
                d.direct(self.addr, alias).await?
            } else {
                link.dial(self.addr).await?
            };
            let msg = self.exchange(stream, &q).await?;
            answers(&msg, host, port, id)
        })
        .await?
    }
}
pub(crate) async fn direct(
    server: Option<&Server>,
    host: &str,
    port: u16,
    driver: Option<&dyn Underlay>,
    alias: Option<&str>,
) -> io::Result<Vec<SocketAddr>> {
    if let Some(server) = server {
        return server
            .lookup(host, port, &Egress::default(), driver, alias)
            .await;
    }
    if let Some(d) = driver {
        return d.resolve(host, port, alias).await;
    }
    if alias.is_some() {
        return Err(io::ErrorKind::NetworkUnreachable.into());
    }
    Egress::default().resolve(host, port).await
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::routing::{PathChoice::*, Router};
    use serde_json::json;
    use shadowsocks::relay::socks5::Address;
    use std::path::Path;
    use tokio::net::{TcpListener, UdpSocket};
    fn response(q: &[u8]) -> Vec<u8> {
        let mut out = q.to_vec();
        out[2] = 0x81;
        out[3] = 0x80;
        out[7] = 1;
        out.extend_from_slice(&[192, 12, 0, 1, 0, 1, 0, 0, 0, 30, 0, 4, 192, 0, 2, 60]);
        out
    }
    #[test]
    fn filter_and_probe_settings_are_validated_without_mutating_previous_values() {
        let mut v = Settings::default();
        for row in [6, 7] {
            let value = if row == 6 {
                "AAAA + HTTPS + SVCB"
            } else {
                "192.0.2.1:5353"
            };
            v.edit(row, value).unwrap();
            assert_eq!(v.value(row), value);
            for bad in [
                "127.0.0.1",
                "0.0.0.0",
                "0.0.0.0:0",
                "256.1.1.1",
                "ftp://example.invalid",
                "::1",
            ] {
                assert!(v.edit(row, bad).is_err());
                assert_eq!(v.value(row), value);
            }
        }
        let mut f = QueryFilter::Off;
        for _ in 0..4 {
            f = f.advance();
        }
        assert_eq!(f, QueryFilter::Off);
    }
    #[tokio::test]
    async fn tun_filters_only_requested_dns_types_before_contacting_proxy() {
        let target = "192.0.2.1:53".parse().unwrap();
        let proxy = "127.0.0.1:0".parse().unwrap();
        let mut s = Settings::default();
        assert!(s.handler(target).is_none());
        for v in [
            QueryFilter::NoAaaa,
            QueryFilter::NoBinding,
            QueryFilter::Both,
        ] {
            s.edit(6, v.label()).unwrap();
            let handler = s.handler(target).unwrap();
            for record in [TYPE::A, TYPE::AAAA, TYPE::HTTPS, TYPE::SVCB] {
                let mut packet = Packet::new_query(101);
                packet.questions.push(Question::new(
                    Name::new("example.invalid").unwrap(),
                    record.into(),
                    CLASS::IN.into(),
                    false,
                ));
                let data = packet.build_bytes_vec().unwrap();
                let result = crate::tun::dns(proxy, target, Some(&handler), &data).await;
                let filtered = match record {
                    TYPE::AAAA => v != QueryFilter::NoBinding,
                    TYPE::HTTPS | TYPE::SVCB => v != QueryFilter::NoAaaa,
                    _ => false,
                };
                if !filtered {
                    assert!(result.is_err());
                    continue;
                }
                let msg = result.unwrap();
                let resp = Packet::parse(&msg).unwrap();
                assert!(resp.has_flags(PacketFlag::RESPONSE));
                assert_eq!(resp.rcode(), RCODE::NoError);
                assert!(resp.answers.is_empty());
                assert_eq!(resp.id(), 101);
                assert_eq!(resp.questions[0].qtype, record.into());
            }
        }
    }
    #[test]
    fn rejects_malformed_and_wrong_question() {
        let q = request("a.invalid", 42).unwrap();
        let reply = response(&q);
        assert_eq!(
            answers(&reply, "a.invalid", 80, 42).unwrap().0[0],
            "192.0.2.60:80".parse().unwrap()
        );
        for m in 0..reply.len() {
            assert!(answers(&reply[..m], "a.invalid", 80, 42).is_err())
        }
        assert!(answers(&reply, "b.invalid", 80, 42).is_err());
        assert!(answers(&reply, "a.invalid", 80, 43).is_err());
        let mut bad = reply.clone();
        bad[2] |= 2;
        assert!(answers(&bad, "a.invalid", 80, 42).is_err());
        let mut bad = reply.clone();
        bad[q.len() + 1] = 14;
        assert!(answers(&bad, "a.invalid", 80, 42).is_err());
    }
    #[test]
    fn static_hosts_and_deadlines_validate_before_replace() {
        let mut s = Settings::default();
        s.edit(4, "A.invalid=192.0.2.1, b.invalid=10.1.1.1")
            .unwrap();
        assert_eq!(s.host("a.INVALID."), Some(Ipv4Addr::new(192, 0, 2, 1)));
        for v in [
            "a.invalid=127.0.0.1",
            "*=10.1.1.2",
            "a.invalid=10.1.1.2,A.invalid=10.1.1.3",
        ] {
            assert!(s.edit(4, v).is_err());
            assert!(s.host("b.invalid").is_some())
        }
        s.edit(5, "1750").unwrap();
        assert!(s.edit(5, "1").is_err());
        assert_eq!(s.limit().as_millis(), 1750)
    }
    #[test]
    fn encrypted_choices_are_independent_and_invalid_cache_sizes_are_atomic() {
        let mut settings = Settings::default();
        for row in 1..=3 {
            for (_, address) in PRESETS {
                settings.edit(row, address).unwrap();
                let mut restored = Settings::default();
                restored.edit(row, &settings.value(row)).unwrap();
                assert_eq!(settings, restored);
            }
            settings.edit(row, "").unwrap();
            assert_eq!(Settings::default(), settings);
        }
        settings.edit(8, "1024").unwrap();
        for invalid in ["1025", "-1", "bad", "1.5"] {
            assert!(settings.edit(8, invalid).is_err());
            assert_eq!(settings.value(8), "1024");
        }
        settings.edit(8, "0").unwrap();
        assert_eq!(Settings::default(), settings);
    }

    #[test]
    fn ttl_is_bounded_by_every_alias_and_rejects_reserved_high_bit() {
        let mut q = request("a.invalid", 42).unwrap();
        q[2] = 0x81;
        q[3] = 0x80;
        q[7] = 2;
        q.extend_from_slice(&[192, 12, 0, 5, 0, 1, 0, 0, 0, 3, 0, 4, 1, b'b', 192, 14]);
        q.extend_from_slice(&[
            1, b'b', 192, 14, 0, 1, 0, 1, 0, 0, 0, 30, 0, 4, 192, 0, 2, 60,
        ]);
        assert_eq!(
            answers(&q, "a.invalid", 80, 42).unwrap().1,
            Duration::from_secs(3)
        );
        let mut msg = response(&request("a.invalid", 42).unwrap());
        let index = msg.len() - 10;
        for (ttl, expected) in [(0_u32, 0), (50, 50), (3600, 300), (u32::MAX, 0)] {
            msg[index..index + 4].copy_from_slice(&ttl.to_be_bytes());
            assert_eq!(
                answers(&msg, "a.invalid", 80, 42).unwrap().1,
                Duration::from_secs(expected)
            );
        }
    }

    #[tokio::test]
    async fn cache_reuses_valid_a_records_only_within_one_resolver_and_session() {
        let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let other = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut settings = Settings::default();
        settings
            .edit(1, &udp.local_addr().unwrap().to_string())
            .unwrap();
        let other_addr = other.local_addr().unwrap().to_string();
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        use std::sync::atomic::Ordering::SeqCst;
        for s in [udp, other] {
            let count = count.clone();
            tokio::spawn(async move {
                let mut b = [0; 512];
                while let Ok((n, peer)) = s.recv_from(&mut b).await {
                    let mut msg = response(&b[..n]);
                    let seq = count.fetch_add(1, SeqCst);
                    *msg.last_mut().unwrap() = (seq + 1) as u8;
                    if seq == 6 {
                        let end = msg.len() - 6;
                        msg[end - 4..end].fill(0);
                    }
                    s.send_to(&msg, peer).await.unwrap();
                }
            });
        }
        let cache = Cache::default();
        async fn run(cache: &Cache, settings: &Settings, name: &str, port: u16) -> SocketAddr {
            cache
                .resolve(settings, name, port, None, None)
                .await
                .unwrap()[0]
        }
        run(&cache, &settings, "a.invalid", 53).await;
        run(&cache, &settings, "a.invalid", 53).await;
        assert_eq!(cache.len_for_test(), 0);
        settings.edit(8, "1").unwrap();
        let x = run(&cache, &settings, "a.invalid", 443).await;
        let y = run(&cache, &settings, "A.INVALID.", 80).await;
        assert_eq!(x.ip(), y.ip());
        assert_eq!(y.port(), 80);
        assert!(
            cache
                .resolve(&settings, "a.invalid", 80, None, Some("absent"))
                .await
                .is_err()
        );
        assert_eq!(count.load(SeqCst), 3);
        run(&cache, &settings, "b.invalid", 80).await;
        assert_eq!(cache.len_for_test(), 1);
        assert_ne!(x, run(&cache, &settings, "a.invalid", 443).await);
        settings.edit(1, &other_addr).unwrap();
        run(&cache, &settings, "a.invalid", 443).await;
        assert_eq!(count.load(SeqCst), 6);
        let fresh = Cache::default();
        run(&fresh, &settings, "a.invalid", 443).await;
        assert_eq!(fresh.len_for_test(), 0);
        run(&fresh, &settings, "a.invalid", 443).await;
        assert_eq!(fresh.len_for_test(), 1);
        assert_eq!(count.load(SeqCst), 8);
    }

    #[test]
    fn strict_format_and_reset() {
        let mut p = Settings::default();
        for s in [
            "1.1.1.1",
            "tcp://192.0.2.9:5353",
            "tls://dns.example@192.0.2.9",
            "https://dns.example@192.0.2.9/dns-query",
            "https://192.0.2.9:8443/dns-query",
            "https://dns.example@192.0.2.9",
            "udp://192.0.2.1:53",
        ] {
            p.edit(1, s).unwrap();
            let saved = p.clone();
            p.edit(1, &saved.value(1)).unwrap();
            assert_eq!(p, saved);
            for bad in [
                "0.0.0.0",
                "",
                "192.0.2.2:0",
                "https://dns.example",
                "https://dns.example@192.0.2.9:0/",
                "https://user:pass@192.0.2.10/dns-query",
                "https://dns.example@192.0.2.9/dns-query?token=bad",
                "https://dns.example@192.0.2.9/path\r\nX-a: bad",
                "::1",
                "tls://dns.example",
                "tls://192.0.2.2@1.2.3.4",
                "224.0.0.1",
                "1.1.1.1:99999",
                "udp://user@192.0.2.9",
            ] {
                if !bad.is_empty() {
                    assert!(p.edit(1, bad).is_err());
                    assert_eq!(p, saved)
                }
            }
        }
        assert!(p.edit(3, "127.0.0.1").is_err());
        assert!(p.edit(3, "udp://192.0.2.1").is_err());
        for v in [
            "https://dns.example@192.0.2.7/dns-query",
            "tls://dns.example@192.0.2.7:853",
        ] {
            p.edit(3, v).unwrap();
            let value = p.value(3);
            let before = p.clone();
            p.edit(3, &value).unwrap();
            assert_eq!(p, before);
            assert!(p.remote.as_ref().unwrap().encrypted());
            assert!(p.edit(3, "https://127.0.0.1/dns-query").is_err());
            assert_eq!(p, before);
        }
        p.edit(3, "").unwrap();
        p.edit(1, "").unwrap();
        assert_eq!(p, Settings::default())
    }
    #[tokio::test]
    async fn udp_truncation_uses_same_resolver_over_tcp_and_bootstrap_keeps_port() {
        let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = tcp.local_addr().unwrap();
        let udp = UdpSocket::bind(addr).await.unwrap();
        let responder = tokio::spawn(async move {
            let mut b = [0; 512];
            let (n, peer) = udp.recv_from(&mut b).await.unwrap();
            let mut reply = response(&b[..n]);
            reply[2] |= 2;
            udp.send_to(&reply, peer).await.unwrap();
            let (mut stream, _) = tcp.accept().await.unwrap();
            assert_eq!(n, stream.read_u16().await.unwrap() as usize);
            let mut actual = vec![0; n];
            stream.read_exact(&mut actual).await.unwrap();
            assert_eq!(actual, b[..n]);
            let reply = response(&actual);
            stream.write_u16(reply.len() as u16).await.unwrap();
            stream.write_all(&reply).await.unwrap()
        });
        let mut p = Settings::default();
        p.edit(2, &addr.to_string()).unwrap();
        let mut link = Egress::default();
        link.bootstrap_dns(p.bootstrap);
        assert_eq!(
            link.resolve("a.invalid", 5000).await.unwrap(),
            vec!["192.0.2.60:5000".parse().unwrap()]
        );
        responder.await.unwrap();
        assert!(link.resolve("localhost", 5000).await.is_err());
    }
    #[tokio::test]
    async fn routing_modes_keep_order_avoid_unneeded_queries_and_reject_ip() {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut r = Router::load(
            &json!({"final":-1,"rules":[
            {"action":"reject","domain_suffix":"deny.invalid"},
            {"action":"reject","network":"udp","ip_cidr":"192.0.2.60"},
            {"action":"route","outbound":-2,"ip_cidr":"192.0.2.0/24"},
            {"action":"route","outbound":-1,"domain_suffix":"known.invalid"}
            ]}),
            Path::new("."),
        )
        .unwrap();
        r.dns
            .edit(1, &socket.local_addr().unwrap().to_string())
            .unwrap();
        let addr = |n: &str| Address::DomainNameAddress(n.to_string(), 443);
        let task = tokio::spawn(async move {
            let mut names = vec![];
            for _ in 0..3 {
                let mut b = [0; 512];
                let (n, peer) = socket.recv_from(&mut b).await.unwrap();
                names.push(
                    Packet::parse(&b[..n]).unwrap().questions[0]
                        .qname
                        .to_string(),
                );
                socket.send_to(&response(&b[..n]), peer).await.unwrap();
            }
            names
        });
        for (mode, domain, net, outcome) in [
            (Strategy::AsIs, "a.invalid", 1, Proxy),
            (Strategy::IPIfNonMatch, "known.invalid", 1, Proxy),
            (Strategy::IPIfNonMatch, "a.invalid", 1, Direct),
            (Strategy::IPOnDemand, "deny.invalid", 1, Block),
            (Strategy::IPOnDemand, "known.invalid", 1, Direct),
            (Strategy::IPOnDemand, "b.invalid", 2, Block),
        ] {
            r.dns.strategy = mode;
            let (path, ip) = r.select(&addr(domain), net, None, None).await.unwrap();
            assert_eq!(path, outcome);
            if outcome == Direct {
                assert_eq!(ip.unwrap(), "192.0.2.60:443".parse().unwrap())
            }
        }
        assert_eq!(
            task.await.unwrap(),
            ["a.invalid", "known.invalid", "b.invalid"]
        );
    }
    #[test]
    fn tunneled_dns_will_not_rewrite_non_dns_or_bypass_a_block() {
        let mut r = Router::load(
            &json!({"final":-1,"rules":[{"action":"reject","ip_cidr":"192.0.2.9"}]}),
            Path::new("."),
        )
        .unwrap();
        let dst = "192.0.2.1:53".parse().unwrap();
        let http = "192.0.2.1:80".parse().unwrap();
        assert_eq!(r.remote_dns(dst).unwrap(), dst);
        r.dns.edit(3, "192.0.2.9").unwrap();
        assert!(r.remote_dns(dst).is_err());
        assert_eq!(r.remote_dns(http).unwrap(), http);
        r.dns.edit(3, "192.0.2.10:5353").unwrap();
        assert_eq!(
            r.remote_dns(dst).unwrap(),
            "192.0.2.10:5353".parse().unwrap()
        )
    }
}
