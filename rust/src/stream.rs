//! VMess AEAD and standard VLESS stream transports. Unsupported features are errors.
#[cfg(test)]
mod transport_tests;
mod websocket;
use crate::store::{Profile, Result};
use futures_util::{SinkExt, StreamExt};
use marmo_net::Endpoint;
use marmo_proto::{vless as vl, vmess as vm};
use serde_json::Value;
use shadowsocks::relay::socks5::Address;
use std::{
    io,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio_rustls::{
    TlsConnector,
    rustls::{ClientConfig, RootCertStore, pki_types::ServerName},
};
use tokio_tungstenite::{
    client_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use zeroize::Zeroizing;
pub(crate) trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}
pub(crate) type Pipe = Box<dyn Stream>;
pub struct Server {
    host: String,
    port: u16,
    uuid: vl::Uuid,
    vmess: bool,
    tls: Option<String>,
    websocket: Option<(String, String)>,
}
const BAD: &str = "Unsupported stream settings";
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn keys(doc: &Value, known: &[&str]) -> Result<()> {
    if doc
        .as_object()
        .is_none_or(|o| o.keys().any(|k| !known.contains(&k.as_str())))
    {
        return Err(BAD);
    }
    Ok(())
}
fn text(v: &Value) -> Result<&str> {
    v.as_str().filter(|s| !s.is_empty()).ok_or(BAD)
}
fn port(v: &Value) -> Result<u16> {
    v.as_u64()
        .and_then(|n| u16::try_from(n).ok())
        .filter(|n| *n != 0)
        .ok_or(BAD)
}
impl Server {
    #[cfg(windows)]
    pub(crate) fn set_address(&mut self, ip: std::net::IpAddr) {
        self.host = ip.to_string()
    }
    pub fn parse(p: &Profile) -> Result<Self> {
        let d: Value = serde_json::from_str(&p.outbound).map_err(|_| BAD)?;
        if p.protocol == "vmess" && d["type"] == "vmess" {
            keys(
                &d,
                &[
                    "type",
                    "server",
                    "server_port",
                    "uuid",
                    "packet_encoding",
                    "security",
                    "alter_id",
                    "tls",
                    "transport",
                    "tag",
                ],
            )?;
            if !matches!(d["security"].as_str(), None | Some("auto" | "aes-128-gcm"))
                || d.get("alter_id").is_some_and(|v| v != 0)
            {
                return Err(BAD);
            }
            let host = text(&d["server"])?;
            let tls = if let Some(opts) = d.get("tls") {
                keys(opts, &["enabled", "server_name", "insecure"])?;
                if opts.get("insecure").is_some_and(|v| v != false) {
                    return Err(BAD);
                }
                match opts["enabled"].as_bool() {
                    Some(true) => {
                        let name = opts
                            .get("server_name")
                            .map(text)
                            .transpose()?
                            .unwrap_or(host);
                        ServerName::try_from(name).map_err(|_| BAD)?;
                        Some(name.to_string())
                    }
                    Some(false) if opts.get("server_name").is_none() => None,
                    _ => return Err(BAD),
                }
            } else {
                None
            };
            let websocket = if let Some(t) = d.get("transport") {
                keys(t, &["type", "path", "headers"])?;
                if t["type"] != "ws" {
                    return Err(BAD);
                }
                if let Some(headers) = t.get("headers") {
                    keys(headers, &["Host"])?;
                }
                let name = t["headers"]
                    .get("Host")
                    .map(text)
                    .transpose()?
                    .or(tls.as_deref())
                    .unwrap_or(host);
                let path = t.get("path").map(text).transpose()?.unwrap_or("/");
                if name.contains(['/', '@', '#', '?'])
                    || name.chars().any(char::is_whitespace)
                    || !path.starts_with('/')
                    || path.contains('#')
                    || path.chars().any(char::is_whitespace)
                    || path.split(['?', '&']).skip(1).any(|s| s.starts_with("ed="))
                {
                    return Err(BAD);
                }
                format!("ws://{name}{path}")
                    .into_client_request()
                    .map_err(|_| BAD)?;
                Some((name.into(), path.into()))
            } else {
                None
            };
            return Ok(Self {
                host: host.into(),
                port: port(&d["server_port"])?,
                uuid: vl::Uuid::parse(text(&d["uuid"])?).map_err(|_| BAD)?,
                vmess: true,
                tls,
                websocket,
            });
        }
        if p.protocol != "xrayvless" || d["protocol"] != "vless" {
            return Err(BAD);
        }
        keys(&d, &["protocol", "settings", "streamSettings", "tag"])?;
        let s = &d["settings"];
        let t = &d["streamSettings"];
        if s.get("encryption").is_some_and(|v| v != "none" && v != "") {
            return Err("VLESS encryption unsupported. No downgrade.");
        }
        if t["security"] == "reality" || t["network"] == "xhttp" {
            return Err("REALITY / XHTTP unavailable. No downgrade.");
        }
        keys(s, &["address", "port", "id", "encryption", "flow"])?;
        if s.get("flow").is_some_and(|v| v != "") {
            return Err("Unsupported VLESS flow");
        }
        keys(t, &["network", "security", "tlsSettings", "wsSettings"])?;
        let host = text(&s["address"])?;
        let tls = match t["security"].as_str() {
            Some("tls") => {
                let opts = &t["tlsSettings"];
                if opts.get("fingerprint").is_some_and(|v| v != "") {
                    return Err("TLS fingerprint unsupported");
                }
                keys(opts, &["serverName", "fingerprint"])?;
                Some(
                    opts["serverName"]
                        .as_str()
                        .filter(|v| !v.is_empty())
                        .unwrap_or(host)
                        .to_owned(),
                )
            }
            Some("none") if t.get("tlsSettings").is_none() => None,
            _ => return Err(BAD),
        };
        let websocket = match t["network"].as_str() {
            Some("ws") => {
                let opts = &t["wsSettings"];
                keys(opts, &["path", "headers", "host"])?;
                let path = opts["path"].as_str().unwrap_or("/");
                if !path.starts_with('/') || path.contains("?ed=") {
                    return Err(BAD);
                }
                if let Some(h) = opts.get("headers") {
                    keys(h, &["Host"])?;
                }
                let name = opts["host"]
                    .as_str()
                    .or(opts["headers"]["Host"].as_str())
                    .or(tls.as_deref())
                    .unwrap_or(host);
                if name.is_empty() || name.contains(['/', '@', '#', '?']) {
                    return Err(BAD);
                }
                Some((name.into(), path.into()))
            }
            Some("tcp" | "raw") if t.get("wsSettings").is_none() => None,
            _ => return Err(BAD),
        };
        Ok(Self {
            host: host.to_owned(),
            port: port(&s["port"])?,
            uuid: vl::Uuid::parse(text(&s["id"])?).map_err(|_| BAD)?,
            vmess: false,
            tls,
            websocket,
        })
    }
    pub async fn open(
        &self,
        target: &Address,
        egress: &crate::egress::Egress,
    ) -> io::Result<Session> {
        self.session(target, egress, false).await
    }
    pub(crate) async fn session(
        &self,
        target: &Address,
        egress: &crate::egress::Egress,
        udp: bool,
    ) -> io::Result<Session> {
        let target: Endpoint = target.to_string().parse().map_err(|_| invalid())?;
        let sock = egress.tcp(&self.host, self.port).await?;
        sock.set_nodelay(true)?;
        let mut pipe: Pipe = if let Some(name) = &self.tls {
            let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            // Only ring is enabled. No alternate provider is linked.
            #[allow(deprecated)]
            let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
            let mut tls = ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map_err(|_| invalid())?
                .with_root_certificates(roots)
                .with_no_client_auth();
            if self.websocket.is_some() {
                tls.alpn_protocols = vec![b"http/1.1".to_vec()];
            }
            Box::new(
                TlsConnector::from(Arc::new(tls))
                    .connect(
                        ServerName::try_from(name.clone()).map_err(|_| invalid())?,
                        sock,
                    )
                    .await?,
            )
        } else {
            Box::new(sock)
        };
        if self.vmess {
            if let Some((host, path)) = &self.websocket {
                let scheme = if self.tls.is_some() { "wss" } else { "ws" };
                let request = format!("{scheme}://{host}{path}")
                    .into_client_request()
                    .map_err(|_| invalid())?;
                let (ws, _) = client_async(request, pipe).await.map_err(|_| invalid())?;
                pipe = Box::new(websocket::Binary::new(ws));
            }
            let key = vm::CmdKey::derive(&self.uuid);
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| invalid())?
                .as_secs();
            let secrets = vm::RequestSecrets {
                body_iv: random()?,
                body_key: random()?,
                response_auth: random::<1>()?[0],
                auth_rand: random()?,
                connection_nonce: random()?,
            };
            let pad = random::<16>()?;
            let spec = vm::RequestSpec {
                target: &target,
                command: if udp {
                    vm::COMMAND_UDP
                } else {
                    vm::COMMAND_TCP
                },
                security: vm::Security::Aes128Gcm,
                timestamp: now,
                padding: &pad[1..=usize::from(pad[0] & 15)],
                secrets: &secrets,
            };
            let mut header = Zeroizing::new([0; vm::REQUEST_HEADER_MAX]);
            let n = vm::encode_request(&key, &spec, &mut header[..]).map_err(|_| invalid())?;
            let vm::RequestProgress::Complete(req) = vm::request_progress(&header[..n], &key, now)
            else {
                return Err(invalid());
            };
            pipe.write_all(&header[..n]).await?;
            pipe.flush().await?;
            return Ok(Session(Kind::Vm(pipe, Box::new(req))));
        }
        let mut header = Zeroizing::new([0; vl::REQUEST_HEADER_MAX]);
        let n = vl::encode_request(
            &self.uuid,
            &target,
            if udp {
                vl::COMMAND_UDP
            } else {
                vl::COMMAND_TCP
            },
            &mut header[..],
        )
        .map_err(|_| invalid())?;
        if let Some((host, path)) = &self.websocket {
            let scheme = if self.tls.is_some() { "wss" } else { "ws" };
            let req = format!("{scheme}://{host}{path}")
                .into_client_request()
                .map_err(|_| invalid())?;
            let (mut ws, _) = client_async(req, pipe).await.map_err(|_| invalid())?;
            ws.send(Message::Binary(header[..n].to_vec().into()))
                .await
                .map_err(|_| invalid())?;
            Ok(Session(Kind::Ws(Box::new(ws))))
        } else {
            pipe.write_all(&header[..n]).await?;
            Ok(Session(Kind::Plain(pipe)))
        }
    }
}
fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut b = [0; N];
    getrandom::fill(&mut b).map_err(|_| invalid())?;
    Ok(b)
}
enum Kind {
    Vm(Pipe, Box<vm::Request>),
    Plain(Pipe),
    Ws(Box<tokio_tungstenite::WebSocketStream<Pipe>>),
}
pub struct Session(Kind);
impl Session {
    pub async fn relay<T: AsyncRead + AsyncWrite + Unpin + Send>(
        self,
        client: &mut T,
        prefix: Vec<u8>,
    ) -> io::Result<()> {
        self.pump(client, prefix, false).await
    }
    pub(crate) async fn packets(self, client: &mut tokio::io::DuplexStream) -> io::Result<()> {
        self.pump(client, Vec::new(), true).await
    }
    async fn pump<T: AsyncRead + AsyncWrite + Unpin + Send>(
        self,
        client: &mut T,
        prefix: Vec<u8>,
        udp: bool,
    ) -> io::Result<()> {
        let (cr, mut cw) = tokio::io::split(client);
        let mut cr = std::io::Cursor::new(prefix).chain(cr);
        match self.0 {
            Kind::Plain(pipe) => {
                let (mut rx, mut tx) = tokio::io::split(pipe);
                tokio::try_join!(
                    async {
                        tokio::io::copy(&mut cr, &mut tx).await?;
                        tx.shutdown().await
                    },
                    async {
                        let mut head = [0; 2];
                        rx.read_exact(&mut head).await?;
                        let n = vl::response_addons(&head).map_err(|_| invalid())?;
                        rx.read_exact(&mut [0u8; 255][..n]).await?;
                        tokio::io::copy(&mut rx, &mut cw).await?;
                        cw.shutdown().await
                    }
                )?;
            }
            Kind::Ws(ws) => {
                let (mut tx, mut rx) = ws.split();
                let mut data = [0; 16384];
                let mut prefix = vec![];
                let mut received = false;
                loop {
                    tokio::select! {
                        n=cr.read(&mut data)=>{let n=n?;if n==0{let _=tx.close().await;break}
                            tx.send(Message::Binary(data[..n].to_vec().into())).await.map_err(|_|invalid())?;}
                        msg=rx.next()=>match msg{
                            Some(Ok(Message::Binary(bytes)))=>{
                                if received{cw.write_all(&bytes).await?}else{
                                    prefix.extend_from_slice(&bytes);
                                    if prefix.len()<2{continue}
                                    let size=2+vl::response_addons(&prefix[..2]).map_err(|_|invalid())?;
                                    if prefix.len()>=size{cw.write_all(&prefix[size..]).await?;received=true;prefix.clear()}
                                }
                            }
                            Some(Ok(Message::Ping(_)))=>tx.flush().await.map_err(|_|invalid())?,
                            Some(Ok(Message::Pong(_)))=>(),
                            Some(Ok(Message::Close(_)))|None=>break,
                            _=>return Err(invalid())
                        }
                    }
                }
            }
            Kind::Vm(pipe, req) => {
                let (mut rx, mut tx) = tokio::io::split(pipe);
                let mut enc = vm::ChunkEncoder::new(
                    req.security,
                    &req.body_key,
                    &req.body_iv,
                    req.option,
                    random()?,
                );
                let (key, iv) = vm::response_keys(&req.body_key, &req.body_iv);
                let mut dec = vm::ChunkDecoder::new(req.security, &key, &iv, req.option);
                let upload = async {
                    let mut bytes = [0; vm::CHUNK_PLAINTEXT_MAX];
                    let mut wire = Vec::new();
                    loop {
                        let n = if udp {
                            let size = cr.read_u16().await? as usize;
                            if size == 0 || size > bytes.len() {
                                return Err(invalid());
                            }
                            cr.read_exact(&mut bytes[..size]).await?;
                            size
                        } else {
                            cr.read(&mut bytes).await?
                        };
                        wire.clear();
                        enc.encode(&bytes[..n], &mut wire).map_err(|_| invalid())?;
                        tx.write_all(&wire).await?;
                        tx.flush().await?;
                        if n == 0 {
                            return tx.shutdown().await;
                        }
                    }
                };
                let download = async {
                    let mut buf = vec![];
                    let mut ready = false;
                    loop {
                        let needed = if ready {
                            match dec.progress(&buf).map_err(|_| invalid())? {
                                vm::ChunkProgress::Complete { data, consumed } => {
                                    if consumed != buf.len() {
                                        return Err(invalid());
                                    }
                                    if data.is_empty() {
                                        return cw.shutdown().await;
                                    }
                                    if udp {
                                        cw.write_u16(
                                            u16::try_from(data.len()).map_err(|_| invalid())?,
                                        )
                                        .await?;
                                    }
                                    cw.write_all(&data).await?;
                                    buf.clear();
                                    continue;
                                }
                                vm::ChunkProgress::NeedMore { needed } => needed,
                            }
                        } else {
                            match vm::response_progress(&buf, &req) {
                                vm::ResponseProgress::Complete { consumed }
                                    if consumed == buf.len() =>
                                {
                                    ready = true;
                                    buf.clear();
                                    continue;
                                }
                                vm::ResponseProgress::NeedMore { needed } => needed,
                                _ => return Err(invalid()),
                            }
                        };
                        let len = buf.len();
                        if needed <= len || needed > vm::CHUNK_WIRE_MAX {
                            return Err(invalid());
                        }
                        buf.resize(needed, 0);
                        rx.read_exact(&mut buf[len..]).await?;
                    }
                };
                tokio::try_join!(upload, download)?;
            }
        }
        Ok(())
    }
}
