//! Same-account recovery points, independent of the installed Stable library.
use super::*;
use rusqlite::backup::{Backup, StepResult};
const MAGIC: &[u8] = b"DigiThrone/Rust/checkpoint/1\0";
const MAX: usize = 96 * 1024 * 1024;
const MISSING: &str = "هنوز نسخه‌ای برای بازیابی ذخیره نشده است";
#[derive(Copy, Clone)]
pub enum Action {
    Create,
    Restore,
    Undo,
}
fn archive(path: &Path) -> Result<Connection> {
    let db = Connection::open(path).map_err(|_| DB)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; CREATE TABLE IF NOT EXISTS checkpoints(slot INTEGER PRIMARY KEY CHECK(slot IN (1,2)), saved INTEGER NOT NULL, payload BLOB NOT NULL)").map_err(|_|DB)?;
    Ok(db)
}
fn encode(db: &Connection) -> Result<Vec<u8>> {
    let len: i64 = db
        .query_row(
            "SELECT page_size*page_count FROM pragma_page_size(),pragma_page_count()",
            [],
            |r| r.get(0),
        )
        .map_err(|_| BAD)?;
    if !(1..=MAX as i64).contains(&len) {
        return Err(BAD);
    }
    let bytes = db.serialize("main").map_err(|_| DB)?;
    if bytes.len() > MAX {
        return Err(BAD);
    }
    let mut raw = Zeroizing::new(Vec::with_capacity(MAGIC.len() + bytes.len()));
    raw.extend_from_slice(MAGIC);
    raw.extend_from_slice(&bytes);
    seal(&mut raw)
}
fn decode(blob: &[u8]) -> Result<Connection> {
    if blob.len() > MAX + 65536 {
        return Err(BAD);
    }
    let (sum, data) = blob.split_at_checked(32).ok_or(BAD)?;
    if sum != &Sha256::digest(data)[..] {
        return Err(BAD);
    }
    let raw = windows::unprotect(data.to_vec())?;
    let bytes = raw.strip_prefix(MAGIC).ok_or(BAD)?;
    if bytes.len() > MAX || !bytes.starts_with(b"SQLite format 3\0") {
        return Err(BAD);
    }
    let mut db = Connection::open_in_memory().map_err(|_| DB)?;
    db.deserialize_read_exact("main", bytes, bytes.len(), false)
        .map_err(|_| BAD)?;
    db.execute_batch("PRAGMA trusted_schema=OFF")
        .map_err(|_| BAD)?;
    let result: String = db
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(|_| BAD)?;
    if result != "ok" {
        return Err(BAD);
    }
    // Restoring an old URL must never implicitly resume a scheduled request.
    db.execute("DELETE FROM hourly", []).map_err(|_| BAD)?;
    let mut view = match frozen(&db)? {
        Some(s) => s,
        None if windows::path()?.try_exists().map_err(|_| BAD)? => windows::installed()?,
        None => blank(),
    };
    add_local(&mut view, &db)?;
    restore_split(&db, &mut view)?;
    route::restore(&db, &mut view)?;
    feeds::overlay(&db, &mut view)?;
    get_pins(&db)?;
    read_ui(&db)?;
    read_port(&db)?;
    tuning::read(&db)?;
    names::read(&db)?;
    Ok(db)
}
fn store(db: &Connection, vault: &Connection, slot: i64) -> Result<()> {
    let blob = encode(db)?;
    decode(&blob)?;
    vault
        .execute(
            "INSERT OR REPLACE INTO checkpoints VALUES(?,unixepoch(),?)",
            rusqlite::params![slot, blob],
        )
        .map_err(|_| DB)?;
    Ok(())
}
fn apply(db: &mut Connection, vault: &Connection, action: Action) -> Result<()> {
    use rusqlite::OptionalExtension;
    let slot = match action {
        Action::Create => return store(db, vault, 1),
        Action::Restore => 1,
        Action::Undo => 2,
    };
    let bytes: Vec<u8> = vault
        .query_row(
            "SELECT payload FROM checkpoints WHERE slot=? AND length(payload)<=?",
            rusqlite::params![slot, (MAX + 65536) as i64],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| BAD)?
        .ok_or(MISSING)?;
    let source = decode(&bytes)?;
    if slot == 1 {
        store(db, vault, 2)?;
    }
    // A single SQLite backup step commits only after every page is copied.
    // Busy, locked and partial writes are rolled back when the handle is dropped.
    let handle = Backup::new(&source, db).map_err(|_| DB)?;
    match handle.step(-1).map_err(|_| DB)? {
        StepResult::Done => Ok(()),
        _ => Err(DB),
    }
}
pub fn run(action: Action) -> Result<()> {
    let path = location()?;
    std::fs::create_dir_all(path.parent().ok_or(DB)?).map_err(|_| DB)?;
    let vault = archive(&path.with_file_name("recovery-v1.sqlite"))?;
    apply(&mut connect(&path)?, &vault, action)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_undo_and_corruption() {
        let mut db = connect(Path::new(":memory:")).unwrap();
        let vault = archive(Path::new(":memory:")).unwrap();
        assert!(apply(&mut db, &vault, Action::Undo).is_err());
        write_port(&db, 18081).unwrap();
        let link =
            "vless://11111111-2222-4333-8444-555555555555@localhost:443?security=tls#example";
        let p = save_link(&mut db, &blank(), parse_link(link).unwrap()).unwrap();
        db.execute("INSERT INTO hourly VALUES(12,x'00')", [])
            .unwrap();
        apply(&mut db, &vault, Action::Create).unwrap();
        write_port(&db, 18082).unwrap();
        remove(&mut db, &p).unwrap();
        apply(&mut db, &vault, Action::Restore).unwrap();
        assert_eq!(read_port(&db).unwrap(), 18081);
        let mut s = blank();
        add_local(&mut s, &db).unwrap();
        assert_eq!(s.profiles.len(), 1);
        assert_eq!(
            db.query_row("SELECT count(*) FROM hourly", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        apply(&mut db, &vault, Action::Undo).unwrap();
        assert_eq!(read_port(&db).unwrap(), 18082);
        let mut s = blank();
        add_local(&mut s, &db).unwrap();
        assert!(s.profiles.is_empty());
        vault
            .execute(
                "UPDATE checkpoints SET payload=zeroblob(128) WHERE slot=1",
                [],
            )
            .unwrap();
        assert!(apply(&mut db, &vault, Action::Restore).is_err());
        assert_eq!(read_port(&db).unwrap(), 18082);
    }
}
