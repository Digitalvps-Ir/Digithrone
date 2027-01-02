//! Windows VLESS carriers supplied by a pinned Rust transport implementation.
//! The application only accepts the restricted outbound shape from its store.
//! Do not pass an untrusted full core configuration to this parser.
use crate::{
    egress::Egress,
    store::{Profile, Result},
};
use serde_json::{Value, json};
use shadowsocks::relay::socks5::Address;
use std::{io, os::windows::io::BorrowedSocket, sync::Arc};
use xray_core_rs::{
    OutboundRouter, TcpOutbound, VlessTcpOutbound, open_vless_tcp_stream_with_resolver_and_dialer,
};
use xray_routing::{Network, Target, TargetAddr};
use xray_transport::{
    BoxedTransportStream, SocketHandle, SocketProtector, SystemDnsResolver, TransportDialer,
};
use zeroize::Zeroizing;
struct CarrierDns(Egress);
#[async_trait::async_trait]
impl xray_transport::DnsResolver for CarrierDns {
    async fn resolve(
        &self,
        domain: &str,
        port: u16,
    ) -> std::result::Result<std::net::SocketAddr, xray_transport::TransportError> {
        if self.0.binding.is_none() && self.0.bootstrap.is_none() {
            return SystemDnsResolver.resolve(domain, port).await;
        }
        self.0
            .resolve(domain, port)
            .await
            .map_err(|source| xray_transport::TransportError::Dns {
                domain: domain.into(),
                port,
                source,
            })?
            .into_iter()
            .next()
            .ok_or_else(|| xray_transport::TransportError::NoResolvedAddress(domain.into(), port))
    }
}
const BAD: &str = "Unsupported VLESS settings. No downgrade.";
fn allowed(doc: &Value, names: &[&str]) -> Result<()> {
    if doc
        .as_object()
        .is_none_or(|o| o.keys().any(|k| !names.contains(&k.as_str())))
    {
        return Err(BAD);
    }
    Ok(())
}
pub struct Advanced(Box<VlessTcpOutbound>);
impl Advanced {
    pub(crate) fn resolved(p: &Profile, ip: std::net::IpAddr) -> Result<Self> {
        Self::parse_with(p, Some(ip))
    }
    pub fn parse(p: &Profile) -> Result<Self> {
        Self::parse_with(p, None)
    }
    fn parse_with(p: &Profile, ip: Option<std::net::IpAddr>) -> Result<Self> {
        let mut d: Value = serde_json::from_str(&p.outbound).map_err(|_| BAD)?;
        allowed(&d, &["protocol", "tag", "settings", "streamSettings"])?;
        if p.protocol != "xrayvless" || d["protocol"] != "vless" {
            return Err(BAD);
        }
        let s = &d["settings"];
        allowed(s, &["address", "id", "port", "flow", "encryption"])?;
        let host = s["address"]
            .as_str()
            .filter(|x| !x.is_empty())
            .ok_or(BAD)?
            .to_string();
        if s["encryption"].as_str() == Some("") {
            d["settings"]["encryption"] = json!("none")
        }
        let t = &mut d["streamSettings"];
        allowed(
            t,
            &[
                "security",
                "network",
                "realitySettings",
                "tlsSettings",
                "wsSettings",
                "xhttpSettings",
            ],
        )?;
        match t["security"].as_str() {
            Some("reality") if t.get("tlsSettings").is_none() => {
                let opts = &t["realitySettings"];
                allowed(
                    opts,
                    &[
                        "serverName",
                        "fingerprint",
                        "password",
                        "publicKey",
                        "shortId",
                        "spiderX",
                    ],
                )?;
                if opts["serverName"].as_str().is_none_or(str::is_empty)
                    || opts.get("password").is_some() == opts.get("publicKey").is_some()
                {
                    return Err(BAD);
                }
            }
            Some("tls") if t.get("realitySettings").is_none() => {
                let opts = &mut t["tlsSettings"];
                allowed(opts, &["serverName", "fingerprint", "alpn"])?;
                if opts["serverName"].as_str().is_none_or(str::is_empty) {
                    opts["serverName"] = json!(host)
                }
            }
            Some("none")
                if t.get("tlsSettings").is_none() && t.get("realitySettings").is_none() => {}
            _ => return Err(BAD),
        }
        match t["network"].as_str() {
            Some("ws") if t.get("xhttpSettings").is_none() => {
                let ws = &t["wsSettings"];
                allowed(ws, &["host", "headers", "path"])?;
                if let Some(h) = ws.get("headers") {
                    allowed(h, &["Host"])?
                }
            }
            Some("xhttp") if t.get("wsSettings").is_none() => {
                allowed(&t["xhttpSettings"], &["path", "host", "mode"])?;
            }
            Some("tcp" | "raw")
                if t.get("wsSettings").is_none() && t.get("xhttpSettings").is_none() => {}
            _ => return Err(BAD),
        }
        if let Some(ip) = ip {
            let authority = t["tlsSettings"]["serverName"]
                .as_str()
                .or_else(|| t["realitySettings"]["serverName"].as_str())
                .unwrap_or(&host)
                .to_owned();
            let field = match t["network"].as_str() {
                Some("ws") => Some("wsSettings"),
                Some("xhttp") => Some("xhttpSettings"),
                _ => None,
            };
            if let Some(key) = field
                && t[key]["host"].as_str().is_none_or(str::is_empty)
                && t[key]["headers"]["Host"].as_str().is_none_or(str::is_empty)
            {
                t[key]["host"] = json!(authority);
            }
            d["settings"]["address"] = json!(ip.to_string());
        }
        let raw = Zeroizing::new(json!({"outbounds":[d]}).to_string());
        let parsed = xray_config::parse_xray_json(&raw)
            .map_err(|_| "Invalid VLESS carrier or encryption")?;
        if parsed
            .diagnostics
            .iter()
            .any(|v| v.severity == xray_config::DiagnosticSeverity::Error)
        {
            return Err(BAD);
        }
        let router = OutboundRouter::new(Arc::new(parsed.config));
        match router
            .select_tcp_outbound()
            .map_err(|_| "VLESS transport cannot be initialized")?
        {
            TcpOutbound::Vless(out) => Ok(Self(out)),
            _ => Err(BAD),
        }
    }
    pub(crate) async fn packets(
        &self,
        remote: &Address,
        egress: &Egress,
        mut channel: crate::datagram::Channel,
    ) -> io::Result<()> {
        use tokio::io::AsyncWriteExt;
        use xray_core_rs::{VlessUdpFraming, open_vless_udp_stream_with_resolver_and_dialer};
        use xray_proxy::vless::{
            encode_xudp_keep_packet, encode_xudp_new_packet, read_xudp_packet,
        };
        let addr = match remote {
            Address::SocketAddress(a) => TargetAddr::Ip(a.ip()),
            Address::DomainNameAddress(name, _) => TargetAddr::Domain(name.clone()),
        };
        let target = Target::new(addr, remote.port(), Network::Udp);
        let protect = egress
            .binding
            .clone()
            .map(|b| Arc::new(b) as Arc<dyn SocketProtector>);
        let dial = TransportDialer::system_with_socket_protector(protect)
            .map_err(|_| io::ErrorKind::Unsupported)?;
        let (stream, framing) = open_vless_udp_stream_with_resolver_and_dialer(
            &self.0,
            &target,
            &CarrierDns(egress.clone()),
            &dial,
        )
        .await
        .map_err(|_| io::ErrorKind::ConnectionRefused)?;
        if framing == VlessUdpFraming::LengthPrefixed {
            return channel.framed(stream).await;
        }
        let (mut rx, mut tx) = tokio::io::split(stream);
        let id = getrandom::u64()
            .map_err(|_| io::ErrorKind::Other)?
            .to_be_bytes();
        let write = async {
            let mut first = true;
            while let Some(bytes) = channel.input.recv().await {
                let frame = if first {
                    first = false;
                    encode_xudp_new_packet(&target, &bytes, id)
                } else {
                    encode_xudp_keep_packet(Some(&target), &bytes)
                }
                .map_err(|_| io::ErrorKind::InvalidInput)?;
                tx.write_all(&frame).await?;
                tx.flush().await?;
            }
            Ok::<(), io::Error>(())
        };
        let read = async {
            loop {
                let packet = read_xudp_packet(&mut rx).await?;
                if packet.source.as_ref().is_none_or(|src| src == &target) {
                    channel.output.send(packet.payload.to_vec()).await?;
                }
            }
        };
        tokio::select! { result=write=>result,result=read=>result }
    }
    pub async fn open(
        &self,
        target: &Address,
        egress: &Egress,
    ) -> io::Result<BoxedTransportStream> {
        let addr = match target {
            Address::SocketAddress(a) => TargetAddr::Ip(a.ip()),
            Address::DomainNameAddress(name, _) => TargetAddr::Domain(name.clone()),
        };
        let target = Target::new(addr, target.port(), Network::Tcp);
        let protect = egress
            .binding
            .clone()
            .map(|b| Arc::new(b) as Arc<dyn SocketProtector>);
        let dial = TransportDialer::system_with_socket_protector(protect)
            .map_err(|_| io::ErrorKind::Unsupported)?;
        open_vless_tcp_stream_with_resolver_and_dialer(
            &self.0,
            &target,
            &CarrierDns(egress.clone()),
            &dial,
        )
        .await
        .map_err(|_| io::ErrorKind::ConnectionRefused.into())
    }
}
impl SocketProtector for crate::uplink::Binding {
    fn protect(&self, socket: SocketHandle) -> io::Result<()> {
        // The dialer retains ownership for this synchronous callback.
        let s = unsafe { BorrowedSocket::borrow_raw(socket.raw() as _) };
        self.bind(&s)
    }
}
