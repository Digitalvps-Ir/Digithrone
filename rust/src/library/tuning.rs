//! Rust-specific network preferences. Never update the imported v3 store.
use super::{BAD, Connection, DB, Result, connect, location};
use rusqlite::OptionalExtension;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuning {
    pub mtu: u16,
    pub workers: u8,
    pub timeout_ms: u16,
}
impl Default for Tuning {
    fn default() -> Self {
        Self {
            mtu: 1500,
            workers: 4,
            timeout_ms: 1100,
        }
    }
}
impl Tuning {
    pub fn checked(self) -> Result<Self> {
        if !(1280..=1500).contains(&self.mtu) {
            return Err("مقدار MTU باید بین ۱۲۸۰ و ۱۵۰۰ باشد");
        }
        if !(1..=16).contains(&self.workers) {
            return Err("تعداد آزمون‌های هم‌زمان باید بین ۱ و ۱۶ باشد");
        }
        if !(200..=5000).contains(&self.timeout_ms) {
            return Err("مهلت پینگ باید بین ۲۰۰ و ۵۰۰۰ میلی‌ثانیه باشد");
        }
        Ok(self)
    }
    pub fn load() -> Result<Self> {
        let path = location()?;
        if !path.try_exists().map_err(|_| DB)? {
            return Ok(Self::default());
        }
        read(&connect(&path)?)
    }
    pub fn save(self) -> Result<()> {
        self.checked()?;
        let path = location()?;
        std::fs::create_dir_all(path.parent().ok_or(DB)?).map_err(|_| DB)?;
        write(&connect(&path)?, self)
    }
}
pub(super) fn read(db: &Connection) -> Result<Tuning> {
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='network_v1' AND type='table')",
            [],
            |r| r.get(0),
        )
        .map_err(|_| BAD)?;
    if !exists {
        return Ok(Tuning::default());
    }
    db.query_row(
        "SELECT mtu,workers,timeout_ms FROM network_v1 WHERE id=1",
        [],
        |r| {
            Ok(Tuning {
                mtu: r.get(0)?,
                workers: r.get(1)?,
                timeout_ms: r.get(2)?,
            })
        },
    )
    .optional()
    .map_err(|_| BAD)?
    .unwrap_or_default()
    .checked()
}
fn write(db: &Connection, v: Tuning) -> Result<()> {
    v.checked()?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS network_v1(id INTEGER PRIMARY KEY CHECK(id=1),mtu INTEGER NOT NULL CHECK(mtu BETWEEN 1280 AND 1500),workers INTEGER NOT NULL CHECK(workers BETWEEN 1 AND 16),timeout_ms INTEGER NOT NULL CHECK(timeout_ms BETWEEN 200 AND 5000));").map_err(|_|DB)?;
    db.execute(
        "INSERT OR REPLACE INTO network_v1(id,mtu,workers,timeout_ms) VALUES(1,?,?,?)",
        [v.mtu, u16::from(v.workers), v.timeout_ms],
    )
    .map_err(|_| DB)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_libraries_and_invalid_values() {
        let db = Connection::open_in_memory().unwrap();
        assert_eq!(read(&db).unwrap(), Tuning::default());
        let v = Tuning {
            mtu: 1380,
            workers: 7,
            timeout_ms: 2200,
        };
        write(&db, v).unwrap();
        for bad in [
            Tuning { workers: 0, ..v },
            Tuning { workers: 17, ..v },
            Tuning { mtu: 9000, ..v },
            Tuning {
                timeout_ms: 199,
                ..v
            },
        ] {
            assert!(write(&db, bad).is_err());
            assert_eq!(read(&db).unwrap(), v);
        }
        db.execute_batch("PRAGMA ignore_check_constraints=ON;UPDATE network_v1 SET mtu=2")
            .unwrap();
        assert!(read(&db).is_err());
    }
}
