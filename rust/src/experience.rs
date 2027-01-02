//! Optional local measurements and explicit browser proxy export.
use crate::{policy::Quality, store::Result};
use rusqlite::{Connection, params};
use std::path::Path;

pub fn best(scores: impl Iterator<Item = (i64, Quality)>) -> Option<i64> {
    scores
        .filter_map(|(id, q)| {
            let rank = [q.loss?, q.ping?, q.jitter?];
            (rank.iter().all(|n| n.is_finite() && *n >= 0.) && rank[0] < 100.).then_some((rank, id))
        })
        .min_by(|a, b| {
            a.0.iter()
                .zip(b.0)
                .map(|(x, y)| x.total_cmp(&y))
                .find(|c| !c.is_eq())
                .unwrap_or_else(|| a.1.cmp(&b.1))
        })
        .map(|(_, id)| id)
}

// Never do a local DNS lookup or silently fall back to direct Internet access.
pub fn pac(port: u16) -> Result<String> {
    if port == 0 {
        return Err("ابتدا یک پورت ثابت برای پروکسی محلی انتخاب کنید");
    }
    Ok(r#"function FindProxyForURL(url, host) {
  host = host.toLowerCase().replace(/\.$/, "");
  if (host === "localhost" || host === "::1" || host === "[::1]" ||
      /^127(?:\.[0-9]{1,3}){3}$/.test(host)) return "DIRECT";
  return "PROXY 127.0.0.1:PORT; SOCKS5 127.0.0.1:PORT";
}
"#
    .replace(":PORT", &format!(":{port}")))
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Usage {
    pub enabled: bool,
    pub daily: Vec<(String, [u64; 2])>,
}
pub enum Update {
    Load,
    Enable(bool),
    Add([u64; 2]),
    Clear,
}
const ERROR: &str = "خواندن یا ثبت مصرف محلی انجام نشد";
impl Usage {
    pub fn update(path: &Path, op: Update) -> Result<Self> {
        if !path.try_exists().map_err(|_| ERROR)? && !matches!(op, Update::Enable(true)) {
            return Ok(Self::default());
        }
        let dir = path.parent().ok_or(ERROR)?;
        std::fs::create_dir_all(dir).map_err(|_| ERROR)?;
        let mut db = Connection::open(path).map_err(|_| ERROR)?;
        db.busy_timeout(std::time::Duration::from_millis(250))
            .map_err(|_| ERROR)?;
        let tx = db.transaction().map_err(|_| ERROR)?;
        tx.execute_batch("PRAGMA secure_delete=ON;
           CREATE TABLE IF NOT EXISTS options(id INTEGER PRIMARY KEY CHECK(id=1),enabled INTEGER NOT NULL);
           INSERT OR IGNORE INTO options VALUES(1,0);
           CREATE TABLE IF NOT EXISTS usage(day TEXT PRIMARY KEY, down INTEGER NOT NULL, up INTEGER NOT NULL);
           DELETE FROM usage WHERE day < date('now','-29 days') OR day > date('now');").map_err(|_|ERROR)?;
        if let Update::Enable(v) = op {
            tx.execute("UPDATE options SET enabled=?1 WHERE id=1", [v])
                .map_err(|_| ERROR)?;
        }
        let enabled = tx
            .query_row("SELECT enabled FROM options WHERE id=1", [], |row| {
                row.get::<_, bool>(0)
            })
            .map_err(|_| ERROR)?;
        match op {
            Update::Clear => {
                tx.execute("DELETE FROM usage", []).map_err(|_| ERROR)?;
            }
            Update::Add([d, u]) if enabled && (d != 0 || u != 0) => {
                tx.execute("INSERT INTO usage VALUES(date('now'),?1,?2)
                            ON CONFLICT(day) DO UPDATE SET down=down+excluded.down,up=up+excluded.up",params![d,u]).map_err(|_|ERROR)?;
            }
            _ => {}
        }
        let daily = tx
            .prepare("SELECT day,down,up FROM usage ORDER BY day DESC LIMIT 30")
            .map_err(|_| ERROR)?
            .query_map([], |r| Ok((r.get(0)?, [r.get(1)?, r.get(2)?])))
            .map_err(|_| ERROR)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| ERROR)?;
        tx.commit().map_err(|_| ERROR)?;
        Ok(Self { enabled, daily })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usage_is_private_opt_in_bounded_and_clearable() {
        let path = std::env::temp_dir().join(format!(
            "dt-usage-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let update = |op| Usage::update(&path, op).unwrap();
        assert_eq!(update(Update::Add([3, 5])), Usage::default());
        assert!(!path.exists());
        assert!(update(Update::Enable(true)).enabled);
        update(Update::Add([3, 5]));
        Connection::open(&path)
            .unwrap()
            .execute("INSERT INTO usage VALUES(date('now','-30 days'),99,99)", [])
            .unwrap();
        let data = update(Update::Add([6, 8]));
        assert_eq!(data.daily.len(), 1);
        assert_eq!(data.daily[0].1, [9, 13]);
        update(Update::Enable(false));
        assert_eq!(update(Update::Add([1, 1])).daily, data.daily);
        assert_eq!(update(Update::Clear), Usage::default());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn selection_requires_complete_measurements_and_prefers_lower_loss() {
        let good = Quality {
            ping: Some(50.),
            loss: Some(0.),
            jitter: Some(4.),
        };
        let stale = Quality { ping: None, ..good };
        assert_eq!(best([(3, stale)].into_iter()), None);
        assert_eq!(
            best(
                [
                    (3, stale),
                    (
                        2,
                        Quality {
                            ping: Some(10.),
                            loss: Some(1.),
                            ..good
                        }
                    ),
                    (4, good),
                    (1, good)
                ]
                .into_iter()
            ),
            Some(1)
        );
    }
    #[test]
    fn pac_uses_fixed_port_without_dns_fallback() {
        assert!(pac(0).is_err());
        let js = pac(3128).unwrap();
        assert_eq!(js.matches("127.0.0.1:3128").count(), 2);
        assert!(!js.contains("dnsResolve"));
        assert!(!js.contains("; DIRECT"));
    }
}
