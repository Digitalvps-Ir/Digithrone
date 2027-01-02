//! Remember a route only while the same policy remains in the source snapshot.
use super::*;
use rusqlite::OptionalExtension;
fn identity(s: &Snapshot, id: i64) -> Result<String> {
    let route = s.routes.get(&id).ok_or(BAD)?;
    let document = Zeroizing::new(
        serde_json::to_vec(&(&route.name, &route.raw, &route.structured)).map_err(|_| BAD)?,
    );
    Ok(format!("{:x}", Sha256::digest(document.as_slice())))
}
fn write(db: &mut Connection, s: &Snapshot, id: i64) -> Result<()> {
    let mut raw = Zeroizing::new(
        serde_json::to_vec(&("DigiThroneRoute1", id, identity(s, id)?)).map_err(|_| DB)?,
    );
    let sealed = seal(&mut raw)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| DB)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS selected_route(id INTEGER PRIMARY KEY CHECK(id=1), protected BLOB NOT NULL)").map_err(|_|DB)?;
    tx.execute(
        "INSERT OR REPLACE INTO selected_route VALUES(1,?)",
        [sealed],
    )
    .map_err(|_| DB)?;
    tx.commit().map_err(|_| DB)
}
pub fn save(s: &Snapshot, id: i64) -> Result<()> {
    if s.settings.get("current_route_id") != Some(&id.to_string()) {
        return Err(BAD);
    }
    windows::router(s)?;
    let path = location()?;
    std::fs::create_dir_all(path.parent().ok_or(DB)?).map_err(|_| DB)?;
    write(&mut connect(&path)?, s, id)
}
pub(super) fn restore(db: &Connection, s: &mut Snapshot) -> Result<()> {
    let exists:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='selected_route' AND type='table')",[],|r|r.get(0)).map_err(|_|BAD)?;
    if !exists {
        return Ok(());
    }
    let Some(blob): Option<Vec<u8>> = db
        .query_row("SELECT protected FROM selected_route WHERE id=1", [], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|_| BAD)?
    else {
        return Ok(());
    };
    let (sum, bytes) = blob.split_at_checked(32).ok_or(BAD)?;
    if sum != &Sha256::digest(bytes)[..] {
        return Err(BAD);
    }
    let raw = windows::unprotect(bytes.to_vec())?;
    let (tag, id, hash): (String, i64, String) = serde_json::from_slice(&raw).map_err(|_| BAD)?;
    if tag != "DigiThroneRoute1" {
        return Err(BAD);
    }
    if identity(s, id).as_ref() == Ok(&hash) {
        s.settings.insert("current_route_id".into(), id.to_string());
    } else {
        // Fail closed until the user explicitly selects a new route.
        s.settings.remove("current_route_id");
        s.settings.insert("rust_route_review".into(), "true".into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changed_policy_is_not_reused_by_id() {
        let mut db = connect(Path::new(":memory:")).unwrap();
        let mut s = blank();
        write(&mut db, &s, 1).unwrap();
        s.settings.clear();
        restore(&db, &mut s).unwrap();
        assert_eq!(s.settings["current_route_id"], "1");
        s.routes.get_mut(&1).unwrap().raw = Some(json!({"final":-2}));
        restore(&db, &mut s).unwrap();
        assert!(!s.settings.contains_key("current_route_id"));
        assert_eq!(s.settings["rust_route_review"], "true");
    }
}
