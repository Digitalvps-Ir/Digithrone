//! Manual, account-protected subscription overrides. No background fetches on startup.
use super::*;
use rusqlite::OptionalExtension;
use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Networking::WinInet::*;

const INVALID: &str = "لینک HTTPS معتبر نیست";
const FAIL: &str = "دریافت اشتراک ناموفق بود. نسخهٔ قبلی حفظ شد";
const CHANGED: &str = "اشتراک تغییر کرده است. ابتدا بازخوانی کنید";
const CAP: usize = 2 * 1024 * 1024;
type Entry = (i64, String, String, String);
type Stored = (String, i64, String, String, u64, Vec<Entry>);

fn validate(link: &str) -> Result<url::Url> {
    if link.len() > 8192
        || !link.starts_with("https://")
        || link
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
        || link[8..]
            .split(['/', '?', '#'])
            .next()
            .is_none_or(|a| a.is_empty() || a.contains('@'))
    {
        return Err(INVALID);
    }
    let u = url::Url::parse(link).map_err(|_| INVALID)?;
    if u.scheme() != "https"
        || u.host_str().is_none()
        || u.password().is_some()
        || !u.username().is_empty()
        || u.fragment().is_some()
    {
        return Err(INVALID);
    }
    Ok(u)
}
fn fresh_id() -> Result<i64> {
    Ok(-((1i64 << 48) + (getrandom::u64().map_err(|_| DB)? & ((1u64 << 48) - 1)) as i64))
}
fn open(blob: &[u8], id: i64) -> Result<Stored> {
    let (digest, data) = blob.split_at_checked(32).ok_or(BAD)?;
    if digest != &Sha256::digest(data)[..] {
        return Err(BAD);
    }
    let bytes = windows::unprotect(data.to_vec())?;
    let stored: Stored = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
    if stored.0 != "DigiThroneFeed1"
        || stored.1 != id
        || stored.5.is_empty()
        || stored.5.len() > 512
    {
        return Err(BAD);
    }
    Ok(stored)
}
fn safe_group(s: &Snapshot, id: i64) -> bool {
    // A deleted or moved row has no remaining reference to its original group.
    !s.edited_groups.contains(&id)
}
pub(super) fn overlay(db: &Connection, s: &mut Snapshot) -> Result<()> {
    let mut q = db
        .prepare("SELECT gid,payload FROM feeds LIMIT 129")
        .map_err(|_| BAD)?;
    let mut rows = q.query([]).map_err(|_| BAD)?;
    let mut total = 0;
    while let Some(row) = rows.next().map_err(|_| BAD)? {
        let id: i64 = row.get(0).map_err(|_| BAD)?;
        let payload: Vec<u8> = row.get(1).map_err(|_| BAD)?;
        total += payload.len();
        if total > 32 * 1024 * 1024 || s.feed_revisions.len() >= 128 {
            return Err(BAD);
        }
        let (_, _, link, name, time, entries) = open(&payload, id)?;
        if id >= 0
            && (!safe_group(s, id) || s.feed_urls.get(&id).is_none_or(|v| v.as_str() != link))
        {
            continue;
        }
        if id < 0 && s.groups.contains_key(&id) {
            return Err(BAD);
        }
        s.feed_urls.insert(id, Zeroizing::new(link));
        s.feed_revisions
            .insert(id, (Sha256::digest(&payload).into(), time));
        if enabled(db, id, Some(s.feed_revisions[&id].0))? {
            s.hourly.insert(id);
        }
        s.groups.insert(id, name);
        s.profiles.retain(|_, p| p.group != id);
        for (key, name, protocol, body) in entries {
            if key > -(1i64 << 48) || s.profiles.contains_key(&key) {
                return Err(BAD);
            }
            let p = Profile {
                id: key,
                group: id,
                name,
                protocol,
                country: String::new(),
                outbound: Zeroizing::new(body),
            };
            crate::transport::config(&p)?;
            s.profiles.insert(key, p);
        }
    }
    Ok(())
}

