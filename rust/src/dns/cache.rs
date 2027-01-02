//! One positive IPv4 cache per router. Never shares results with the tunnel DNS
//! forwarder, Windows, bootstrap resolution, or a differently bound direct query.
use super::{Egress, Settings, SocketAddr, Underlay, direct, io};
use std::{collections::HashMap, net::IpAddr, sync::Mutex, time::Instant};

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    server: String,
    host: String,
    tunnel: bool,
    alias: Option<String>,
}
struct Entry {
    expires: Instant,
    ips: Vec<IpAddr>,
}
#[derive(Default)]
pub(crate) struct Cache(Mutex<HashMap<Key, Entry>>);

impl Cache {
    fn get(&self, key: &Key, port: u16, now: Instant) -> Option<Vec<SocketAddr>> {
        let mut data = self.0.lock().ok()?;
        let e = data.get(key)?;
        if e.expires <= now {
            data.remove(key);
            return None;
        }
        Some(e.ips.iter().map(|ip| SocketAddr::new(*ip, port)).collect())
    }

    fn put(&self, key: Key, entry: Entry, limit: usize) {
        let Ok(mut data) = self.0.lock() else { return };
        let now = Instant::now();
        if limit == 0 || entry.expires <= now || entry.ips.is_empty() {
            return;
        }
        if data.len() >= limit {
            data.retain(|_, v| v.expires > now);
            if !data.contains_key(&key)
                && data.len() >= limit
                && let Some(old) = data
                    .iter()
                    .min_by_key(|(_, v)| v.expires)
                    .map(|(k, _)| k.clone())
            {
                data.remove(&old);
            }
        }
        data.insert(key, entry);
    }

    #[cfg(test)]
    pub(super) fn len_for_test(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    pub(crate) async fn resolve(
        &self,
        settings: &Settings,
        host: &str,
        port: u16,
        driver: Option<&dyn Underlay>,
        alias: Option<&str>,
    ) -> io::Result<Vec<SocketAddr>> {
        let Some(server) = settings
            .direct
            .as_ref()
            .filter(|_| settings.cache_limit != 0)
        else {
            return direct(settings.direct.as_ref(), host, port, driver, alias).await;
        };
        if alias.is_some() && driver.is_none() {
            return Err(io::ErrorKind::NetworkUnreachable.into());
        }
        let key = Key {
            server: server.display(),
            host: host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase(),
            tunnel: driver.is_some(),
            alias: alias.map(str::to_owned),
        };
        let start = Instant::now();
        if let Some(hits) = self.get(&key, port, start) {
            return Ok(hits);
        }
        // Never hold the lock over a socket operation. Only validated positive
        // answers with nonzero remaining TTL can be inserted.
        let (addrs, ttl) = server
            .lookup_timed(host, port, &Egress::default(), driver, alias)
            .await?;
        if !ttl.is_zero() {
            self.put(
                key,
                Entry {
                    expires: start + ttl,
                    ips: addrs.iter().map(SocketAddr::ip).collect(),
                },
                usize::from(settings.cache_limit),
            );
        }
        Ok(addrs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn expires_at_boundary_and_does_not_cross_uplinks_or_dns_roles() {
        let c = Cache::default();
        let k = Key {
            host: "example.org".into(),
            server: "192.0.2.1:53".into(),
            tunnel: true,
            alias: Some("Test wired".into()),
        };
        let expiry = Instant::now() + Duration::from_secs(30);
        c.put(
            k.clone(),
            Entry {
                expires: expiry,
                ips: vec!["192.0.2.4".parse().unwrap()],
            },
            8,
        );
        let before = expiry - Duration::from_nanos(1);
        for other in [
            Key {
                alias: Some("Test wireless".into()),
                ..k.clone()
            },
            Key {
                alias: None,
                ..k.clone()
            },
            Key {
                tunnel: false,
                ..k.clone()
            },
            Key {
                server: "tcp://192.0.2.1:53".into(),
                ..k.clone()
            },
        ] {
            assert!(c.get(&other, 53, before).is_none());
        }
        assert_eq!(
            c.get(&k, 443, before).unwrap()[0],
            "192.0.2.4:443".parse().unwrap()
        );
        assert_eq!(c.get(&k, 80, expiry), None);
        assert_eq!(c.len_for_test(), 0);
    }
}
