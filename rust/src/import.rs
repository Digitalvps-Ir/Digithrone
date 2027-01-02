//! Offline import. No config-provided commands, scripts, DNS or URLs are executed.
use crate::store::{Profile, Result};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD},
};
use serde_json::{Value, json};
use shadowsocks::config::ServerConfig;
use std::collections::BTreeMap;
use zeroize::Zeroizing;
const BAD: &str = "Invalid or unsupported import";
fn number(v: &str) -> Result<u16> {
    v.parse::<u16>().ok().filter(|x| *x != 0).ok_or(BAD)
}
fn wg(body: &str) -> Result<Value> {
    let mut fields = BTreeMap::new();
    let mut section = "";
    for line in body.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line == "[Interface]" && section.is_empty() {
            section = "local";
            continue;
        }
        if line == "[Peer]" && section == "local" {
            section = "peer";
            continue;
        }
        let (key, value) = line.split_once('=').ok_or(BAD)?;
        let key = key.trim();
        let value = value.trim();
        if !matches!(
            (section, key),
            (
                "local",
                "PrivateKey" | "Address" | "DNS" | "ListenPort" | "MTU"
            ) | (
                "peer",
                "PublicKey" | "PresharedKey" | "Endpoint" | "AllowedIPs" | "PersistentKeepalive"
            )
        ) || value.is_empty()
            || fields.insert(key, value).is_some()
        {
            return Err(BAD);
        }
    }
    let get = |key: &str| fields.get(key).copied().ok_or(BAD);
    let list = |line: &str| {
        line.split(',')
            .map(|s| s.trim().to_owned())
            .collect::<Vec<_>>()
    };
    let (host, port) = get("Endpoint")?.rsplit_once(':').ok_or(BAD)?;
    if host.contains(':')
        || host.is_empty()
        || host.chars().any(|c| c.is_whitespace() || "/@".contains(c))
    {
        return Err(BAD);
    }
    let mut peer = json!({"public_key":get("PublicKey")?,"address":host,"port":number(port)?,"allowed_ips":list(get("AllowedIPs")?)});
    if let Some(k) = fields.get("PresharedKey") {
        peer["pre_shared_key"] = json!(k)
    }
    if let Some(t) = fields.get("PersistentKeepalive") {
        peer["persistent_keepalive_interval"] = json!(t.parse::<u16>().map_err(|_| BAD)?)
    }
    let mut d = json!({"type":"wireguard","private_key":get("PrivateKey")?,"address":list(get("Address")?),"peers":[peer]});
    if let Some(v) = fields.get("DNS") {
        let servers = list(v);
        if servers
            .iter()
            .any(|s| s.parse::<std::net::IpAddr>().is_err())
        {
            return Err(BAD);
        }
        d["digithrone_dns"] = json!(servers)
    }
    if let Some(v) = fields.get("ListenPort") {
        d["listen_port"] = json!(number(v)?)
    }
    if let Some(v) = fields.get("MTU") {
        d["mtu"] = json!(number(v)?)
    }
    Ok(d)
}
fn unescape(raw: &str) -> Result<String> {
    let mut buf = Vec::new();
    let mut iter = raw.bytes();
    while let Some(c) = iter.next() {
        if c == b'%' {
            let mut hex = || {
                iter.next()
                    .and_then(|b| (b as char).to_digit(16))
                    .ok_or(BAD)
            };
            buf.push((hex()? * 16 + hex()?) as u8)
        } else {
            buf.push(c)
        }
    }
    let text = String::from_utf8(buf).map_err(|_| BAD)?;
    if text.chars().any(char::is_control) {
        return Err(BAD);
    }
    Ok(text)
}
fn wireguard_link(input: &str, default: &str) -> Result<(String, String, Value)> {
    let u = url::Url::parse(input).map_err(|_| BAD)?;
    if u.password().is_some() || u.username().is_empty() || !matches!(u.path(), "" | "/") {
        return Err(BAD);
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut body = Zeroizing::new(format!(
        "[Interface]\nPrivateKey={}\n",
        unescape(u.username())?
    ));
    let mut peer = Zeroizing::new(format!(
        "[Peer]\nEndpoint={}:{}\n",
        u.host_str().ok_or(BAD)?,
        u.port().ok_or(BAD)?
    ));
    for field in u.query().ok_or(BAD)?.split('&') {
        let (key, v) = field.split_once('=').ok_or(BAD)?;
        let value = Zeroizing::new(unescape(v)?);
        if value.contains(['#', ';']) {
            return Err(BAD);
        }
        let (out, k) = match key.to_ascii_lowercase().replace('_', "").as_str() {
            "address" => (&mut body, "Address"),
            "dns" => (&mut body, "DNS"),
            "mtu" => (&mut body, "MTU"),
            "listenport" => (&mut body, "ListenPort"),
            "publickey" => (&mut peer, "PublicKey"),
            "allowedips" => (&mut peer, "AllowedIPs"),
            "presharedkey" => (&mut peer, "PresharedKey"),
            "persistentkeepalive" | "persistentkeepaliveinterval" => {
                (&mut peer, "PersistentKeepalive")
            }
            _ => return Err(BAD),
        };
        if !seen.insert(k) {
            return Err(BAD);
        }
        out.push_str(k);
        out.push('=');
        out.push_str(&value);
        out.push('\n')
    }
    body.push_str(&peer);
    Ok((
        u.fragment()
            .map(unescape)
            .transpose()?
            .unwrap_or_else(|| default.into()),
        "wireguard".into(),
        wg(&body)?,
    ))
}
/// Keep unqualified web URLs in the subscription UI. Explicit proxy schemes
/// let the user import an unauthenticated HTTPS proxy even on port 443.
pub fn http_proxy_link(link: &str) -> bool {
    let Some((scheme, body)) = link.split_once("://") else {
        return false;
    };
    if matches!(scheme, "httpproxy" | "httpsproxy") {
        return true;
    }
    if !matches!(scheme, "http" | "https") {
        return false;
    }
    let authority = body
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_end_matches('/');
    (!authority.contains('/') && authority.contains('@'))
        || (scheme == "http" && !authority.contains('/') && authority.contains(':'))
}
fn proxy_link(input: &str, default: &str) -> Result<(String, String, Value)> {
    let (scheme, body) = input.split_once("://").ok_or(BAD)?;
    let (kind, secure) = match scheme {
        "socks5" | "socks" => ("socks", false),
        "http" | "httpproxy" => ("http", false),
        "https" | "httpsproxy" => ("https", true),
        "hysteria2" | "hy2" => ("hysteria2", true),
        "trojan" => ("trojan", true),
        _ => return Err(BAD),
    };
    let (body, name) = match body.split_once('#') {
        Some((b, n)) if !n.is_empty() => (b, unescape(n)?),
        Some((b, _)) => (b, default.into()),
        None => (body, default.into()),
    };
    let (body, query) = body.split_once('?').unwrap_or((body, ""));
    let (auth, server) = match body.rsplit_once('@') {
        Some((user, server)) if !user.is_empty() && !user.contains('@') => (Some(user), server),
        Some(_) => return Err(BAD),
        None => (None, body),
    };
    let (host, port) = server
        .strip_suffix('/')
        .unwrap_or(server)
        .rsplit_once(':')
        .ok_or(BAD)?;
    if host.trim() != host || !port.bytes().all(|c| c.is_ascii_digit()) {
        return Err(BAD);
    }
    let host = crate::profile_edit::valid_host(
        host.strip_prefix('[')
            .and_then(|h| h.strip_suffix(']'))
            .unwrap_or(host),
    )
    .map_err(|_| BAD)?;
    let mut doc = json!({"type":if kind=="https"{"http"}else{kind},"server":host,"server_port":number(port)?});
    if matches!(kind, "trojan" | "hysteria2") {
        doc["password"] = json!(unescape(auth.ok_or(BAD)?)?);
    } else if let Some(raw) = auth {
        let (user, pass) = if let Some((u, p)) = raw.split_once(':') {
            (unescape(u)?, unescape(p)?)
        } else {
            let value = Zeroizing::new(unescape(raw)?);
            let bytes = Zeroizing::new(
                [STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD]
                    .iter()
                    .find_map(|e| e.decode(value.as_bytes()).ok())
                    .ok_or(BAD)?,
            );
            let (u, p) = std::str::from_utf8(&bytes)
                .map_err(|_| BAD)?
                .split_once(':')
                .ok_or(BAD)?;
            (u.to_owned(), p.to_owned())
        };
        if user.is_empty() || pass.is_empty() {
            return Err(BAD);
        }
        doc["username"] = json!(user);
        doc["password"] = json!(pass);
    }
    let mut options = BTreeMap::new();
    if !query.is_empty() {
        for raw in query.split('&') {
            let (k, v) = raw.split_once('=').ok_or(BAD)?;
            let v = unescape(v)?;
            if options.insert(k, v).is_some() {
                return Err(BAD);
            }
        }
    }
    let mut sni = host;
    for (key, value) in options {
        match (key, value.as_str()) {
            ("type", "tcp") | ("headerType", "none") if kind != "hysteria2" => (),
            ("alpn", "h3") if kind == "hysteria2" => (),
            ("pinSHA256", raw) if kind == "hysteria2" => {
                let pin = raw.replace(':', "");
                if pin.len() != 64
                    || !pin.bytes().all(|v| v.is_ascii_hexdigit())
                    || (raw.len() != 64
                        && (raw.len() != 95 || raw.split(':').any(|b| b.len() != 2)))
                {
                    return Err(BAD);
                }
                doc["pin_sha256"] = json!(pin)
            }
            ("security", "tls") | ("allowInsecure" | "insecure", "0" | "false") if secure => (),
            ("sni", value) if secure => {
                sni = crate::profile_edit::valid_host(value).map_err(|_| BAD)?
            }
            _ => return Err(BAD),
        }
    }
    if secure {
        doc["tls"] = json!({"enabled":true,"server_name":sni});
    }
    Ok((name, kind.into(), doc))
}
fn parse(input: &str, default: &str) -> Result<(String, String, Value)> {
    if let Some(pair) = input.strip_prefix("chain://") {
        // Explicit two-hop TCP chain. A third hop, an empty component or unsupported option fails the entire import.
        let (first, second) = pair
            .split_once('|')
            .filter(|(_, s)| !s.contains('|'))
            .ok_or(BAD)?;
        let (_, entry, mut doc) = proxy_link(first, default)?;
        let (name, exit, last) = proxy_link(second, default)?;
        doc["entry_protocol"] = json!(entry);
        doc["exit_protocol"] = json!(exit);
        doc["exit"] = last;
        return Ok((name, "chain".into(), doc));
    }
    if input.contains("[Interface]") {
        return Ok((default.into(), "wireguard".into(), wg(input)?));
    }
    if input.starts_with("wg://") || input.starts_with("wireguard://") {
        return wireguard_link(input, default);
    }
    if input.split_once("://").is_some_and(|(scheme, _)| {
        matches!(
            scheme,
            "socks"
                | "socks5"
                | "http"
                | "https"
                | "httpproxy"
                | "httpsproxy"
                | "trojan"
                | "hy2"
                | "hysteria2"
        )
    }) {
        return proxy_link(input, default);
    }
    if input.starts_with("ss://") {
        let cfg = ServerConfig::from_url(input).map_err(|_| BAD)?;
        if cfg.plugin().is_some() {
            return Err(BAD);
        }
        return Ok((
            cfg.remarks().unwrap_or(default).to_owned(),
            "shadowsocks".into(),
            json!({"type":"shadowsocks","server":cfg.addr().host(),"server_port":cfg.addr().port(),"password":cfg.password(),"method":cfg.method().to_string()}),
        ));
    }
    if let Some(b) = input.strip_prefix("vmess://") {
        let bytes = Zeroizing::new(
            [STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD]
                .iter()
                .find_map(|e| e.decode(b).ok())
                .ok_or(BAD)?,
        );
        let v: Value = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
        let option = |key: &str| {
            v.get(key)
                .map(|value| value.as_str().ok_or(BAD))
                .unwrap_or(Ok(""))
        };
        let network = option("net")?;
        let security = option("tls")?;
        if !matches!(network, "" | "tcp" | "ws")
            || !matches!(security, "" | "none" | "tls")
            || !matches!(option("type")?, "" | "none")
            || v.get("aid").is_some_and(|x| x != 0 && x != "0")
            || !matches!(option("scy")?, "" | "auto" | "aes-128-gcm")
            || !(option("alpn")?.is_empty() || (network == "ws" && option("alpn")? == "http/1.1"))
            || !option("fp")?.is_empty()
            || ["allowInsecure", "insecure", "skip-cert-verify"]
                .iter()
                .any(|k| {
                    v.get(*k)
                        .is_some_and(|x| x != false && x != "false" && x != "0" && x != 0)
                })
        {
            return Err(BAD);
        }
        let port = if let Some(s) = v["port"].as_str() {
            number(s)?
        } else {
            number(&v["port"].to_string())?
        };
        let mut doc = json!({"type":"vmess","server":v["add"],"server_port":port,"uuid":v["id"]});
        let host = option("host")?;
        let sni = option("sni")?;
        if security == "tls" {
            let name = if !sni.is_empty() {
                sni
            } else if !host.is_empty() {
                host
            } else {
                v["add"].as_str().ok_or(BAD)?
            };
            doc["tls"] = json!({"enabled":true,"server_name":name});
        } else if !sni.is_empty() || !option("alpn")?.is_empty() {
            return Err(BAD);
        }
        if network == "ws" {
            let path = option("path")?;
            doc["transport"] = json!({"type":"ws","path":if path.is_empty(){"/"}else{path}});
            if !host.is_empty() {
                doc["transport"]["headers"] = json!({"Host":host});
            }
        } else if !host.is_empty() || !option("path")?.is_empty() {
            return Err(BAD);
        }
        return Ok((
            v["ps"].as_str().unwrap_or(default).into(),
            "vmess".into(),
            doc,
        ));
    }
    if input.starts_with("vless://") {
        let url = url::Url::parse(input).map_err(|_| BAD)?;
        if url.password().is_some() || !matches!(url.path(), "" | "/") {
            return Err(BAD);
        }
        let mut fields = BTreeMap::new();
        for (key, value) in url.query_pairs() {
            if !matches!(
                key.as_ref(),
                "type"
                    | "security"
                    | "sni"
                    | "path"
                    | "host"
                    | "encryption"
                    | "flow"
                    | "fp"
                    | "pbk"
                    | "sid"
                    | "spx"
                    | "mode"
                    | "alpn"
                    | "headerType"
            ) || fields
                .insert(key.into_owned(), value.into_owned())
                .is_some()
            {
                return Err(BAD);
            }
        }
        let val = |k: &str| fields.get(k).map(String::as_str).unwrap_or("");
        let network = if val("type").is_empty() {
            "tcp"
        } else {
            val("type")
        };
        let security = if val("security").is_empty() {
            "none"
        } else {
            val("security")
        };
        let host = url.host_str().ok_or(BAD)?;
        let mut transport = json!({"network":network,"security":security});
        if (network != "xhttp" && fields.contains_key("mode"))
            || (security != "reality"
                && ["pbk", "sid", "spx"]
                    .iter()
                    .any(|k| fields.contains_key(*k)))
        {
            return Err(BAD);
        }
        if !matches!(val("headerType"), "" | "none")
            || (!val("alpn").is_empty() && security != "tls")
        {
            return Err(BAD);
        }
        if security == "reality" {
            if val("pbk").is_empty() || val("sni").is_empty() {
                return Err(BAD);
            }
            transport["realitySettings"] = json!({"password":val("pbk"),"shortId":val("sid"),"serverName":val("sni"),"fingerprint":val("fp")});
            if !val("spx").is_empty() {
                transport["realitySettings"]["spiderX"] = json!(val("spx"))
            }
        } else if security == "tls" {
            transport["tlsSettings"] = json!({"serverName":if val("sni").is_empty(){host}else{val("sni")},"fingerprint":val("fp")});
            if !val("alpn").is_empty() {
                transport["tlsSettings"]["alpn"] = json!(val("alpn").split(',').collect::<Vec<_>>())
            }
        } else if !val("sni").is_empty() || !val("fp").is_empty() {
            return Err(BAD);
        }
        if network == "xhttp" {
            transport["xhttpSettings"] = json!({"path":if val("path").is_empty(){"/"}else{val("path")},"mode":if val("mode").is_empty(){"auto"}else{val("mode")}});
            if !val("host").is_empty() {
                transport["xhttpSettings"]["host"] = json!(val("host"))
            }
        } else if network == "ws" {
            transport["wsSettings"] =
                json!({"path":if val("path").is_empty(){"/"}else{val("path")}});
            if !val("host").is_empty() {
                transport["wsSettings"]["host"] = json!(val("host"))
            }
        } else if !val("path").is_empty() || !val("host").is_empty() {
            return Err(BAD);
        }
        return Ok((
            url.fragment()
                .map(unescape)
                .transpose()?
                .unwrap_or_else(|| default.to_owned()),
            "xrayvless".into(),
            json!({"protocol":"vless","settings":{"id":url.username(),"address":host,"port":url.port().ok_or(BAD)?,"encryption":val("encryption"),"flow":val("flow")},"streamSettings":transport}),
        ));
    }
    Err(BAD)
}
pub fn profiles(text: &str, name: &str) -> Result<Vec<Profile>> {
    batch(text, name, 1024 * 1024)
}
pub fn subscription(text: &str) -> Result<Vec<Profile>> {
    batch(text, "Subscription", 2 * 1024 * 1024)
}
fn batch(text: &str, name: &str, limit: usize) -> Result<Vec<Profile>> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.len() > limit || text.is_empty() {
        return Err(BAD);
    }
    // A subscription export may be a line-wrapped base64 envelope.
    // Decode at most once and keep the original all-or-nothing transaction.
    let decoded;
    let text = if !text.contains("://") && !text.contains("[Interface]") {
        let compact = Zeroizing::new(
            text.bytes()
                .filter(|b| !b.is_ascii_whitespace())
                .collect::<Vec<_>>(),
        );
        decoded = Zeroizing::new(
            [STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD]
                .iter()
                .find_map(|e| e.decode(&*compact).ok())
                .ok_or(BAD)?,
        );
        std::str::from_utf8(&decoded)
            .map_err(|_| BAD)?
            .trim_start_matches('\u{feff}')
            .trim()
    } else {
        text
    };
    let mut rows = vec![];
    let lines: Vec<&str> = if text.contains("[Interface]") {
        vec![text]
    } else {
        text.lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect()
    };
    if lines.is_empty() || lines.len() > 2048 {
        return Err(BAD);
    }
    for line in lines {
        let (name, protocol, doc) = parse(line, name)?;
        if name.chars().any(char::is_control) || name.len() > 512 {
            return Err(BAD);
        }
        let p = Profile {
            name,
            protocol,
            outbound: Zeroizing::new(doc.to_string()),
            id: 0,
            group: 0,
            country: String::new(),
        };
        crate::transport::config(&p)?;
        rows.push(p)
    }
    Ok(rows)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuse_scripts_or_partial_import() {
        assert!(profiles("[Interface]\nPostUp = something\n[Peer]", "test").is_err());
        let link = "vless://11111111-2222-4333-8444-555555555555@localhost:443?security=tls&type=ws&path=%2Fa#unit";
        assert!(profiles(&format!("{link}\ninvalid"), "test").is_err());
        let rows = profiles(link, "test").unwrap();
        assert_eq!(rows[0].name, "unit");
        assert!(profiles(&link.replace("security=tls", "security=reality"), "test").is_err())
    }
    #[test]
    fn subscription_files() {
        let one =
            "vless://11111111-2222-4333-8444-555555555555@localhost:443?security=tls&type=ws#one";
        let both = format!("{one}\n{}", one.replace("#one", "#two"));
        for engine in [STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD] {
            let data = engine.encode(&both);
            let wrapped = format!("{}\r\n{}", &data[..17], &data[17..]);
            let rows = profiles(&wrapped, "file").unwrap();
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[1].name, "two");
            assert!(profiles(&engine.encode(&data), "file").is_err());
            assert!(profiles(&engine.encode(format!("{one}\ninvalid")), "file").is_err())
        }
    }
    #[test]
    fn subscription_wireguard_link() {
        let private = STANDARD.encode([1u8; 32]).replace('=', "%3D");
        let public = STANDARD.encode([2u8; 32]);
        let link = format!(
            "wg://{private}@localhost:1234?address=10.2.0.4%2F32&public_key={public}&allowed_ips=0.0.0.0%2F0&dns=10.0.0.1#Work%20VPN"
        );
        let rows = subscription(&link).unwrap();
        assert_eq!(rows[0].name, "Work VPN");
        assert_eq!(rows[0].protocol, "wireguard");
        assert!(subscription(&link.replace("&dns", "&mtu=1400%0APostUp=bad&dns")).is_err());
        assert!(subscription(&link.replace("&dns", "&dns=a&dns")).is_err());
        assert!(subscription(&link.replace("#Work", "#%0AWork")).is_err());
    }
    #[test]
    fn wireguard_single_peer() {
        let private = STANDARD.encode([1u8; 32]);
        let public = STANDARD.encode([2u8; 32]);
        let input = format!(
            "[Interface]\nPrivateKey={private}\nAddress=10.2.0.4/32\nDNS=10.2.0.1\n[Peer]\nPublicKey={public}\nEndpoint=localhost:1234\nAllowedIPs=10.0.0.0/8"
        );
        assert_eq!(profiles(&input, "test").unwrap().len(), 1);
        assert!(profiles(&format!("{input}\n[Peer]"), "test").is_err())
    }
}