// Consent is attached to one exact encrypted revision. Never schedule a base URL
// merely because it was in the imported v3 store or reused a group number.
fn enabled(db: &Connection, gid: i64, previous: Option<[u8; 32]>) -> Result<bool> {
    let Some(rev) = previous else {
        return Ok(false);
    };
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM hourly WHERE gid=? AND revision=?)",
        rusqlite::params![gid, &rev[..]],
        |r| r.get(0),
    )
    .map_err(|_| DB)
}
fn set_hourly(db: &mut Connection, job: &Job, on: bool) -> Result<()> {
    let revision = job.previous.ok_or(CHANGED)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| DB)?;
    let bytes: Vec<u8> = tx
        .query_row("SELECT payload FROM feeds WHERE gid=?", [job.gid], |r| {
            r.get(0)
        })
        .map_err(|_| CHANGED)?;
    if Sha256::digest(&bytes)[..] != revision[..] || open(&bytes, job.gid)?.2 != *job.url {
        return Err(CHANGED);
    }
    if on {
        tx.execute(
            "INSERT OR REPLACE INTO hourly(gid,revision) VALUES(?,?)",
            rusqlite::params![job.gid, &revision[..]],
        )
        .map_err(|_| DB)?;
    } else {
        tx.execute("DELETE FROM hourly WHERE gid=?", [job.gid])
            .map_err(|_| DB)?;
    }
    tx.commit().map_err(|_| DB)
}
pub fn schedule(s: &Snapshot, id: i64, on: bool) -> Result<()> {
    let job = Job::existing(s, id)?;
    set_hourly(&mut connect(&location()?)?, &job, on)
}
pub fn due(s: &Snapshot, attempts: &BTreeMap<i64, u64>, now: u64) -> Option<i64> {
    s.hourly
        .iter()
        .copied()
        .filter_map(|id| {
            let stamp = s.feed_revisions.get(&id)?.1;
            if !safe_group(s, id)
                || now.saturating_sub(stamp) < 3600
                || attempts
                    .get(&id)
                    .is_some_and(|t| now.saturating_sub(*t) < 900)
            {
                return None;
            }
            Some((stamp, id))
        })
        .min()
        .map(|(_, id)| id)
}
pub struct Job {
    gid: i64,
    name: String,
    url: Zeroizing<String>,
    previous: Option<[u8; 32]>,
}
impl Job {
    pub fn group(&self) -> i64 {
        self.gid
    }
    pub fn new(s: &Snapshot, link: Zeroizing<String>) -> Result<Self> {
        let parsed = validate(&link)?;
        if s.feed_urls
            .values()
            .any(|u| validate(u).is_ok_and(|v| v == parsed))
        {
            return Err("این اشتراک قبلاً اضافه شده است");
        }
        let name = parsed.host_str().ok_or(INVALID)?.to_string();
        Ok(Self {
            gid: fresh_id()?,
            name,
            url: link,
            previous: None,
        })
    }
    pub fn existing(s: &Snapshot, gid: i64) -> Result<Self> {
        if !safe_group(s, gid) {
            return Err("گروه دارای ویرایش دستی است");
        }
        let link = s.feed_urls.get(&gid).ok_or(CHANGED)?;
        validate(link)?;
        Ok(Self {
            gid,
            name: s.groups.get(&gid).ok_or(CHANGED)?.clone(),
            url: link.clone(),
            previous: s.feed_revisions.get(&gid).map(|p| p.0),
        })
    }
    pub fn reset(self) -> Result<()> {
        if self.previous.is_none() {
            return Err("این اشتراک در نسخهٔ Rust تغییر نکرده است");
        }
        self.write(&mut connect(&location()?)?, None)?;
        Ok(())
    }
    pub fn check_schedule(self) -> Result<Self> {
        if enabled(&connect(&location()?)?, self.gid, self.previous)? {
            Ok(self)
        } else {
            Err(CHANGED)
        }
    }
    pub fn update(self) -> Result<usize> {
        let body = fetch(&self.url)?;
        let profiles = parse(&body)?;
        let dest = location()?;
        std::fs::create_dir_all(dest.parent().ok_or(DB)?).map_err(|_| DB)?;
        self.write(&mut connect(&dest)?, Some(profiles))
    }
    fn write(self, db: &mut Connection, profiles: Option<Vec<Profile>>) -> Result<usize> {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| DB)?;
        let old: Option<Vec<u8>> = tx
            .query_row("SELECT payload FROM feeds WHERE gid=?", [self.gid], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|_| DB)?;
        if old.as_ref().map(|b| <[u8; 32]>::from(Sha256::digest(b))) != self.previous {
            return Err(CHANGED);
        }
        let mut keys = BTreeMap::new();
        if let Some(old) = old {
            let record = open(&old, self.gid)?;
            if self.url.as_str() != record.2 {
                return Err(CHANGED);
            }
            for (key, _, _, body) in record.5 {
                keys.insert(Sha256::digest(body).to_vec(), key);
            }
        }
        let keep_hourly = enabled(&tx, self.gid, self.previous)?;
        tx.execute("DELETE FROM hourly WHERE gid=?", [self.gid])
            .map_err(|_| DB)?;
        let mut count = 0;
        if let Some(profiles) = profiles {
            let url = validate(&self.url)?;
            let mut query = tx
                .prepare("SELECT gid,payload FROM feeds WHERE gid<>?")
                .map_err(|_| DB)?;
            let mut rows = query.query([self.gid]).map_err(|_| DB)?;
            while let Some(row) = rows.next().map_err(|_| DB)? {
                let b: Vec<u8> = row.get(1).map_err(|_| DB)?;
                if validate(&open(&b, row.get(0).map_err(|_| DB)?)?.2)? == url {
                    return Err(CHANGED);
                }
            }
            let mut entries = Vec::new();
            for p in &profiles {
                let key = match keys.remove(&Sha256::digest(p.outbound.as_bytes())[..]) {
                    Some(id) => id,
                    None => fresh_id()?,
                };
                entries.push((key, &p.name, &p.protocol, &*p.outbound));
            }
            count = entries.len();
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| DB)?
                .as_secs();
            let mut plain = Zeroizing::new(
                serde_json::to_vec(&(
                    "DigiThroneFeed1",
                    self.gid,
                    &*self.url,
                    self.name,
                    now,
                    entries,
                ))
                .map_err(|_| DB)?,
            );
            let payload = seal(&mut plain)?;
            open(&payload, self.gid)?;
            if keep_hourly {
                tx.execute(
                    "INSERT INTO hourly(gid,revision) VALUES(?,?)",
                    rusqlite::params![self.gid, &Sha256::digest(&payload)[..]],
                )
                .map_err(|_| DB)?;
            }
            tx.execute(
                "INSERT OR REPLACE INTO feeds(gid,payload) VALUES(?,?)",
                rusqlite::params![self.gid, payload],
            )
            .map_err(|_| DB)?;
            let (n, size): (usize, usize) = tx
                .query_row("SELECT count(*),sum(length(payload)) FROM feeds", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .map_err(|_| DB)?;
            if n > 128 || size > 32 * 1024 * 1024 {
                return Err(DB);
            }
        } else {
            tx.execute("DELETE FROM feeds WHERE gid=?", [self.gid])
                .map_err(|_| DB)?;
        }
        for id in keys.values() {
            tx.execute("DELETE FROM pins WHERE profile=?", [id])
                .map_err(|_| DB)?;
            tx.execute("DELETE FROM local_peer WHERE profile=?", [id])
                .map_err(|_| DB)?;
        }
        tx.commit().map_err(|_| DB)?;
        Ok(count)
    }
}
fn parse(bytes: &[u8]) -> Result<Vec<Profile>> {
    if bytes.len() > CAP {
        return Err(FAIL);
    }
    let mut rows = import::subscription(std::str::from_utf8(bytes).map_err(|_| FAIL)?)?;
    let mut seen = BTreeSet::new();
    rows.retain(|p| seen.insert(Sha256::digest(p.outbound.as_bytes()).to_vec()));
    if rows.is_empty() || rows.len() > 512 {
        return Err("تعداد پروفایل‌های اشتراک معتبر نیست");
    }
    Ok(rows)
}
struct Handle(*mut std::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                InternetCloseHandle(self.0);
            }
        }
    }
}
fn fetch(link: &str) -> Result<Zeroizing<Vec<u8>>> {
    let url = validate(link)?;
    let address = Zeroizing::new(url.as_str().encode_utf16().chain([0]).collect::<Vec<_>>());
    let mut bytes = Zeroizing::new(Vec::new());
    let mut buf = Zeroizing::new([0u8; 16384]);
    let start = std::time::Instant::now();
    // Synchronous WinINet on the worker thread. Neither handle outlives its buffers.
    unsafe {
        let session = Handle(InternetOpenW(
            windows_sys::core::w!("DigiThrone-Rust/preview"),
            INTERNET_OPEN_TYPE_PRECONFIG,
            null(),
            null(),
            0,
        ));
        if session.0.is_null() {
            return Err(FAIL);
        }
        let timeout = 12000u32;
        for option in [
            INTERNET_OPTION_CONNECT_TIMEOUT,
            INTERNET_OPTION_SEND_TIMEOUT,
            INTERNET_OPTION_RECEIVE_TIMEOUT,
        ] {
            if InternetSetOptionW(session.0, option, (&timeout as *const u32).cast(), 4) == 0 {
                return Err(FAIL);
            }
        }
        let flags = INTERNET_FLAG_SECURE
            | INTERNET_FLAG_NO_AUTO_REDIRECT
            | INTERNET_FLAG_NO_AUTH
            | INTERNET_FLAG_NO_COOKIES
            | INTERNET_FLAG_NO_UI
            | INTERNET_FLAG_NO_CACHE_WRITE
            | INTERNET_FLAG_RELOAD;
        let request = Handle(InternetOpenUrlW(
            session.0,
            address.as_ptr(),
            null(),
            0,
            flags,
            0,
        ));
        let mut status = 0u32;
        let mut len = 4;
        if request.0.is_null()
            || HttpQueryInfoW(
                request.0,
                HTTP_QUERY_STATUS_CODE | HTTP_QUERY_FLAG_NUMBER,
                (&mut status as *mut u32).cast(),
                &mut len,
                std::ptr::null_mut(),
            ) == 0
            || status != 200
        {
            return Err(FAIL);
        }
        loop {
            let mut n = 0;
            if start.elapsed().as_secs() > 30
                || InternetReadFile(request.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n)
                    == 0
            {
                return Err(FAIL);
            }
            if n == 0 {
                break;
            }
            if bytes.len() + n as usize > CAP {
                return Err(FAIL);
            }
            bytes.extend_from_slice(&buf[..n as usize]);
        }
    }
    Ok(bytes)
}
/// Read a saved subscription only on explicit request. No disk writes.
pub fn verify(s: &Snapshot, id: i64) -> Result<usize> {
    let job = Job::existing(s, id)?;
    Ok(parse(&fetch(&job.url)?)?.len())
}
#[cfg(test)]
mod tests {
    use super::*;
    const URI: &str = "https://example.invalid/feed?ticket=dummy";
    const ONE: &str =
        "vless://11111111-2222-4333-8444-555555555555@localhost:443?security=tls&type=ws#one";
    #[test]
    fn link_policy() {
        for value in [
            "http://example.org",
            "https://user@example.com",
            "https://example.org/#x",
            "file:///test",
            "https://a\\b",
            "https://a\nb",
            "https:///a",
            "https://@a",
        ] {
            assert!(validate(value).is_err())
        }
        assert!(validate(URI).is_ok());
        let long = format!("{URI}{}", "a".repeat(8192 - URI.len()));
        assert!(validate(&long).is_ok());
        assert!(validate(&(long + "a")).is_err());
    }
    #[test]
    fn hourly_requires_consent_and_respects_backoff_and_revocation() {
        let mut db = connect(Path::new(":memory:")).unwrap();
        let mut s = blank();
        let job = Job::new(&s, Zeroizing::new(URI.into())).unwrap();
        assert!(set_hourly(&mut db, &job, true).is_err());
        let id = job.gid;
        job.write(&mut db, Some(parse(ONE.as_bytes()).unwrap()))
            .unwrap();
        overlay(&db, &mut s).unwrap();
        let job = Job::existing(&s, id).unwrap();
        let stamp = s.feed_revisions[&id].1;
        let mut attempts = BTreeMap::new();
        assert_eq!(due(&s, &attempts, stamp + 3600), None);
        set_hourly(&mut db, &job, true).unwrap();
        let mut fresh = blank();
        overlay(&db, &mut fresh).unwrap();
        assert_eq!(due(&fresh, &attempts, stamp + 3599), None);
        assert_eq!(due(&fresh, &attempts, stamp + 3600), Some(id));
        attempts.insert(id, stamp + 3600);
        assert_eq!(due(&fresh, &attempts, stamp + 4499), None);
        assert_eq!(due(&fresh, &attempts, stamp + 4500), Some(id));
        Job::existing(&s, id)
            .unwrap()
            .write(&mut db, Some(parse(ONE.as_bytes()).unwrap()))
            .unwrap();
        assert!(set_hourly(&mut db, &job, true).is_err());
        let mut next = blank();
        overlay(&db, &mut next).unwrap();
        assert!(next.hourly.contains(&id));
        let current = Job::existing(&next, id).unwrap();
        set_hourly(&mut db, &current, false).unwrap();
        assert!(!enabled(&db, id, current.previous).unwrap());
        set_hourly(&mut db, &current, true).unwrap();
        current.write(&mut db, None).unwrap();
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM hourly", [], |row| row
                .get::<_, usize>(0))
                .unwrap(),
            0
        );
    }
    #[test]
    fn transaction_and_reset() {
        let mut db = connect(Path::new(":memory:")).unwrap();
        let mut s = blank();
        let job = Job::new(&s, Zeroizing::new(URI.into())).unwrap();
        let id = job.gid;
        assert!(parse(format!("{ONE}\ninvalid").as_bytes()).is_err());
        assert_eq!(
            job.write(
                &mut db,
                Some(parse(format!("{ONE}\n{ONE}").as_bytes()).unwrap())
            )
            .unwrap(),
            1
        );
        overlay(&db, &mut s).unwrap();
        let key = *s.profiles.keys().next().unwrap();
        assert_eq!(s.profiles[&key].group, id);
        assert!(Job::new(&s, Zeroizing::new(URI.into())).is_err());
        let stale = Job::existing(&s, id).unwrap();
        assert!(
            Job::existing(&s, id)
                .unwrap()
                .write(&mut db, Some(vec![]))
                .is_err()
        );
        let second = ONE.replace("localhost", "example.org");
        Job::existing(&s, id)
            .unwrap()
            .write(
                &mut db,
                Some(parse(format!("{ONE}\n{second}").as_bytes()).unwrap()),
            )
            .unwrap();
        assert!(stale.write(&mut db, None).is_err());
        let mut saved = blank();
        overlay(&db, &mut saved).unwrap();
        assert_eq!(saved.profiles.len(), 2);
        assert!(saved.profiles.contains_key(&key));
        let payload: Vec<u8> = db
            .query_row("SELECT payload FROM feeds", [], |r| r.get(0))
            .unwrap();
        assert!(!payload.windows(URI.len()).any(|x| x == URI.as_bytes()));
        Job::existing(&saved, id)
            .unwrap()
            .write(&mut db, None)
            .unwrap();
        let mut empty = blank();
        overlay(&db, &mut empty).unwrap();
        assert!(empty.profiles.is_empty());
    }
    #[test]
    fn base_overlay_is_scoped_to_source() {
        let mut db = connect(Path::new(":memory:")).unwrap();
        let mut s = blank();
        s.groups.insert(42, "Existing".into());
        s.feed_urls.insert(42, Zeroizing::new(URI.into()));
        Job::existing(&s, 42)
            .unwrap()
            .write(&mut db, Some(parse(ONE.as_bytes()).unwrap()))
            .unwrap();
        s.feed_urls
            .insert(42, Zeroizing::new("https://example.invalid/changed".into()));
        overlay(&db, &mut s).unwrap();
        assert!(s.profiles.is_empty());
        s.feed_urls.insert(42, Zeroizing::new(URI.into()));
        s.edited_groups.insert(42);
        assert!(Job::existing(&s, 42).is_err());
        overlay(&db, &mut s).unwrap();
        assert!(s.profiles.is_empty());
        s.edited_groups.clear();
        overlay(&db, &mut s).unwrap();
        assert_eq!(s.profiles.len(), 1);
        assert_eq!(s.groups[&42], "Existing")
    }
}
