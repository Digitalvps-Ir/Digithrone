//! Atomic local edits. Never write into a subscription or the Stable archive.
use super::*;
use crate::profile_edit::{self, Fields};
fn write(
    db: &mut Connection,
    source: &Snapshot,
    expected: &Profile,
    fields: &Fields,
) -> Result<i64> {
    let mut p = profile_edit::apply(expected, fields)?;
    let local = profile_edit::local(expected.id);
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| DB)?;
    let mut snapshot = blank();
    add_local(&mut snapshot, &tx)?;
    let current = if local { &snapshot } else { source };
    if current
        .profiles
        .get(&expected.id)
        .is_none_or(|v| v.fingerprint() != expected.fingerprint())
    {
        return Err("پروفایل تغییر کرده است. فهرست را بازخوانی کنید");
    }
    if snapshot
        .profiles
        .values()
        .chain(
            source
                .profiles
                .values()
                .filter(|v| !profile_edit::local(v.id)),
        )
        .any(|v| v.id != p.id && v.outbound == p.outbound)
    {
        return Err("این پروفایل قبلاً اضافه شده است");
    }
    let mut body = Zeroizing::new(
        serde_json::to_vec(&("DigiThroneLocal1", &p.name, &p.protocol, &*p.outbound))
            .map_err(|_| DB)?,
    );
    let payload = seal(&mut body)?;
    if local {
        if tx
            .execute(
                "UPDATE profiles SET payload=? WHERE id=?",
                rusqlite::params![payload, -p.id],
            )
            .map_err(|_| DB)?
            != 1
        {
            return Err(DB);
        }
        tx.execute("DELETE FROM local_peer WHERE profile=?", [p.id])
            .map_err(|_| DB)?;
    } else {
        tx.execute("INSERT INTO profiles(payload) VALUES (?)", [payload])
            .map_err(|_| DB)?;
        p.id = -tx.last_insert_rowid();
    }
    if let Some((hash, guid, name)) = get_pins(&tx)?.get(&expected.id) {
        if *hash != expected.fingerprint() {
            return Err("کارت شبکهٔ ثبت‌شده نیاز به بررسی دارد");
        }
        let mut plain = Zeroizing::new(
            serde_json::to_vec(&("DigiThronePin1", p.id, p.fingerprint(), guid, name))
                .map_err(|_| DB)?,
        );
        tx.execute(
            "INSERT OR REPLACE INTO pins(profile,envelope) VALUES(?,?)",
            rusqlite::params![p.id, seal(&mut plain)?],
        )
        .map_err(|_| DB)?;
    }
    let mut check = blank();
    add_local(&mut check, &tx)?;
    if check
        .profiles
        .get(&p.id)
        .is_none_or(|v| v.fingerprint() != p.fingerprint())
    {
        return Err(DB);
    }
    tx.commit().map_err(|_| DB)?;
    Ok(p.id)
}
pub fn save_changes(s: &Snapshot, id: i64, fields: &Fields) -> Result<i64> {
    let path = location()?;
    std::fs::create_dir_all(path.parent().ok_or(DB)?).map_err(|_| DB)?;
    write(
        &mut connect(&path)?,
        s,
        s.profiles.get(&id).ok_or(BAD)?,
        fields,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_copy_local_edit_preserves_pin_and_rejects_stale_writes() {
        let mut db = connect(Path::new(":memory:")).unwrap();
        let mut source = blank();
        let mut base = parse_link(
            "vless://11111111-2222-4333-8444-555555555555@localhost:443?security=tls#example",
        )
        .unwrap();
        base.id = 99;
        source.profiles.insert(99, base);
        let base = &source.profiles[&99];
        let mut f = profile_edit::read(base).unwrap();
        f.port = 8443;
        let id = write(&mut db, &source, base, &f).unwrap();
        assert!(profile_edit::local(id));
        assert_eq!(profile_edit::read(base).unwrap().port, 443);
        assert!(write(&mut db, &source, base, &f).is_err());
        let mut local = blank();
        add_local(&mut local, &db).unwrap();
        let before = &local.profiles[&id];
        set_pin(&mut db, before, Some(("adapter-1", "Test"))).unwrap();
        f.name = "نمونه".into();
        assert_eq!(write(&mut db, &source, before, &f).unwrap(), id);
        assert!(write(&mut db, &source, before, &f).is_err());
        let mut after = blank();
        add_local(&mut after, &db).unwrap();
        assert_eq!(after.profiles[&id].name, f.name);
        assert_eq!(
            get_pins(&db).unwrap()[&id].0,
            after.profiles[&id].fingerprint()
        );
    }
}
