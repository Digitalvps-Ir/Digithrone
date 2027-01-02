//! Public fields only. Credentials and transport options stay in the original document.
use crate::{
    store::{Profile, Result},
    transport,
};
use serde_json::{Value, json};
use zeroize::Zeroizing;
const BAD: &str = "ساختار این پروفایل برای ویرایش پشتیبانی نمی‌شود";
const HOST: &str = "نام میزبان یا نشانی IP معتبر وارد کنید";
pub struct Fields {
    pub name: String,
    pub host: String,
    pub port: u16,
}
pub fn local(id: i64) -> bool {
    id < 0 && id > -(1_i64 << 48)
}
fn keys(protocol: &str) -> Result<(&'static str, &'static str)> {
    match protocol {
        "wireguard" => Ok(("/peers/0/address", "/peers/0/port")),
        "xrayvless" => Ok(("/settings/address", "/settings/port")),
        "vmess" | "shadowsocks" | "socks" | "http" | "https" | "trojan" | "chain" | "hysteria2" => {
            Ok(("/server", "/server_port"))
        }
        _ => Err(BAD),
    }
}
pub fn read(p: &Profile) -> Result<Fields> {
    let v: Value = serde_json::from_str(&p.outbound).map_err(|_| BAD)?;
    let (h, n) = keys(&p.protocol)?;
    if p.protocol == "wireguard" && v["peers"].as_array().is_none_or(|a| a.len() != 1) {
        return Err(BAD);
    }
    let port = v
        .pointer(n)
        .and_then(Value::as_u64)
        .and_then(|v| u16::try_from(v).ok())
        .filter(|n| *n > 0)
        .ok_or(BAD)?;
    Ok(Fields {
        name: p.name.clone(),
        host: v.pointer(h).and_then(Value::as_str).ok_or(BAD)?.to_owned(),
        port,
    })
}
pub(crate) fn valid_host(input: &str) -> Result<String> {
    let s = input.trim();
    if let Ok(ip) = s.parse::<std::net::IpAddr>() {
        return Ok(ip.to_string());
    }
    if s.is_empty()
        || s.len() > 253
        || !s.is_ascii()
        || s.split('.')
            .all(|label| label.bytes().all(|b| b.is_ascii_digit()))
        || s.split('.').any(|l| {
            l.is_empty()
                || l.len() > 63
                || l.starts_with('-')
                || l.ends_with('-')
                || !l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(HOST);
    }
    match url::Host::parse(s) {
        Ok(url::Host::Domain(domain)) => Ok(domain),
        _ => Err(HOST),
    }
}
pub fn apply(p: &Profile, f: &Fields) -> Result<Profile> {
    let old = read(p)?;
    let name = f.name.trim();
    if name.is_empty()
        || name.encode_utf16().count() > 128
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return Err("نام پروفایل باید بین ۱ تا ۱۲۸ نویسه باشد");
    }
    let host = valid_host(&f.host)?;
    if f.port == 0 {
        return Err("پورت باید بین ۱ و ۶۵۵۳۵ باشد");
    }
    let mut outbound = p.outbound.clone();
    if host != old.host || f.port != old.port {
        let mut v: Value = serde_json::from_str(&p.outbound).map_err(|_| BAD)?;
        if v.get("digithrone_gateway").is_some() {
            return Err("نشانی این پروفایل به دروازهٔ شبکه وابسته است");
        }
        let (h, n) = keys(&p.protocol)?;
        *v.pointer_mut(h).ok_or(BAD)? = json!(host);
        *v.pointer_mut(n).ok_or(BAD)? = json!(f.port);
        outbound = Zeroizing::new(v.to_string());
    } else if !local(p.id) {
        return Err("برای ساخت نسخهٔ محلی، نشانی یا پورت را تغییر دهید");
    }
    let edited = Profile {
        id: p.id,
        group: 0,
        protocol: p.protocol.clone(),
        name: name.into(),
        country: String::new(),
        outbound,
    };
    transport::config(&edited)?;
    Ok(edited)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoint_rules() {
        for value in [
            "https://example.org",
            "host:443",
            "a b",
            "a..b",
            "127.1",
            "0x7f000001",
            "127.0.0.999",
            "user@a",
            "-a.example",
            "a/",
            "a#b",
            "foo\nbar",
        ] {
            assert!(valid_host(value).is_err(), "{value}");
        }
        for value in ["127.0.0.1", "example.org", "::1", "localhost"] {
            assert_eq!(valid_host(value).unwrap(), value)
        }
        assert!(!local(0) && local(-1) && !local(-(1_i64 << 48)));
    }
    #[test]
    fn edit_preserves_tls_and_transport() {
        let p=Profile{id:2,group:9,name:"Base".into(),country:"".into(),protocol:"xrayvless".into(),
            outbound:Zeroizing::new(json!({"protocol":"vless","settings":{"id":"11111111-2222-4333-8444-555555555555","address":"localhost","port":443,"encryption":"none","flow":""},"streamSettings":{"network":"tcp","security":"tls","tlsSettings":{"serverName":"example.org"}}}).to_string())};
        let mut f = read(&p).unwrap();
        assert!(apply(&p, &f).is_err());
        f.host = "127.0.0.1".into();
        f.port = 8443;
        let other = apply(&p, &f).unwrap();
        assert_eq!(other.endpoint().unwrap(), f.host);
        assert!(other.outbound.contains("example.org"));
        assert_eq!(read(&p).unwrap().port, 443);
        f.name = "\u{202e}bad".into();
        assert!(apply(&p, &f).is_err());
    }
}
