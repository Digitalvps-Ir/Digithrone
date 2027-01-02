//! Only explicit file imports go into our own per-user store. Never update v3.
pub mod checkpoint;
pub mod edit;
pub mod feeds;
pub mod names;
pub mod route;
pub mod tuning;
use crate::{
    import,
    store::{Profile, Result, Route, Snapshot},
    windows,
};
use rusqlite::{Connection, TransactionBehavior};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    ptr::null,
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
use zeroize::Zeroizing;
const DB: &str = "Unable to update the Rust profile library";
const BAD: &str = "Invalid Rust profile library";
const LIMIT: usize = 8192;
fn seal(data: &mut [u8]) -> Result<Vec<u8>> {
    let src = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into().map_err(|_| DB)?,
        pbData: data.as_mut_ptr(),
    };
    let mut dst = CRYPT_INTEGER_BLOB::default();
    // DPAPI owns the output allocation until we release it with LocalFree.
    unsafe {
        if CryptProtectData(
            &src,
            null(),
            null(),
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut dst,
        ) == 0
            || dst.pbData.is_null()
        {
            return Err(DB);
        }
        let bytes = std::slice::from_raw_parts(dst.pbData, dst.cbData as usize).to_vec();
        LocalFree(dst.pbData.cast());
        // Detect accidental corruption anywhere in the serialized envelope.
        // DPAPI provides the actual per-user protection.
        let mut envelope = Sha256::digest(&bytes).to_vec();
        envelope.extend_from_slice(&bytes);
        Ok(envelope)
    }
}
fn blank() -> Snapshot {
    let route = Route {
        structured: None,
        name: "LAN direct".into(),
        raw: Some(
            json!({"final":-1,"rules":[{"action":"route","ip_is_private":true,"outbound":-2}]}),
        ),
        rule_count: 1,
    };
    Snapshot {
        edited_groups: Default::default(),
        feed_urls: BTreeMap::new(),
        hourly: Default::default(),
        feed_revisions: BTreeMap::new(),
        profiles: BTreeMap::new(),
        groups: BTreeMap::new(),
        routes: BTreeMap::from([(1, route)]),
        settings: BTreeMap::from([("current_route_id".into(), "1".into())]),
        workspace: json!({}),
        preferences: json!({}),
    }
}
pub fn usage(op: crate::experience::Update) -> Result<crate::experience::Usage> {
    crate::experience::Usage::update(&location()?.with_file_name("usage-v1.sqlite"), op)
}
fn location() -> Result<PathBuf> {
    Ok(PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(DB)?)
        .join("DigiThroneRust")
        .join("local-v1.sqlite"))
}
fn connect(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path).map_err(|_| DB)?;
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; CREATE TABLE IF NOT EXISTS hourly(gid INTEGER PRIMARY KEY,revision BLOB NOT NULL); CREATE TABLE IF NOT EXISTS feeds(gid INTEGER PRIMARY KEY, payload BLOB NOT NULL); CREATE TABLE IF NOT EXISTS local_peer(profile INTEGER NOT NULL,adapter TEXT NOT NULL,payload BLOB NOT NULL,PRIMARY KEY(profile,adapter)); CREATE TABLE IF NOT EXISTS split(id INTEGER PRIMARY KEY CHECK(id=1), protected BLOB NOT NULL); CREATE TABLE IF NOT EXISTS pins(profile INTEGER PRIMARY KEY, envelope BLOB NOT NULL); CREATE TABLE IF NOT EXISTS profiles(id INTEGER PRIMARY KEY AUTOINCREMENT, payload BLOB NOT NULL);").map_err(|_|DB)?;
    Ok(conn)
}
pub type Pins = BTreeMap<i64, (String, String, String)>;
fn get_pins(db: &Connection) -> Result<Pins> {
    let mut data = Pins::new();
    let mut q = db
        .prepare("SELECT profile,envelope FROM pins LIMIT 8193")
        .map_err(|_| BAD)?;
    let mut rows = q.query([]).map_err(|_| BAD)?;
    while let Some(row) = rows.next().map_err(|_| BAD)? {
        let id: i64 = row.get(0).map_err(|_| BAD)?;
        let blob: Vec<u8> = row.get(1).map_err(|_| BAD)?;
        let (hash, body) = blob.split_at_checked(32).ok_or(BAD)?;
        if hash != &Sha256::digest(body)[..] || data.len() >= LIMIT {
            return Err(BAD);
        }
        let raw = windows::unprotect(body.to_vec())?;
        let (tag, key, fingerprint, guid, name): (String, i64, String, String, String) =
            serde_json::from_slice(&raw).map_err(|_| BAD)?;
        if key != id || tag != "DigiThronePin1" || guid.is_empty() || name.is_empty() {
            return Err(BAD);
        }
        data.insert(id, (fingerprint, guid, name));
    }
    Ok(data)
}
pub fn pins() -> Result<Pins> {
    let path = location()?;
    if !path.try_exists().map_err(|_| DB)? {
        return Ok(Pins::new());
    }
    get_pins(&connect(&path)?)
}
fn set_pin(db: &mut Connection, p: &Profile, binding: Option<(&str, &str)>) -> Result<Pins> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| DB)?;
    match binding {
        Some((guid, name)) => {
            let mut raw = Zeroizing::new(
                serde_json::to_vec(&("DigiThronePin1", p.id, p.fingerprint(), guid, name))
                    .map_err(|_| DB)?,
            );
            let encrypted = seal(&mut raw)?;
            tx.execute(
                "INSERT OR REPLACE INTO pins(profile,envelope) VALUES(?,?)",
                rusqlite::params![p.id, encrypted],
            )
            .map_err(|_| DB)?;
        }
        None => {
            tx.execute("DELETE FROM pins WHERE profile=?", [p.id])
                .map_err(|_| DB)?;
        }
    }
    let saved = get_pins(&tx)?;
    tx.commit().map_err(|_| DB)?;
    Ok(saved)
}
pub fn save_pin(p: &Profile, alias: Option<&str>) -> Result<Pins> {
    let dest = location()?;
    std::fs::create_dir_all(dest.parent().ok_or(DB)?).map_err(|_| DB)?;
    let pin = alias.map(crate::uplink::Binding::select).transpose()?;
    set_pin(
        &mut connect(&dest)?,
        p,
        pin.as_ref().map(|n| (n.id(), n.alias())),
    )
}
fn add_local(s: &mut Snapshot, db: &Connection) -> Result<()> {
    let stats: (i64, i64) = db
        .query_row(
            "SELECT count(*),coalesce(sum(length(payload)),0) FROM profiles",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| BAD)?;
    if stats.0 > LIMIT as i64 || stats.1 > 32 * 1024 * 1024 {
        return Err(BAD);
    }
    let mut query = db
        .prepare("SELECT id,payload FROM profiles ORDER BY id")
        .map_err(|_| BAD)?;
    let mut rows = query.query([]).map_err(|_| BAD)?;
    while let Some(row) = rows.next().map_err(|_| BAD)? {
        let key: i64 = row.get(0).map_err(|_| BAD)?;
        if key <= 0 || s.profiles.contains_key(&-key) {
            return Err(BAD);
        }
        let envelope: Vec<u8> = row.get(1).map_err(|_| BAD)?;
        let (checksum, data) = envelope.split_at_checked(32).ok_or(BAD)?;
        if checksum != &Sha256::digest(data)[..] {
            return Err(BAD);
        }
        let bytes = windows::unprotect(data.to_vec())?;
        let (marker, name, protocol, body): (String, String, String, String) =
            serde_json::from_slice(&bytes).map_err(|_| BAD)?;
        if marker != "DigiThroneLocal1" {
            return Err(BAD);
        }
        let p = Profile {
            id: -key,
            group: 0,
            name,
            protocol,
            country: String::new(),
            outbound: Zeroizing::new(body),
        };
        crate::transport::config(&p)?;
        s.profiles.insert(-key, p);
    }
    Ok(())
}
fn frozen(db: &Connection) -> Result<Option<Snapshot>> {
    use rusqlite::OptionalExtension;
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='base_v3' AND type='table')",
            [],
            |r| r.get(0),
        )
        .map_err(|_| BAD)?;
    if !exists {
        return Ok(None);
    }
    let row: Option<(Vec<u8>, Vec<u8>)> = db
        .query_row("SELECT checksum,payload FROM base_v3 WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()
        .map_err(|_| BAD)?;
    let Some((hash, input)) = row else {
        return Err(BAD);
    };
    if hash != Sha256::digest(&input)[..] {
        return Err(BAD);
    }
    crate::store::decode(windows::unprotect(input)?).map(Some)
}
fn migrate(db: &mut Connection, input: Vec<u8>) -> Result<()> {
    let mut original = crate::store::decode(windows::unprotect(input.clone())?)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| DB)?;
    add_local(&mut original, &tx)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS base_v3(id INTEGER PRIMARY KEY CHECK(id=1),checksum BLOB NOT NULL,payload BLOB NOT NULL);").map_err(|_|DB)?;
    tx.execute(
        "INSERT OR REPLACE INTO base_v3 VALUES(1,?,?)",
        rusqlite::params![&Sha256::digest(&input)[..], input],
    )
    .map_err(|_| DB)?;
    let mut saved = frozen(&tx)?.ok_or(BAD)?;
    add_local(&mut saved, &tx)?;
    let rows = |s: &Snapshot| {
        s.profiles
            .iter()
            .map(|(k, p)| (*k, p.fingerprint()))
            .collect::<Vec<_>>()
    };
    if rows(&original) != rows(&saved)
        || original.settings != saved.settings
        || original.groups != saved.groups
        || original.workspace != saved.workspace
        || original.preferences != saved.preferences
        || original.routes.len() != saved.routes.len()
    {
        return Err(BAD);
    }
    tx.commit().map_err(|_| DB)
}
pub fn verify_migration() -> Result<()> {
    let mut db = connect(Path::new(":memory:"))?;
    migrate(&mut db, windows::source()?)?;
    if migrate(&mut db, vec![0; 20]).is_ok() || frozen(&db)?.is_none() {
        return Err(BAD);
    }
    Ok(())
}
pub fn import_base() -> Result<()> {
    let dest = location()?;
    std::fs::create_dir_all(dest.parent().ok_or(DB)?).map_err(|_| DB)?;
    migrate(&mut connect(&dest)?, windows::source()?)
}
fn restore_split(db: &Connection, s: &mut Snapshot) -> Result<()> {
    use rusqlite::OptionalExtension;
    let data: Option<Vec<u8>> = db
        .query_row("SELECT protected FROM split WHERE id=1", [], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|_| BAD)?;
    if let Some(data) = data {
        let (hash, body) = data.split_at_checked(32).ok_or(BAD)?;
        if hash != &Sha256::digest(body)[..] {
            return Err(BAD);
        }
        let raw = windows::unprotect(body.to_vec())?;
        let (tag, mode, list, paths): (String, String, Vec<String>, serde_json::Value) =
            serde_json::from_slice(&raw).map_err(|_| BAD)?;
        if tag != "DigiThroneSplit1" {
            return Err(BAD);
        }
        crate::split::Rules { mode, list, paths }.overlay(s)?
    }
    Ok(())
}
fn write_split(db: &mut Connection, r: &crate::split::Rules) -> Result<()> {
    let mut plain = Zeroizing::new(
        serde_json::to_vec(&("DigiThroneSplit1", &r.mode, &r.list, &r.paths)).map_err(|_| DB)?,
    );
    let sealed = seal(&mut plain)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| DB)?;
    tx.execute(
        "INSERT OR REPLACE INTO split(id,protected) VALUES(1,?)",
        [sealed],
    )
    .map_err(|_| DB)?;
    let mut check = blank();
    restore_split(&tx, &mut check)?;
    if &crate::split::Rules::from_snapshot(&check)? != r {
        return Err(BAD);
    }
    tx.commit().map_err(|_| DB)
}
pub fn save_split(r: &crate::split::Rules) -> Result<()> {
    let mut check = blank();
    r.overlay(&mut check)?;
    crate::uplink::WindowsUnderlay::plan(&check)?;
    let path = location()?;
    std::fs::create_dir_all(path.parent().ok_or(DB)?).map_err(|_| DB)?;
    write_split(&mut connect(&path)?, r)
}
pub fn reset_split() -> Result<()> {
    let path = location()?;
    if path.try_exists().map_err(|_| BAD)? {
        connect(&path)?
            .execute("DELETE FROM split WHERE id=1", [])
            .map_err(|_| DB)?;
    }
    Ok(())
}
#[test]
fn encrypted_app_rules() {
    let mut db = connect(Path::new(":memory:")).unwrap();
    let mut s = blank();
    let mut mode = crate::split::Rules::from_snapshot(&s).unwrap();
    mode.add("voice.exe", "exclude", None).unwrap();
    write_split(&mut db, &mode).unwrap();
    restore_split(&db, &mut s).unwrap();
    assert_eq!(mode, crate::split::Rules::from_snapshot(&s).unwrap());
    db.execute("UPDATE split SET protected=zeroblob(55)", [])
        .unwrap();
    assert!(restore_split(&db, &mut s).is_err());
}
pub fn load() -> Result<Snapshot> {
    let path = location()?;
    let db = if path.try_exists().map_err(|_| BAD)? {
        Some(connect(&path)?)
    } else {
        None
    };
    let mut s = match db.as_ref().map(frozen).transpose()?.flatten() {
        Some(s) => s,
        None if windows::path()?.try_exists().map_err(|_| BAD)? => windows::installed()?,
        None => blank(),
    };
    if let Some(db) = db {
        add_local(&mut s, &db)?;
        restore_split(&db, &mut s)?;
        route::restore(&db, &mut s)?;
        feeds::overlay(&db, &mut s)?;
    }
    Ok(s)
}
fn save(db: &mut Connection, source: &Snapshot, profiles: impl AsRef<[Profile]>) -> Result<usize> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| DB)?;
    let mut local = blank();
    add_local(&mut local, &tx)?;
    let mut seen: std::collections::BTreeSet<_> = source
        .profiles
        .values()
        .filter(|v| v.id >= 0 || v.id <= -(1i64 << 48))
        .chain(local.profiles.values())
        .map(|p| p.outbound.as_str())
        .collect();
    let mut count = 0;
    for p in profiles.as_ref() {
        if !seen.insert(p.outbound.as_str()) {
            continue;
        }
        let mut plain = Zeroizing::new(
            serde_json::to_vec(&("DigiThroneLocal1", &p.name, &p.protocol, &*p.outbound))
                .map_err(|_| DB)?,
        );
        let sealed = seal(&mut plain)?;
        tx.execute("INSERT INTO profiles(payload) VALUES (?)", [sealed])
            .map_err(|_| DB)?;
        count += 1;
    }
    // Reject any batch that would leave the library unreadable.
    let mut check = blank();
    add_local(&mut check, &tx)?;
    if check.profiles.len() != local.profiles.len() + count {
        return Err(DB);
    }
    tx.commit().map_err(|_| DB)?;
    Ok(count)
}
fn remove(db: &mut Connection, expected: &Profile) -> Result<()> {
    let key = expected
        .id
        .checked_neg()
        .filter(|n| *n > 0)
        .ok_or("Stable profiles are read-only")?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| DB)?;
    let mut snap = blank();
    add_local(&mut snap, &tx)?;
    if snap
        .profiles
        .get(&expected.id)
        .is_none_or(|p| p.fingerprint() != expected.fingerprint())
    {
        return Err("The profile changed. Refresh first.");
    }
    tx.execute("DELETE FROM local_peer WHERE profile=?", [expected.id])
        .map_err(|_| DB)?;
    tx.execute("DELETE FROM pins WHERE profile=?", [expected.id])
        .map_err(|_| DB)?;
    if tx
        .execute("DELETE FROM profiles WHERE id=?", [key])
        .map_err(|_| DB)?
        != 1
    {
        return Err(DB);
    }
    tx.commit().map_err(|_| DB)
}
pub fn remove_import(expected: &Profile) -> Result<()> {
    remove(&mut connect(&location()?)?, expected)
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Appearance {
    pub light: bool,
    pub motion: bool,
    pub compact: bool,
    pub probes: u8,
}
fn read_ui(db: &Connection) -> Result<Option<Appearance>> {
    use rusqlite::OptionalExtension;
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='ui' AND type='table')",
            [],
            |r| r.get(0),
        )
        .map_err(|_| BAD)?;
    if !exists {
        return Ok(None);
    }
    let item = db
        .query_row(
            "SELECT light,motion,compact,probes FROM ui WHERE id=1",
            [],
            |r| {
                Ok(Appearance {
                    light: r.get(0)?,
                    motion: r.get(1)?,
                    compact: r.get(2)?,
                    probes: r.get(3)?,
                })
            },
        )
        .optional()
        .map_err(|_| BAD)?;
    if item.is_some_and(|v| !matches!(v.probes, 5 | 10 | 20)) {
        return Err(BAD);
    }
    Ok(item)
}
pub fn appearance() -> Result<Option<Appearance>> {
    let p = location()?;
    if !p.try_exists().map_err(|_| DB)? {
        return Ok(None);
    }
    read_ui(&connect(&p)?)
}
fn write_ui(db: &Connection, p: Appearance) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS ui(id INTEGER PRIMARY KEY CHECK(id=1),light INTEGER NOT NULL,motion INTEGER NOT NULL,compact INTEGER NOT NULL,probes INTEGER NOT NULL CHECK(probes IN (5,10,20)));").map_err(|_|DB)?;
    db.execute(
        "INSERT OR REPLACE INTO ui VALUES(1,?,?,?,?)",
        rusqlite::params![p.light, p.motion, p.compact, p.probes],
    )
    .map_err(|_| DB)?;
    Ok(())
}
pub fn save_ui(p: Appearance) -> Result<()> {
    let dest = location()?;
    std::fs::create_dir_all(dest.parent().ok_or(DB)?).map_err(|_| DB)?;
    write_ui(&connect(&dest)?, p)
}
pub fn port() -> Result<u16> {
    let p = location()?;
    if !p.try_exists().map_err(|_| DB)? {
        return Ok(0);
    }
    read_port(&connect(&p)?)
}
fn read_port(db: &Connection) -> Result<u16> {
    use rusqlite::OptionalExtension;
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='preferences' AND type='table')",
            [],
            |r| r.get(0),
        )
        .map_err(|_| DB)?;
    if !exists {
        return Ok(0);
    }
    db.query_row("SELECT port FROM preferences WHERE id=1", [], |r| r.get(0))
        .optional()
        .map(|n| n.unwrap_or(0))
        .map_err(|_| DB)
}
fn write_port(db: &Connection, n: u16) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS preferences(id INTEGER PRIMARY KEY CHECK(id=1),port INTEGER NOT NULL CHECK(port BETWEEN 0 AND 65535));").map_err(|_|DB)?;
    db.execute(
        "INSERT OR REPLACE INTO preferences(id,port) VALUES(1,?)",
        [n],
    )
    .map_err(|_| DB)?;
    Ok(())
}
pub fn set_port(n: u16) -> Result<()> {
    let dest = location()?;
    std::fs::create_dir_all(dest.parent().ok_or(DB)?).map_err(|_| DB)?;
    write_port(&connect(&dest)?, n)
}
fn parse_link(link: &str) -> Result<Profile> {
    if link.len() > 8192
        || link.chars().any(char::is_control)
        || ![
            "ss://",
            "vmess://",
            "vless://",
            "wg://",
            "wireguard://",
            "socks://",
            "socks5://",
            "trojan://",
            "http://",
            "https://",
            "httpproxy://",
            "httpsproxy://",
        ]
        .iter()
        .any(|prefix| link.starts_with(prefix))
    {
        return Err("لینک پروفایل معتبر نیست");
    }
    import::profiles(link, "Imported")?.pop().ok_or(BAD)
}
fn save_link(db: &mut Connection, s: &Snapshot, mut p: Profile) -> Result<Profile> {
    if save(db, s, std::slice::from_ref(&p))? != 1 {
        return Err("این پروفایل قبلاً اضافه شده است");
    }
    p.id = -db.last_insert_rowid();
    Ok(p)
}
pub fn import_link(s: &Snapshot, link: &str) -> Result<Profile> {
    let p = parse_link(link)?;
    let dest = location()?;
    std::fs::create_dir_all(dest.parent().ok_or(DB)?).map_err(|_| DB)?;
    save_link(&mut connect(&dest)?, s, p)
}

