//! Explicit, loopback-only mixed listener. No direct fallback or OS proxy changes.
use crate::store::{Profile, Result};
use serde_json::Value;
use shadowsocks::{
    ProxyClientStream,
    config::{ServerConfig, ServerType},
    context::Context,
    crypto::CipherKind,
    relay::socks5::Address,
};
use std::{
    io,
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    task::JoinSet,
    time::timeout,
};

pub fn config(profile: &Profile) -> Result<ServerConfig> {
    if profile.protocol != "shadowsocks" {
        return Err("Local preview supports Shadowsocks AEAD only");
    }
    let bad = "Unsupported Shadowsocks configuration";
    let doc: Value = serde_json::from_str(&profile.outbound).map_err(|_| bad)?;
    if doc["type"] != "shadowsocks"
        || doc.as_object().ok_or(bad)?.keys().any(|k| {
            !matches!(
                k.as_str(),
                "type" | "method" | "password" | "server" | "server_port" | "tag"
            )
        })
    {
        return Err(bad);
    }
    let method = match doc["method"].as_str() {
        Some("chacha20-ietf-poly1305") => CipherKind::CHACHA20_POLY1305,
        Some("aes-128-gcm") => CipherKind::AES_128_GCM,
        Some("aes-256-gcm") => CipherKind::AES_256_GCM,
        _ => return Err(bad),
    };
    let host = doc["server"]
        .as_str()
        .filter(|h| !h.is_empty())
        .ok_or(bad)?;
    let port = u16::try_from(doc["server_port"].as_u64().ok_or(bad)?)
        .ok()
        .filter(|p| *p > 0)
        .ok_or(bad)?;
    let password = doc["password"]
        .as_str()
        .filter(|p| !p.is_empty())
        .ok_or(bad)?;
    ServerConfig::new((host.to_owned(), port), password, method).map_err(|_| bad)
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
async fn request(s: &mut TcpStream) -> io::Result<(Address, bool)> {
    let first = s.read_u8().await?;
    let dest = match first {
        5 => {
            let mut methods = vec![0; s.read_u8().await? as usize];
            s.read_exact(&mut methods).await?;
            if !methods.contains(&0) {
                s.write_all(&[5, 255]).await?;
                return Err(invalid());
            }
            s.write_all(&[5, 0]).await?;
            let mut cmd = [0; 3];
            s.read_exact(&mut cmd).await?;
            if cmd != [5, 1, 0] {
                s.write_all(&[5, 7, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
                return Err(invalid());
            }
            Address::read_from(s).await.map_err(|_| invalid())?
        }
        b'C' => {
            let mut buf = vec![first];
            while !buf.ends_with(b"\r\n\r\n") {
                if buf.len() >= 8192 {
                    return Err(invalid());
                }
                buf.push(s.read_u8().await?);
            }
            let line = std::str::from_utf8(&buf)
                .map_err(|_| invalid())?
                .lines()
                .next()
                .ok_or_else(invalid)?;
            let mut parts = line.split(' ');
            if parts.next() != Some("CONNECT") {
                return Err(invalid());
            }
            let dst = parts.next().ok_or_else(invalid)?;
            if !matches!(parts.next(), Some("HTTP/1.1" | "HTTP/1.0")) || parts.next().is_some() {
                return Err(invalid());
            }
            dst.parse().map_err(|_| invalid())?
        }
        _ => return Err(invalid()),
    };
    if dest.port() == 0 {
        return Err(invalid());
    }
    if let Address::DomainNameAddress(ref d, _) = dest
        && (d.is_empty()
            || d.len() > 253
            || !d
                .bytes()
                .all(|v| v.is_ascii_alphanumeric() || b".-_".contains(&v)))
    {
        return Err(invalid());
    }
    Ok((dest, first == 5))
}
async fn relay(mut client: TcpStream, cfg: Arc<ServerConfig>, ctx: Arc<Context>) -> io::Result<()> {
    let (dst, socks) = timeout(Duration::from_secs(5), request(&mut client)).await??;
    let mut remote = match timeout(
        Duration::from_secs(10),
        ProxyClientStream::connect(ctx, &cfg, dst),
    )
    .await
    {
        Ok(Ok(s)) => s,
        _ => {
            client
                .write_all(if socks {
                    &[5, 5, 0, 1, 0, 0, 0, 0, 0, 0]
                } else {
                    b"HTTP/1.1 502 Bad Gateway\r\n\r\n"
                })
                .await?;
            return Err(io::ErrorKind::ConnectionRefused.into());
        }
    };
    client
        .write_all(if socks {
            &[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]
        } else {
            b"HTTP/1.1 200 Connection Established\r\n\r\n"
        })
        .await?;
    copy_bidirectional(&mut client, &mut remote).await?;
    Ok(())
}
pub struct Listener {
    pub address: SocketAddr,
    stop: oneshot::Sender<()>,
    task: tokio::task::JoinHandle<()>,
}
impl Listener {
    pub async fn bind(cfg: ServerConfig) -> io::Result<Self> {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let address = socket.local_addr()?;
        let (stop, mut cancel) = oneshot::channel();
        let cfg = Arc::new(cfg);
        let ctx = Context::new_shared(ServerType::Local);
        let task = tokio::spawn(async move {
            let mut sessions = JoinSet::new();
            loop {
                tokio::select! {
                    biased;
                    _=&mut cancel=>break,
                    Some(_)=sessions.join_next(),if !sessions.is_empty()=>{},
                    accepted=socket.accept(),if sessions.len()<64=>{
                        match accepted{
                            Ok((s,addr)) if addr.ip().is_loopback()=>{sessions.spawn(relay(s,cfg.clone(),ctx.clone()));},
                            Ok(_)=>(),
                            Err(_)=>break,
                        }
                    }
                }
            }
            drop(socket);
            sessions.shutdown().await;
        });
        Ok(Self {
            address,
            stop,
            task,
        })
    }
    pub async fn shutdown(self) {
        let _ = self.stop.send(());
        let _ = self.task.await;
    }
}
