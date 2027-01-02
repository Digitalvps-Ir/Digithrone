//! Short-lived synthetic A records and unambiguous reverse hints for a single TUN router.
//! The table is private to that capture. Never reassign a synthetic IP to a different
//! name while a client may still have the original IP in its socket table.
use super::{CLASS, OPCODE, Packet, PacketFlag, RData, TYPE, bad};
use simple_dns::{ResourceRecord, rdata::A};
use std::{
    collections::HashMap,
    io,
    net::{IpAddr, Ipv4Addr},
    sync::Mutex,
    time::{Duration, Instant},
};

const BASE: u32 = u32::from_be_bytes([198, 18, 0, 0]);
const SPACE: u32 = 131070;
const MAX: usize = 16384;

#[derive(Default)]
struct Table {
    start: Option<u32>,
    forward: HashMap<String, Ipv4Addr>,
    reverse: HashMap<Ipv4Addr, String>,
    observed: HashMap<Ipv4Addr, (Option<String>, Instant)>,
}
#[derive(Default)]
pub(crate) struct Names(Mutex<Table>);

pub(crate) fn reserved(ip: IpAddr) -> bool {
    matches!(ip,IpAddr::V4(v) if u32::from(v) >> 17 == BASE >> 17)
}
pub(crate) fn hostname(input: &str) -> Option<String> {
    let s = crate::profile_edit::valid_host(input.strip_suffix('.').unwrap_or(input)).ok()?;
    if !s.contains('.')
        || s.parse::<IpAddr>().is_ok()
        || [
            ".local",
            ".localhost",
            ".arpa",
            ".lan",
            ".internal",
            ".home",
            ".localdomain",
        ]
        .iter()
        .any(|e| s.ends_with(e))
    {
        return None;
    }
    Some(s)
}
fn question(pkt: &Packet<'_>) -> Option<String> {
    let [q] = pkt.questions.as_slice() else {
        return None;
    };
    if q.qclass != CLASS::IN.into()
        || q.unicast_response
        || pkt.opcode() != OPCODE::StandardQuery
        || pkt.has_flags(PacketFlag::TRUNCATION)
        || q.qname.as_bytes().any(|label| {
            !label
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || *b == b'-')
        })
    {
        return None;
    }
    hostname(&q.qname.to_string())
}
impl Names {
    pub(crate) fn mapped(&self, ip: IpAddr) -> io::Result<String> {
        let IpAddr::V4(ip) = ip else {
            return Err(bad());
        };
        self.0
            .lock()
            .map_err(|_| bad())?
            .reverse
            .get(&ip)
            .cloned()
            .ok_or_else(bad)
    }
    fn allocate(&self, name: String) -> io::Result<Ipv4Addr> {
        let mut t = self.0.lock().map_err(|_| bad())?;
        if let Some(ip) = t.forward.get(&name) {
            return Ok(*ip);
        }
        if t.forward.len() >= MAX {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        let start = match t.start {
            Some(x) => x,
            None => {
                let mut b = [0; 4];
                getrandom::fill(&mut b).map_err(|_| bad())?;
                let x = u32::from_ne_bytes(b) % SPACE;
                t.start = Some(x);
                x
            }
        };
        let ip = Ipv4Addr::from(BASE + 1 + (start + t.forward.len() as u32) % SPACE);
        t.forward.insert(name.clone(), ip);
        t.reverse.insert(ip, name);
        Ok(ip)
    }
    pub(crate) fn synthesize(&self, raw: &[u8]) -> io::Result<Option<Vec<u8>>> {
        let req = Packet::parse(raw).map_err(|_| bad())?;
        if req.has_flags(PacketFlag::RESPONSE)
            || !req.answers.is_empty()
            || !req.name_servers.is_empty()
        {
            return Err(bad());
        }
        let Some(host) = question(&req) else {
            return Ok(None);
        };
        let q = &req.questions[0];
        let mut reply = Packet::new_reply(req.id());
        reply.set_flags(PacketFlag::RECURSION_AVAILABLE);
        if req.has_flags(PacketFlag::RECURSION_DESIRED) {
            reply.set_flags(PacketFlag::RECURSION_DESIRED)
        }
        reply.questions.push(q.clone());
        if q.qtype == TYPE::A.into() {
            let ip = self.allocate(host)?;
            reply.answers.push(ResourceRecord::new(
                q.qname.clone(),
                CLASS::IN,
                0,
                RData::A(A { address: ip.into() }),
            ));
        } else if ![TYPE::AAAA, TYPE::SVCB, TYPE::HTTPS]
            .iter()
            .any(|t| q.qtype == (*t).into())
        {
            return Ok(None);
        }
        reply.build_bytes_vec().map(Some).map_err(|_| bad())
    }
    // Only observe validated resolver replies. Shared hosting cannot produce a
    // unique routing hint. A collision disables that IP until both TTLs expire.
    pub(crate) fn observe(&self, query: &[u8], reply: &[u8]) {
        let Ok(req) = Packet::parse(query) else {
            return;
        };
        if req.has_flags(PacketFlag::RESPONSE)
            || req.questions.len() != 1
            || req.questions[0].qtype != TYPE::A.into()
        {
            return;
        }
        let Some(host) = question(&req) else { return };
        let Ok((answers, ttl)) = super::answers(reply, &host, 0, req.id()) else {
            return;
        };
        if ttl.is_zero() {
            return;
        }
        let Ok(mut t) = self.0.lock() else { return };
        let now = Instant::now();
        let expiry = now + ttl.min(Duration::from_secs(120));
        if t.observed.len() >= MAX {
            t.observed.retain(|_, (_, end)| *end > now);
        }
        for item in answers {
            let IpAddr::V4(ip) = item.ip() else { continue };
            if reserved(ip.into())
                || ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_multicast()
                || ip.is_unspecified()
            {
                continue;
            }
            if let Some((old, end)) = t.observed.get_mut(&ip) {
                if *end > now && old.as_ref() != Some(&host) {
                    *old = None;
                    *end = (*end).max(expiry);
                } else {
                    *old = Some(host.clone());
                    *end = expiry;
                }
            } else if t.observed.len() < MAX {
                t.observed.insert(ip, (Some(host.clone()), expiry));
            }
        }
    }
    pub(crate) fn observed(&self, ip: IpAddr) -> Option<String> {
        let IpAddr::V4(ip) = ip else { return None };
        let t = self.0.lock().ok()?;
        let (name, end) = t.observed.get(&ip)?;
        if *end <= Instant::now() {
            return None;
        }
        name.clone()
    }
}
