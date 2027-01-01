//! Only explicit file imports go into our own per-user store. Never update v3.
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
        name: "LAN direct".into(),
        raw: Some(
            json!({"final":-1,"rules":[{"action":"route","ip_is_private":true,"outbound":-2}]}),
        ),
        rule_count: 1,
    };
    Snapshot {
        profiles: BTreeMap::new(),
        groups: BTreeMap::new(),
        routes: BTreeMap::from([(1, route)]),
        settings: BTreeMap::from([("current_route_id".into(), "1".into())]),
        workspace: json!({}),
        preferences: json!({}),
    }
}
fn location() -> Result<PathBuf> {
    Ok(PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(DB)?)
        .join("DigiThroneRust")
        .join("local-v1.sqlite"))
}
fn connect(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path).map_err(|_| DB)?;
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; CREATE TABLE IF NOT EXISTS profiles(id INTEGER PRIMARY KEY AUTOINCREMENT, payload BLOB NOT NULL);").map_err(|_|DB)?;
    Ok(conn)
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
pub fn load() -> Result<Snapshot> {
    let mut s = if windows::path()?
        .try_exists()
        .map_err(|_| "Cannot check v3 store")?
    {
        windows::installed()?
    } else {
        blank()
    };
    let path = location()?;
    if path.try_exists().map_err(|_| BAD)? {
        add_local(&mut s, &connect(&path)?)?
    }
    Ok(s)
}
fn save(db: &mut Connection, source: &Snapshot, profiles: Vec<Profile>) -> Result<usize> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| DB)?;
    let mut local = blank();
    add_local(&mut local, &tx)?;
    let mut seen: std::collections::BTreeSet<_> = source
        .profiles
        .values()
        .filter(|v| v.id >= 0)
        .chain(local.profiles.values())
        .map(|p| p.outbound.as_str())
        .collect();
    let mut count = 0;
    for p in &profiles {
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
#[cfg(test)]
mod tests {
    use super::*;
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
        p.id = 1;
        assert!(remove(&mut db, p).is_err());
        p.id = -1;
        p.name = "other".into();
        assert!(remove(&mut db, p).is_err());
        p.name = "test".into();
        remove(&mut db, p).unwrap();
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
