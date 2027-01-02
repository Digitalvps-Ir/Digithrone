//! DigiThrone DNS JSON is an explicit, versioned subset, never an executable core config.
use super::Settings;
use crate::store::Result;
use serde::{Deserialize, Serialize};
const INVALID: &str = "ساختار JSON تنظیمات DNS معتبر نیست";

// Partial documents overlay current preferences. All changes validate before commit.
// Explicit null and duplicate/unknown fields are rejected, including nested fields.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Document {
    version: u8,
    #[serde(default, deserialize_with = "present")]
    domain_strategy: Option<String>,
    #[serde(default, deserialize_with = "present")]
    direct_dns: Option<String>,
    #[serde(default, deserialize_with = "present")]
    bootstrap_dns: Option<String>,
    #[serde(default, deserialize_with = "present")]
    remote_dns: Option<String>,
    #[serde(default, deserialize_with = "present")]
    hosts: Option<String>,
    #[serde(default, deserialize_with = "present")]
    timeout_ms: Option<u16>,
    #[serde(default, deserialize_with = "present")]
    query_filter: Option<String>,
    #[serde(default, deserialize_with = "present")]
    udp_test_target: Option<String>,
    #[serde(default, deserialize_with = "present")]
    cache_capacity: Option<u16>,
    #[serde(default, deserialize_with = "present")]
    sniffing: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    fake_ip: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    reverse_mapping: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    proxy_ipv4: Option<bool>,
}
fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}
impl Settings {
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(&Document {
            version: 1,
            domain_strategy: Some(self.value(0)),
            direct_dns: Some(self.value(1)),
            bootstrap_dns: Some(self.value(2)),
            remote_dns: Some(self.value(3)),
            hosts: Some(self.value(4)),
            timeout_ms: Some(self.deadline.unwrap_or_default()),
            query_filter: Some(self.value(6)),
            udp_test_target: Some(self.value(7)),
            cache_capacity: Some(self.cache_limit),
            sniffing: Some(self.sniff),
            fake_ip: Some(self.fake_ip),
            reverse_mapping: Some(self.reverse),
            proxy_ipv4: Some(self.proxy_ipv4),
        })
        .map_err(|_| INVALID)
    }
    pub fn with_json(&self, raw: &[u8]) -> Result<Self> {
        if raw.len() > 16384 {
            return Err(INVALID);
        }
        let d: Document = serde_json::from_slice(raw.strip_prefix(&[239, 187, 191]).unwrap_or(raw))
            .map_err(|_| INVALID)?;
        if d.version != 1 {
            return Err(INVALID);
        }
        let mut next = self.clone();
        let fields = [
            d.domain_strategy,
            d.direct_dns,
            d.bootstrap_dns,
            d.remote_dns,
            d.hosts,
            d.timeout_ms
                .map(|n| if n == 0 { String::new() } else { n.to_string() }),
            d.query_filter,
            d.udp_test_target,
            d.cache_capacity.map(|n| n.to_string()),
        ];
        for (i, s) in fields.iter().enumerate() {
            if let Some(value) = s {
                next.edit(i, value)?;
            }
        }
        for (i, v) in [d.sniffing, d.fake_ip, d.reverse_mapping, d.proxy_ipv4]
            .into_iter()
            .enumerate()
        {
            if let Some(b) = v {
                next.edit(9 + i, if b { "On" } else { "Off" })?;
            }
        }
        Ok(next)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn json_is_strict_atomic_and_round_trips() {
        let base = Settings::default();
        assert_eq!(
            base,
            base.with_json(base.to_json().unwrap().as_bytes()).unwrap()
        );
        let v=base.with_json(br#"{"version":1,"directDns":"tls://dns.google@8.8.8.8","cacheCapacity":10,"sniffing":true,"proxyIpv4":true,"fakeIp":true,"reverseMapping":true}"#).unwrap();
        assert!(v.proxy_ipv4 && v.sniff && v.fake_ip && v.reverse);
        assert_eq!(v, base.with_json(v.to_json().unwrap().as_bytes()).unwrap());
        for raw in [
            r#"{"version":1,"sniffing":false,"remoteDns":"127.0.0.1:53"}"#,
            r#"{"version":1,"directDns":"1.1.1.1","directDns":"8.8.8.8"}"#,
            r#"{"version":1,"cacheCapacity":null}"#,
            r#"{"version":1,"sniffing":"true"}"#,
            r#"{"version":1,"servers":[]}"#,
            r#"{"version":2}"#,
        ] {
            assert!(v.with_json(raw.as_bytes()).is_err());
        }
        assert!(v.sniff);
    }
}
