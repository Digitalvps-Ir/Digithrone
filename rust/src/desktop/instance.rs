//! Keep one desktop writer per Rust library. An OS lock is released on process death.
use super::*;
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::path::Path;

fn claim(dir: &Path) -> std::io::Result<Option<File>> {
    std::fs::create_dir_all(dir)?;
    let handle = OpenOptions::new()
        .read(true)
        .write(true)
        .truncate(false)
        .create(true)
        .open(dir.join("desktop.lock"))?;
    match handle.try_lock() {
        Ok(()) => Ok(Some(handle)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}
pub(super) fn acquire() -> std::io::Result<Option<(File, Vec<u16>)>> {
    let root = std::env::var_os("LOCALAPPDATA").ok_or(std::io::ErrorKind::NotFound)?;
    let dir = Path::new(&root).join("DigiThroneRust");
    let handle = claim(&dir)?;
    let key = std::fs::canonicalize(&dir)?;
    let id = Sha256::digest(key.as_os_str().as_encoded_bytes());
    let name = wide(&format!("DigiThrone.Rust.Desktop.{id:x}"));
    if let Some(lock) = handle {
        return Ok(Some((lock, name)));
    }
    // The owner can still be initializing or exiting. Never start a second writer.
    unsafe {
        let hwnd = FindWindowW(name.as_ptr(), null());
        if !hwnd.is_null() {
            tray::show(hwnd);
        }
    }
    Ok(None)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusive_per_library_and_recoverable() {
        let dir = std::env::temp_dir().join(format!("dt-instance-{:x}", getrandom::u64().unwrap()));
        let other = dir.join("independent");
        let guard = claim(&dir).unwrap().unwrap();
        assert!(claim(&dir).unwrap().is_none());
        assert!(claim(&other).unwrap().is_some());
        drop(guard);
        assert!(claim(&dir).unwrap().is_some());
        for path in [&other, &dir] {
            std::fs::remove_file(path.join("desktop.lock")).unwrap();
            std::fs::remove_dir(path).unwrap();
        }
    }
}
