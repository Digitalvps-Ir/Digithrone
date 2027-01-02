//! Decode a v3 snapshot without opening the installed application's database for writing.
use rusqlite::Connection;
use serde_json::{Value as V, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use zeroize::Zeroizing;
pub type Result<T> = std::result::Result<T, &'static str>;
pub const MAX_BYTES: usize = 64 * 1024 * 1024;
const BAD: &str = "Invalid v3 snapshot";
const STALE: &str = "Conflicting workspace changes";

pub struct Profile {
    pub id: i64,
    pub group: i64,
    pub name: String,
    pub protocol: String,
    pub country: String,
    pub(crate) outbound: Zeroizing<String>,
}
impl Profile {
    pub fn tcp_only(&self) -> bool {
        matches!(self.protocol.as_str(), "http" | "https" | "chain")
    }
    pub fn endpoint(&self) -> Result<String> {
        let d: V = serde_json::from_str(&self.outbound).map_err(|_| BAD)?;
        let s = match self.protocol.as_str() {
            "wireguard" => &d["peers"][0]["address"],
            "xrayvless" => &d["settings"]["address"],
            _ => &d["server"],
        };
        s.as_str()
            .filter(|x| !x.is_empty())
            .map(String::from)
            .ok_or("Unsupported endpoint")
    }
    pub fn fingerprint(&self) -> String {
        // v3 uses Python json.dumps with default separators and ensure_ascii.
        let mut encoded = format!(
            "[{}, {}, {}, {}]",
            self.group,
            json!(self.name),
            json!(self.protocol),
            json!(&*self.outbound)
        );
        let mut out = Zeroizing::new(String::new());
        for c in encoded.encode_utf16() {
            if c >= 127 {
                out.push_str(&format!("\\u{c:04x}"))
            } else {
                out.push(c as u8 as char)
            }
        }
        zeroize::Zeroize::zeroize(&mut encoded);
        digest(&out)
    }
}
mod structured;
pub struct Route {
    pub structured: Option<V>,
    pub name: String,
    pub raw: Option<V>,
    pub rule_count: usize,
}
pub struct Snapshot {
    /// Source and destination groups with manual edits, including tombstones.
    pub edited_groups: std::collections::BTreeSet<i64>,
    pub feed_urls: BTreeMap<i64, Zeroizing<String>>,
    pub hourly: std::collections::BTreeSet<i64>,
    pub feed_revisions: BTreeMap<i64, ([u8; 32], u64)>,
    pub profiles: BTreeMap<i64, Profile>,
    pub groups: BTreeMap<i64, String>,
    pub routes: BTreeMap<i64, Route>,
    pub settings: BTreeMap<String, String>,
    pub workspace: V,
    pub preferences: V,
}
fn digest(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn entries<'a>(doc: &'a V, k: &str) -> Result<impl Iterator<Item = (&'a String, &'a V)>> {
    let map = doc.get(k).map(|v| v.as_object().ok_or(BAD)).transpose()?;
    Ok(map.into_iter().flatten())
}
fn string(v: &V) -> Result<String> {
    v.as_str().map(String::from).ok_or(BAD)
}
fn number(s: &str) -> Result<i64> {
    s.parse().map_err(|_| BAD)
}
fn row(id: i64, v: &V) -> Result<Profile> {
    Ok(Profile {
        id,
        group: v["gid"].as_i64().ok_or(BAD)?,
        name: string(&v["name"])?,
        protocol: string(&v["type"])?,
        country: String::new(),
        outbound: Zeroizing::new(string(&v["outbound_json"])?),
    })
}
fn query<T>(
    db: &Connection,
    sql: &str,
    f: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    db.prepare(sql)
        .map_err(|_| BAD)?
        .query_map([], f)
        .map_err(|_| BAD)?
        .collect::<rusqlite::Result<_>>()
        .map_err(|_| BAD)
}
pub fn decode(mut bytes: Zeroizing<Vec<u8>>) -> Result<Snapshot> {
    if !(100..=MAX_BYTES).contains(&bytes.len()) || !bytes.starts_with(b"SQLite format 3\0") {
        return Err(BAD);
    }
    bytes[18..20].copy_from_slice(&[1, 1]);
    let mut db = Connection::open_in_memory().map_err(|_| BAD)?;
    db.deserialize_read_exact("main", bytes.as_slice(), bytes.len(), true)
        .map_err(|_| BAD)?;
    drop(bytes);
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY; PRAGMA query_only=ON;")
        .map_err(|_| BAD)?;
    if db
        .query_row("pragma quick_check(1)", [], |r| r.get::<_, String>(0))
        .map_err(|_| BAD)?
        != "ok"
    {
        return Err(BAD);
    }
    let text = Zeroizing::new(
        db.query_row("select data from digithrone_ui where id=1", [], |r| {
            r.get::<_, String>(0)
        })
        .map_err(|_| BAD)?,
    );
    let mut doc: V = serde_json::from_str(&text).map_err(|_| BAD)?;
    let w = doc["workspace"].take();
    let prefs = doc["preferences"].take();
    if !prefs.is_object() || !w.is_object() {
        return Err(BAD);
    }
    let mut groups: BTreeMap<i64, String> = query(&db, "select id,name from groups", |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?
    .into_iter()
    .collect();
    let mut feed_urls: BTreeMap<i64, Zeroizing<String>> = if db
        .query_row(
            "SELECT count(*) FROM pragma_table_info('groups') WHERE name='url'",
            [],
            |r| r.get::<_, usize>(0),
        )
        .map_err(|_| BAD)?
        != 0
    {
        query(
            &db,
            "SELECT id,url FROM groups WHERE url LIKE 'https://%' AND length(url)<=8192",
            |r| Ok((r.get(0)?, Zeroizing::new(r.get(1)?))),
        )?
        .into_iter()
        .collect()
    } else {
        BTreeMap::new()
    };
    let mut profiles: BTreeMap<_, _> = query(
        &db,
        "select id,gid,name,type,coalesce(test_country,''),outbound_json from profiles",
        |r| {
            let id = r.get(0)?;
            Ok((
                id,
                Profile {
                    id,
                    group: r.get(1)?,
                    name: r.get(2)?,
                    protocol: r.get(3)?,
                    country: r.get(4)?,
                    outbound: Zeroizing::new(r.get(5)?),
                },
            ))
        },
    )?
    .into_iter()
    .collect();
    for (k, f) in entries(&w, "feeds")? {
        let gid = number(k)?;
        if f["new"].as_bool().ok_or(BAD)? {
            if let Some(link) = f["url"].as_str() {
                feed_urls.insert(gid, Zeroizing::new(link.to_owned()));
            }
            if groups.insert(gid, string(&f["name"])?).is_some() {
                return Err(STALE);
            }
        } else {
            let url: String = db
                .query_row(
                    "select url from groups where id=? and url like 'https://%'",
                    [gid],
                    |r| r.get(0),
                )
                .map_err(|_| STALE)?;
            if f["signature"] != digest(&url) {
                return Err(STALE);
            }
        }
        profiles.retain(|_, p| p.group != gid);
        for v in f["rows"].as_array().ok_or(BAD)? {
            let id = v["id"].as_i64().ok_or(BAD)?;
            let p = row(id, v)?;
            if p.group != gid || profiles.insert(id, p).is_some() {
                return Err(STALE);
            }
        }
    }
    let mut edited_groups = std::collections::BTreeSet::new();
    for (k, edit) in entries(&w, "profiles")? {
        let id = number(k)?;
        let old = profiles.remove(&id);
        if let Some(original) = &old {
            edited_groups.insert(original.group);
        }
        if edit.get("source") != Some(&json!(old.as_ref().map(Profile::fingerprint))) {
            return Err(STALE);
        }
        let v = edit.get("row").ok_or(BAD)?;
        if v.is_null() {
            continue;
        }
        let p = row(id, v)?;
        if old.is_some_and(|o| o.protocol != p.protocol) {
            return Err(STALE);
        }
        edited_groups.insert(p.group);
        profiles.insert(id, p);
    }
    if profiles.values().any(|p| !groups.contains_key(&p.group)) {
        return Err(STALE);
    }
    let mut settings: BTreeMap<String, String> =
        query(&db, "select key,value from settings", |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .into_iter()
        .collect();
    let mut routes = BTreeMap::new();
    for (id, name, raw, text) in query(
        &db,
        "select id,name,is_raw,coalesce(raw_route,'') from route_profiles",
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get(1)?,
                r.get::<_, bool>(2)?,
                r.get::<_, String>(3)?,
            ))
        },
    )? {
        let mut route = Route {
            name,
            raw: None,
            structured: None,
            rule_count: 0,
        };
        if raw {
            let mut data: V = serde_json::from_str(&text).map_err(|_| BAD)?;
            let rules = data
                .as_object_mut()
                .ok_or(BAD)?
                .entry("rules")
                .or_insert(json!([]))
                .as_array_mut()
                .ok_or(BAD)?;
            if let Some(spec) = w["rules"].get(id.to_string()) {
                if spec["source"] != digest(&text) {
                    return Err(STALE);
                }
                let pos = rules.iter().take_while(|v| v["action"] == "sniff").count();
                rules.splice(
                    pos..pos,
                    spec["items"].as_array().ok_or(BAD)?.iter().cloned(),
                );
            }
            route.rule_count = rules.len();
            route.raw = Some(data);
        } else {
            route.structured = structured::translate(&db, id);
            route.rule_count = db
                .query_row(
                    "select count(*) from route_rules where route_profile_id=?",
                    [id],
                    |r| r.get(0),
                )
                .map_err(|_| BAD)?;
        }
        routes.insert(id, route);
    }
    for (k, _) in entries(&w, "rules")? {
        if routes
            .get(&number(k)?)
            .and_then(|r| r.raw.as_ref())
            .is_none()
        {
            return Err(STALE);
        }
    }
    if let Some(v) = w.get("route") {
        let id = v.as_i64().ok_or(BAD)?;
        if !routes.contains_key(&id) {
            return Err(STALE);
        }
        settings.insert("current_route_id".into(), id.to_string());
    }
    for key in ["resolver", "split", "expert"] {
        for (k, v) in entries(&w, key)? {
            settings.insert(k.clone(), string(v)?);
        }
    }
    for (k, v) in prefs.as_object().ok_or(BAD)? {
        if settings.contains_key(k) && !k.starts_with("wg_") {
            settings.insert(k.clone(), string(v)?);
        }
    }
    Ok(Snapshot {
        edited_groups,
        feed_urls,
        hourly: Default::default(),
        feed_revisions: BTreeMap::new(),
        profiles,
        groups,
        routes,
        settings,
        workspace: w,
        preferences: prefs,
    })
}
