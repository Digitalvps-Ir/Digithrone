//! Resolver preferences live in the Rust user's library only.
use super::{BAD, Connection, DB, Result, connect, location};
use crate::dns::Settings;
use rusqlite::OptionalExtension;
pub fn load() -> Result<Settings> {
    let path = location()?;
    if !path.try_exists().map_err(|_| DB)? {
        return Ok(Settings::default());
    }
    read(&connect(&path)?)
}
pub(super) fn read(db: &Connection) -> Result<Settings> {
    let mut v = Settings::default();
    let has: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='dns_v1' AND type='table')",
            [],
            |row| row.get(0),
        )
        .map_err(|_| BAD)?;
    if !has {
        return Ok(v);
    }
    let values: Option<[String; 6]> = db
        .query_row(
            "SELECT strategy,direct,bootstrap,remote,hosts,deadline FROM dns_v1 WHERE id=1",
            [],
            |row| {
                Ok([
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ])
            },
        )
        .optional()
        .map_err(|_| BAD)?;
    if let Some(fields) = values {
        for (i, field) in fields.iter().enumerate() {
            v.edit(i, field)?
        }
    }
    let has_options:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='dns_query_options' AND type='table')",[],|r|r.get(0)).map_err(|_|BAD)?;
    if has_options {
        let (filter, probe): (String, String) = db
            .query_row(
                "SELECT filter,probe FROM dns_query_options WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| BAD)?;
        v.edit(6, &filter)?;
        v.edit(7, &probe)?;
    }
    let has_cache:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='dns_cache_options' AND type='table')",[],|r|r.get(0)).map_err(|_|BAD)?;
    if has_cache {
        let limit: String = db
            .query_row(
                "SELECT capacity FROM dns_cache_options WHERE id=1",
                [],
                |r| r.get(0),
            )
            .map_err(|_| BAD)?;
        v.edit(8, &limit)?;
    }
    let has_domain: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='dns_policy' AND type='table')",
            [],
            |r| r.get(0),
        )
        .map_err(|_| BAD)?;
    if has_domain {
        let doc: String = db
            .query_row("SELECT options FROM dns_policy WHERE id=1", [], |r| {
                r.get(0)
            })
            .map_err(|_| BAD)?;
        let flags: [String; 4] = serde_json::from_str(&doc).map_err(|_| BAD)?;
        for (i, s) in flags.iter().enumerate() {
            v.edit(9 + i, s)?;
        }
    }
    Ok(v)
}
pub fn save(v: &Settings) -> Result<()> {
    let path = location()?;
    std::fs::create_dir_all(path.parent().ok_or(DB)?).map_err(|_| DB)?;
    write(&connect(&path)?, v)
}
fn write(db: &Connection, v: &Settings) -> Result<()> {
    let values = [
        v.value(0),
        v.value(1),
        v.value(2),
        v.value(3),
        v.value(4),
        v.value(5),
        v.value(6),
        v.value(7),
        v.value(8),
        v.value(9),
        v.value(10),
        v.value(11),
        v.value(12),
    ];
    let mut checked = Settings::default();
    for (i, s) in values.iter().enumerate() {
        checked.edit(i, s)?
    }
    if &checked != v {
        return Err(BAD);
    }
    let tx = db.unchecked_transaction().map_err(|_| DB)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS dns_v1(id INTEGER PRIMARY KEY CHECK(id=1),strategy TEXT NOT NULL,direct TEXT NOT NULL,bootstrap TEXT NOT NULL,remote TEXT NOT NULL,hosts TEXT NOT NULL,deadline TEXT NOT NULL);").map_err(|_|DB)?;
    tx.execute(
        "INSERT OR REPLACE INTO dns_v1(id,strategy,direct,bootstrap,remote,hosts,deadline) VALUES(1,?,?,?,?,?,?)",
        rusqlite::params_from_iter(&values[..6]),
    )
    .map_err(|_| DB)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS dns_query_options(id INTEGER PRIMARY KEY CHECK(id=1),filter TEXT NOT NULL,probe TEXT NOT NULL)").map_err(|_|DB)?;
    tx.execute(
        "INSERT OR REPLACE INTO dns_query_options(id,filter,probe) VALUES(1,?,?)",
        [&values[6], &values[7]],
    )
    .map_err(|_| DB)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS dns_cache_options(id INTEGER PRIMARY KEY CHECK(id=1),capacity TEXT NOT NULL)").map_err(|_|DB)?;
    tx.execute(
        "INSERT OR REPLACE INTO dns_cache_options(id,capacity) VALUES(1,?)",
        [&values[8]],
    )
    .map_err(|_| DB)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS dns_policy(id INTEGER PRIMARY KEY CHECK(id=1),options TEXT NOT NULL)").map_err(|_| DB)?;
    tx.execute(
        "INSERT OR REPLACE INTO dns_policy(id,options) VALUES (1,?)",
        [serde_json::to_string(&values[9..]).map_err(|_| BAD)?],
    )
    .map_err(|_| DB)?;
    tx.commit().map_err(|_| DB)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_and_corruption() {
        let db = Connection::open_in_memory().unwrap();
        let mut v = read(&db).unwrap();
        assert_eq!(v, Settings::default());
        for (i, s) in [
            "IPIfNonMatch",
            "tls://dns.example@192.0.2.1",
            "tcp://192.0.2.2:53",
            "https://dns.example@192.0.2.3/dns-query",
        ]
        .iter()
        .enumerate()
        {
            v.edit(i, s).unwrap()
        }
        write(&db, &v).unwrap();
        assert_eq!(v, read(&db).unwrap());
        db.execute_batch("DROP TABLE dns_query_options").unwrap();
        assert_eq!(v, read(&db).unwrap());
        db.execute_batch("DROP TABLE dns_cache_options").unwrap();
        assert_eq!(v, read(&db).unwrap());
        db.execute_batch("DROP TABLE dns_policy").unwrap();
        assert_eq!(v, read(&db).unwrap());
        for i in [9, 10, 12] {
            v.edit(i, "On").unwrap()
        }
        v.edit(8, "128").unwrap();
        v.edit(6, "AAAA").unwrap();
        v.edit(7, "192.0.2.1:5353").unwrap();
        write(&db, &v).unwrap();
        assert_eq!(v, read(&db).unwrap());
        db.execute_batch("UPDATE dns_cache_options SET capacity='99999'")
            .unwrap();
        assert!(read(&db).is_err());
        write(&db, &v).unwrap();
        db.execute_batch("UPDATE dns_v1 SET direct='broken'")
            .unwrap();
        assert!(read(&db).is_err());
        write(&db, &Settings::default()).unwrap();
        assert_eq!(Settings::default(), read(&db).unwrap())
    }
}