pub fn import_file(s: &Snapshot, path: &Path) -> Result<usize> {
    let mut data = Zeroizing::new(String::new());
    std::fs::File::open(path)
        .map_err(|_| "Cannot open file")?
        .take(1024 * 1024 + 1)
        .read_to_string(&mut data)
        .map_err(|_| "Expected UTF-8")?;
    if data.len() > 1024 * 1024 {
        return Err("File exceeds 1 MiB");
    }
    let batch = import::profiles(
        &data,
        path.file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("Imported"),
    )?;
    let dest = location()?;
    std::fs::create_dir_all(dest.parent().ok_or(DB)?).map_err(|_| DB)?;
    save(&mut connect(&dest)?, s, batch)
}
pub struct LocalPeer {
    pub(crate) addr: std::net::SocketAddrV4,
    profile: i64,
    fingerprint: String,
    guid: String,
    gateway: String,
}
impl LocalPeer {
    pub fn candidate(
        p: &Profile,
        link: &crate::egress::Egress,
        addr: std::net::SocketAddrV4,
    ) -> Result<Self> {
        if p.protocol != "wireguard" || addr.port() == 0 {
            return Err("Invalid local WireGuard peer");
        }
        let nic = link
            .binding
            .as_ref()
            .ok_or("Select a physical interface first")?;
        let gateway =
            windows::lan_key(nic.index(), *addr.ip()).ok_or("Peer is not on the selected LAN")?;
        Ok(Self {
            profile: p.id,
            addr,
            fingerprint: p.fingerprint(),
            guid: nic.id().to_owned(),
            gateway,
        })
    }
    pub fn remember(&self, stats: &crate::tunnel::Counters) -> Result<()> {
        if stats.read()[2] == 0 || stats.read()[3] == 0 || stats.failure().is_some() {
            return Err("No authenticated WireGuard traffic");
        }
        let nic = crate::uplink::Binding::from_guid(&self.guid)?;
        if windows::lan_key(nic.index(), *self.addr.ip()).as_ref() != Some(&self.gateway) {
            return Err("Network changed");
        }
        let mut bytes = Zeroizing::new(
            serde_json::to_vec(&(
                "DigiThronePeer1",
                self.profile,
                &self.fingerprint,
                &self.guid,
                &self.gateway,
                self.addr,
            ))
            .map_err(|_| DB)?,
        );
        let blob = seal(&mut bytes)?;
        let dest = location()?;
        std::fs::create_dir_all(dest.parent().ok_or(DB)?).map_err(|_| DB)?;
        connect(&dest)?
            .execute(
                "INSERT OR REPLACE INTO local_peer(profile,adapter,payload) VALUES(?,?,?)",
                rusqlite::params![self.profile, &self.guid, blob],
            )
            .map_err(|_| DB)?;
        Ok(())
    }
    pub(crate) fn read(p: &Profile, link: &crate::egress::Egress) -> Result<Option<Self>> {
        use rusqlite::OptionalExtension;
        let Some(nic) = link.binding.as_ref() else {
            return Ok(None);
        };
        let path = location()?;
        if !path.try_exists().map_err(|_| DB)? {
            return Ok(None);
        }
        let blob: Option<Vec<u8>> = connect(&path)?
            .query_row(
                "SELECT payload FROM local_peer WHERE profile=? AND adapter=?",
                rusqlite::params![p.id, nic.id()],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| DB)?;
        let Some(blob) = blob else { return Ok(None) };
        let (hash, body) = blob.split_at_checked(32).ok_or(BAD)?;
        if hash != &Sha256::digest(body)[..] {
            return Err(BAD);
        }
        let raw = windows::unprotect(body.to_vec())?;
        let (tag, profile, fingerprint, guid, gateway, addr): (
            String,
            i64,
            String,
            String,
            String,
            std::net::SocketAddrV4,
        ) = serde_json::from_slice(&raw).map_err(|_| BAD)?;
        if tag != "DigiThronePeer1" || p.id != profile || nic.id() != guid {
            return Err(BAD);
        }
        if p.fingerprint() != fingerprint
            || windows::lan_key(nic.index(), *addr.ip()).as_ref() != Some(&gateway)
        {
            return Ok(None);
        }
        Ok(Some(Self {
            profile,
            fingerprint,
            guid,
            gateway,
            addr,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn single_link_import_is_local_and_rejects_duplicates() {
        let link = "vless://11111111-2222-4333-8444-555555555555@localhost:443?security=tls#demo";
        let mut db = connect(Path::new(":memory:")).unwrap();
        let mut s = blank();
        assert!(parse_link("https://example.invalid").is_err());
        assert!(parse_link(&format!("{link}\n{link}")).is_err());
        let mut existing = parse_link(link).unwrap();
        existing.id = -(1i64 << 49);
        s.profiles.insert(existing.id, existing);
        assert!(save_link(&mut db, &s, parse_link(link).unwrap()).is_err());
        s.profiles.clear();
        let added = save_link(&mut db, &s, parse_link(link).unwrap()).unwrap();
        assert!(added.id < 0);
        assert!(save_link(&mut db, &s, parse_link(link).unwrap()).is_err());
        add_local(&mut s, &db).unwrap();
        assert_eq!(s.profiles.len(), 1);
        assert_eq!(s.profiles[&added.id].fingerprint(), added.fingerprint());
    }
    #[test]
    fn appearance_round_trip() {
        let db = connect(Path::new(":memory:")).unwrap();
        assert!(read_ui(&db).unwrap().is_none());
        let p = Appearance {
            light: true,
            compact: true,
            motion: false,
            probes: 20,
        };
        write_ui(&db, p).unwrap();
        assert!(write_ui(&db, Appearance { probes: 0, ..p }).is_err());
        assert!(read_ui(&db).unwrap() == Some(p));
    }
    #[test]
    fn preferences_and_removal_are_isolated() {
        let mut db = connect(Path::new(":memory:")).unwrap();
        assert_eq!(read_port(&db).unwrap(), 0);
        write_port(&db, 10808).unwrap();
        assert_eq!(read_port(&db).unwrap(), 10808);
        let mut s = blank();
        let batch = import::profiles(
            "vless://11111111-2222-4333-8444-555555555555@localhost:443?security=tls",
            "test",
        )
        .unwrap();
        assert_eq!(save(&mut db, &s, batch).unwrap(), 1);
        add_local(&mut s, &db).unwrap();
        let p = s.profiles.get_mut(&-1).unwrap();
        set_pin(&mut db, p, Some(("device-id", "test nic"))).unwrap();
        assert_eq!(get_pins(&db).unwrap()[&p.id].1, "device-id");
        assert!(set_pin(&mut db, p, Some(("", "alias"))).is_err());
        assert_eq!(get_pins(&db).unwrap()[&p.id].1, "device-id");
        p.id = 1;
        assert!(remove(&mut db, p).is_err());
        p.id = -1;
        p.name = "other".into();
        assert!(remove(&mut db, p).is_err());
        p.name = "test".into();
        remove(&mut db, p).unwrap();
        assert!(get_pins(&db).unwrap().is_empty());
        assert!(remove(&mut db, p).is_err());
        assert_eq!(read_port(&db).unwrap(), 10808);
        write_port(&db, 0).unwrap();
        assert_eq!(read_port(&db).unwrap(), 0);
    }
    #[test]
    fn encrypted_import_is_atomic_and_deduplicated() {
        let mut db = connect(Path::new(":memory:")).unwrap();
        let mut s = blank();
        crate::routing::Router::from_snapshot(&s, Path::new(".")).unwrap();
        let batch = || {
            import::profiles("vless://11111111-2222-4333-8444-555555555555@localhost:443?security=tls#synthetic-marker","test").unwrap()
        };
        assert_eq!(save(&mut db, &s, batch()).unwrap(), 1);
        assert_eq!(save(&mut db, &s, batch()).unwrap(), 0);
        let mut bytes: Vec<u8> = db
            .query_row("SELECT payload FROM profiles", [], |r| r.get(0))
            .unwrap();
        assert!(!bytes.windows(9).any(|s| s == b"synthetic"));
        add_local(&mut s, &db).unwrap();
        assert_eq!(s.profiles[&-1].name, "synthetic-marker");
        let original = bytes.clone();
        for index in [0, 42, bytes.len() - 1] {
            bytes = original.clone();
            bytes[index] ^= 1;
            db.execute("UPDATE profiles SET payload=?", [&bytes])
                .unwrap();
            assert!(add_local(&mut blank(), &db).is_err());
        }
        bytes.truncate(20);
        db.execute("UPDATE profiles SET payload=?", [bytes])
            .unwrap();
        assert!(add_local(&mut blank(), &db).is_err());
        assert!(save(&mut db, &blank(), batch()).is_err())
    }
}
