//! A multiplexed QUIC client belongs to one Listener, never to the global profile.
use super::*;
use xray_routing::{Network, Target, TargetAddr};
use xray_transport::{
    TlsClientConfig,
    hysteria::{HysteriaClient, HysteriaConfig},
};
pub(super) type Pool = tokio::sync::Mutex<Option<HysteriaClient>>;
fn target(a: &Address, network: Network) -> Target {
    let addr = match a {
        Address::SocketAddress(s) => TargetAddr::Ip(s.ip()),
        Address::DomainNameAddress(name, _) => TargetAddr::Domain(name.clone()),
    };
    Target::new(addr, a.port(), network)
}
impl Gateway {
    async fn quic(&self, link: &Egress) -> io::Result<HysteriaClient> {
        let mut slot = self.quic_pool.lock().await;
        if let Some(client) = slot.as_ref().filter(|c| c.takes_new_flows()) {
            return Ok(client.clone());
        }
        let peer = link
            .resolve(&self.host, self.port)
            .await?
            .into_iter()
            .find(SocketAddr::is_ipv4)
            .ok_or_else(bad)?;
        let tls = TlsClientConfig {
            server_name: self.tls.clone().ok_or_else(bad)?,
            allow_insecure: false,
            pinned_peer_cert_sha256: self.quic_pin.into_iter().collect(),
            verify_peer_cert_by_name: Vec::new(),
            alpn: vec!["h3".into()],
            fingerprint: None,
        };
        let mut connector = xray_transport::TlsConnector::system().map_err(|_| bad())?;
        if let Some(nic) = link.binding.clone() {
            connector = connector.with_socket_protector(Arc::new(nic));
        }
        let config = HysteriaConfig::new(peer, tls, self.pass.to_string());
        let client = HysteriaClient::connect(config, &connector)
            .await
            .map_err(|_| io::ErrorKind::ConnectionRefused)?;
        *slot = Some(client.clone());
        Ok(client)
    }
    pub(super) async fn hy_tcp(&self, dest: &Address, link: &Egress) -> io::Result<Pipe> {
        let s = self
            .quic(link)
            .await?
            .open_tcp(&target(dest, Network::Tcp))
            .await
            .map_err(|_| bad())?;
        Ok(Box::new(s))
    }
    pub(super) async fn hy_udp(
        &self,
        dest: &Address,
        link: &Egress,
        mut channel: Channel,
    ) -> io::Result<()> {
        let client = timeout(Duration::from_secs(12), self.quic(link)).await??;
        if !client.udp_enabled() {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let flow = client.open_udp().map_err(|_| bad())?;
        let remote = target(dest, Network::Udp);
        loop {
            tokio::select! {
                data=channel.input.recv()=>{
                    let Some(data)=data else{return Ok(())};
                    flow.send(&remote,&data).await.map_err(|_|bad())?;
                }
                received=flow.recv()=>{
                    let reply=received.map_err(|_|bad())?;
                    if reply.source==remote || (matches!(&remote.addr,TargetAddr::Domain(_)) &&
                       matches!(reply.source.addr,TargetAddr::Ip(_)) && remote.port==reply.source.port && reply.source.network==Network::Udp) {
                        channel.output.send(reply.payload).await?;
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_only_verified_single_port_hysteria() {
        let p = crate::import::profiles(
            "hy2://sample%3Akey@127.0.0.1:443/?sni=server.example&insecure=0#office",
            "test",
        )
        .unwrap()
        .remove(0);
        let g = Gateway::parse(&p).unwrap();
        assert_eq!(g.tls.as_deref(), Some("server.example"));
        assert_eq!(g.pass.as_str(), "sample:key");
        assert!(g.quic_pool.try_lock().unwrap().is_none());
        for v in [
            "hy2://x@h:443?insecure=1",
            "hy2://x@h:443?pinSHA256=abcd",
            "hy2://x@h:443?obfs=salamander",
            "hy2://h:443",
            "hysteria2://x@h:1-80",
            "chain://hy2://x@host:443|http://proxy:80",
        ] {
            assert!(crate::import::profiles(v, "test").is_err())
        }
    }
}
