//! Packet layer for a single WireGuard peer. No network adapter or route changes.
//! The caller must use a connected UDP socket for this peer and drive tick().
use crate::{
    policy::wg_targets,
    store::{Profile, Result},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use boringtun::{
    noise::{Tunn, TunnResult},
    x25519::{PublicKey, StaticSecret},
};
use ipnet::IpNet;
use serde_json::Value;
use std::net::IpAddr;
use zeroize::Zeroizing;

pub struct Peer {
    tunnel: Tunn,
    local: Vec<IpAddr>,
    allowed: Vec<IpNet>,
    mtu: usize,
}
#[derive(Default)]
pub struct Packets {
    pub udp: Vec<Vec<u8>>,
    pub inbound: Vec<Vec<u8>>,
}
fn key(v: &Value) -> Result<Zeroizing<[u8; 32]>> {
    let mut bytes = Zeroizing::new([0u8; 32]);
    let n = STANDARD
        .decode_slice(v.as_str().ok_or("Missing key")?, bytes.as_mut())
        .map_err(|_| "Invalid key")?;
    if n != 32 || *bytes == [0; 32] {
        return Err("Invalid key");
    }
    Ok(bytes)
}
fn route(packet: &[u8]) -> Result<(IpAddr, IpAddr)> {
    let invalid = "Invalid inner packet";
    match packet.first().map(|n| n >> 4) {
        Some(4)
            if packet.len() >= 20
                && packet[0] & 15 >= 5
                && (packet[0] & 15) as usize * 4 <= packet.len()
                && u16::from_be_bytes([packet[2], packet[3]]) as usize == packet.len() =>
        {
            let a: [u8; 4] = packet[12..16].try_into().map_err(|_| invalid)?;
            let b: [u8; 4] = packet[16..20].try_into().map_err(|_| invalid)?;
            Ok((a.into(), b.into()))
        }
        Some(6)
            if packet.len() >= 40
                && 40 + u16::from_be_bytes([packet[4], packet[5]]) as usize == packet.len() =>
        {
            let a: [u8; 16] = packet[8..24].try_into().map_err(|_| invalid)?;
            let b: [u8; 16] = packet[24..40].try_into().map_err(|_| invalid)?;
            Ok((a.into(), b.into()))
        }
        _ => Err(invalid),
    }
}
impl Peer {
    pub(crate) fn mtu(&self) -> usize {
        self.mtu
    }
    pub(crate) fn ipv4(&self) -> Option<std::net::Ipv4Addr> {
        self.local.iter().find_map(|ip| {
            if let IpAddr::V4(v) = ip {
                Some(*v)
            } else {
                None
            }
        })
    }
    pub(crate) fn covers(&self, ip: std::net::Ipv4Addr) -> bool {
        !ip.is_unspecified()
            && !ip.is_multicast()
            && !ip.is_broadcast()
            && !ip.is_loopback()
            && !ip.is_link_local()
            && !self.local.contains(&IpAddr::V4(ip))
            && self.allowed.iter().any(|n| n.contains(&IpAddr::V4(ip)))
    }
    pub fn from_profile(p: &Profile) -> Result<Self> {
        if p.protocol != "wireguard" {
            return Err("Not WireGuard");
        }
        let mut doc: Value = serde_json::from_str(&p.outbound).map_err(|_| "Invalid profile")?;
        let result = Self::parse(&doc);
        use zeroize::Zeroize;
        if let Some(Value::String(k)) = doc.get_mut("private_key") {
            k.zeroize()
        }
        if let Some(peers) = doc.get_mut("peers").and_then(Value::as_array_mut) {
            for peer in peers {
                if let Some(Value::String(k)) = peer.get_mut("pre_shared_key") {
                    k.zeroize()
                }
            }
        }
        result
    }
    fn parse(d: &Value) -> Result<Self> {
        if d["type"] != "wireguard"
            || d["peers"].as_array().map(Vec::len) != Some(1)
            || d.get("amnezia_wg").is_some()
        {
            return Err("Requires a standard single peer");
        }
        wg_targets(d)?;
        let p = &d["peers"][0];
        if p.get("reserved").is_some() {
            return Err("Unsupported reserved bytes");
        }
        let sk = StaticSecret::from(*key(&d["private_key"])?);
        let pk = PublicKey::from(*key(&p["public_key"])?);
        if PublicKey::from(&sk) == pk {
            return Err("Self peer");
        }
        let psk = p.get("pre_shared_key").map(key).transpose()?;
        let keep = match p.get("persistent_keepalive_interval") {
            Some(n) => Some(
                u16::try_from(n.as_u64().ok_or("Invalid keepalive")?)
                    .map_err(|_| "Invalid keepalive")?,
            )
            .filter(|n| *n != 0),
            None => None,
        };
        let mtu = match d.get("mtu") {
            Some(n) => n
                .as_u64()
                .filter(|n| (576..=9000).contains(n))
                .ok_or("Invalid MTU")? as usize,
            None => 1420,
        };
        let networks = |v: &Value| {
            v.as_array()
                .ok_or("Missing networks")?
                .iter()
                .map(|x| {
                    x.as_str()
                        .ok_or("Invalid network")?
                        .parse::<IpNet>()
                        .map_err(|_| "Invalid network")
                })
                .collect::<Result<Vec<_>>>()
        };
        let local = networks(&d["address"])?
            .iter()
            .map(IpNet::addr)
            .collect::<Vec<_>>();
        if local.is_empty() {
            return Err("Missing local address");
        }
        let allowed = networks(&p["allowed_ips"])?;
        let idx = getrandom::u32().map_err(|_| "System RNG unavailable")? & 0x00ff_ffff;
        Ok(Self {
            tunnel: Tunn::new(sk, pk, psk.map(|b| *b), keep, idx, None),
            local,
            allowed,
            mtu,
        })
    }
    fn permits(&self, src: IpAddr, dst: IpAddr) -> bool {
        self.local.contains(&src) && self.allowed.iter().any(|n| n.contains(&dst))
    }
    pub fn send(&mut self, packet: &[u8]) -> Result<Packets> {
        let (src, dst) = route(packet)?;
        if packet.len() > self.mtu || !self.permits(src, dst) {
            return Err("Packet outside profile scope");
        }
        let mut buf = vec![0; packet.len() + 256];
        Self::network(self.tunnel.encapsulate(packet, &mut buf))
    }
    fn network(result: TunnResult<'_>) -> Result<Packets> {
        let mut out = Packets::default();
        match result {
            TunnResult::WriteToNetwork(b) => out.udp.push(b.to_vec()),
            TunnResult::Done => (),
            _ => return Err("WireGuard outbound failed"),
        }
        Ok(out)
    }
    pub fn tick(&mut self) -> Result<Packets> {
        let mut buf = vec![0; self.mtu + 256];
        Self::network(self.tunnel.update_timers(&mut buf))
    }
    pub fn receive(&mut self, source: IpAddr, mut datagram: &[u8]) -> Result<Packets> {
        if datagram.is_empty() || datagram.len() > self.mtu + 256 {
            return Err("Invalid datagram size");
        }
        let mut out = Packets::default();
        let mut buf = vec![0; self.mtu + 512];
        // After a handshake BoringTun may emit a keepalive and queued packets.
        for _ in 0..512 {
            match self.tunnel.decapsulate(Some(source), datagram, &mut buf) {
                TunnResult::Done => return Ok(out),
                TunnResult::Err(_) => return Err("Invalid WireGuard datagram"),
                TunnResult::WriteToNetwork(b) => out.udp.push(b.to_vec()),
                TunnResult::WriteToTunnelV4(b, _) | TunnResult::WriteToTunnelV6(b, _) => {
                    let (src, dst) = route(b)?;
                    if b.len() > self.mtu || !self.permits(dst, src) {
                        return Err("Inbound outside profile scope");
                    }
                    out.inbound.push(b.to_vec());
                    return Ok(out);
                }
            }
            datagram = &[];
        }
        Err("WireGuard queue limit")
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    use std::{net::UdpSocket, time::Duration};
    pub(crate) fn make_pair(psk: bool) -> (Peer, Peer) {
        let secret = || {
            let mut a = Zeroizing::new([0; 32]);
            getrandom::fill(a.as_mut()).unwrap();
            StaticSecret::from(*a)
        };
        let a = secret();
        let b = secret();
        let shared = secret();
        let make = |sk: &StaticSecret, pk: &StaticSecret, n: u8| {
            let mut v = json!({"type":"wireguard","address":[format!("10.2.0.{n}/32")],"private_key":STANDARD.encode(sk.as_bytes()),"peers":[{"public_key":STANDARD.encode(PublicKey::from(pk).as_bytes()),"allowed_ips":["10.2.0.0/24"]}]});
            if psk {
                v["peers"][0]["pre_shared_key"] = json!(STANDARD.encode(shared.as_bytes()));
            }
            Peer::parse(&v).unwrap()
        };
        (make(&a, &b, 1), make(&b, &a, 2))
    }
    fn packet(a: u8, b: u8) -> Vec<u8> {
        let mut p = vec![
            0x45, 0, 0, 32, 0, 0, 0, 0, 64, 17, 0, 0, 10, 2, 0, a, 10, 2, 0, b, 0x12, 0x34, 0x12,
            0x35, 0, 12, 0, 0, 1, 2, 3, 4,
        ];
        let sum = p[..20]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|x| u16::from_be_bytes([x[0], x[1]]) as u32)
            .sum::<u32>();
        p[10..12].copy_from_slice(&(!((sum + (sum >> 16)) as u16)).to_be_bytes());
        p
    }
    #[test]
    fn udp_loopback_two_peers() {
        for psk in [false, true] {
            let (mut a, mut b) = make_pair(psk);
            let bind = || UdpSocket::bind("127.0.0.1:0").unwrap();
            let left = bind();
            let right = bind();
            for (s, d) in [(&left, &right), (&right, &left)] {
                s.connect(d.local_addr().unwrap()).unwrap();
                s.set_read_timeout(Some(Duration::from_secs(2))).unwrap()
            }
            let pass = |from: &UdpSocket, to: &UdpSocket, peer: &mut Peer, pkts: Packets| {
                let mut all = Packets::default();
                for datagram in pkts.udp {
                    from.send(&datagram).unwrap();
                    let mut b = [0; 2048];
                    let n = to.recv(&mut b).unwrap();
                    let p = peer
                        .receive(from.local_addr().unwrap().ip(), &b[..n])
                        .unwrap();
                    all.udp.extend(p.udp);
                    all.inbound.extend(p.inbound);
                }
                all
            };
            let r = pass(&left, &right, &mut b, a.send(&packet(1, 2)).unwrap());
            let r = pass(&right, &left, &mut a, r);
            let received = pass(&left, &right, &mut b, r);
            assert_eq!(received.inbound, vec![packet(1, 2)]);
            let received = pass(&right, &left, &mut a, b.send(&packet(2, 1)).unwrap());
            assert_eq!(received.inbound, vec![packet(2, 1)]);
        }
    }
    #[test]
    fn scoped_packets_only() {
        let (mut a, _) = make_pair(false);
        assert!(a.send(&packet(9, 2)).is_err());
        let mut p = packet(1, 2);
        p[16] = 192;
        assert!(a.send(&p).is_err());
        assert!(a.send(&[0x45; 2]).is_err());
    }
}
