//! Exclusive WinINet proxy ownership. Only claim an empty, direct connection.
//! Never change another client's server, auto-detection, PAC or bypass list.
use crate::store::Result;
#[derive(Clone, PartialEq, Eq)]
struct State {
    flags: u32,
    server: String,
}
const DIRECT: u32 = 1;
impl State {
    fn empty() -> Self {
        Self {
            flags: DIRECT,
            server: String::new(),
        }
    }
    fn local(port: u16) -> Self {
        Self {
            flags: DIRECT | 2,
            server: format!("127.0.0.1:{port}"),
        }
    }
}
trait Settings {
    fn read(&self) -> Result<State>;
    fn write(&mut self, state: &State) -> Result<()>;
}
fn release(settings: &mut impl Settings, port: u16) -> Result<bool> {
    let ours = State::local(port);
    if settings.read()? != ours {
        return Ok(false);
    }
    settings.write(&State::empty())?;
    if settings.read()? != State::empty() {
        return Err("بازیابی پروکسی ویندوز تأیید نشد");
    }
    Ok(true)
}
fn claim(settings: &mut impl Settings, port: u16) -> Result<()> {
    if port == 0 || settings.read()? != State::empty() {
        return Err("پروکسی یا تنظیمات خودکار دیگری فعال است");
    }
    let target = State::local(port);
    if settings.write(&target).is_err() || settings.read().ok() != Some(target) {
        release(settings, port)?;
        return Err("فعال‌سازی پروکسی ویندوز تأیید نشد");
    }
    Ok(())
}
const FILE_ERR: &str = "پروندهٔ بازیابی پروکسی در دسترس نیست یا در اختیار اجرای دیگری است";
/// The first two bytes preserve the old port format. An automatic cleanup
/// requires a full generation match. Old two-byte records are manual only.
fn decode(bytes: &[u8], expected: Option<u128>) -> Result<Option<u16>> {
    let (port, generation) = match bytes {
        [] => return Ok(None),
        [a, b] => (u16::from_be_bytes([*a, *b]), None),
        [a, b, tail @ ..] if tail.len() == 16 => (
            u16::from_be_bytes([*a, *b]),
            Some(u128::from_le_bytes(tail.try_into().map_err(|_| FILE_ERR)?)),
        ),
        _ => return Err(FILE_ERR),
    };
    if port == 0 {
        return Err(FILE_ERR);
    }
    if expected.is_some() && generation != expected {
        return Ok(None);
    }
    Ok(Some(port))
}
#[cfg(windows)]
mod watch;
#[cfg(windows)]
pub use watch::handle_invocation;
#[cfg(windows)]
mod native {
    use super::*;
    use std::{
        fs::{File, OpenOptions},
        io::{Read, Seek, Write},
        net::SocketAddr,
        os::windows::fs::OpenOptionsExt,
        path::PathBuf,
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::{Foundation::GlobalFree, Networking::WinInet::*};
    const FAIL: &str = "تنظیمات پروکسی ویندوز در دسترس نیست";
    struct Os;
    fn list(opts: &mut [INTERNET_PER_CONN_OPTIONW]) -> INTERNET_PER_CONN_OPTION_LISTW {
        INTERNET_PER_CONN_OPTION_LISTW {
            dwSize: size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
            pszConnection: null_mut(),
            dwOptionCount: opts.len() as u32,
            dwOptionError: 0,
            pOptions: opts.as_mut_ptr(),
        }
    }
    impl Settings for Os {
        fn read(&self) -> Result<State> {
            // SAFETY: the two requested option tags determine their union arms. WinINet
            // returns an owned NUL-terminated string which is released via GlobalFree.
            unsafe {
                let mut opts =
                    [INTERNET_PER_CONN_FLAGS, INTERNET_PER_CONN_PROXY_SERVER].map(|option| {
                        INTERNET_PER_CONN_OPTIONW {
                            dwOption: option,
                            ..Default::default()
                        }
                    });
                let mut l = list(&mut opts);
                let mut len = l.dwSize;
                let ok = InternetQueryOptionW(
                    null(),
                    INTERNET_OPTION_PER_CONNECTION_OPTION,
                    (&mut l as *mut INTERNET_PER_CONN_OPTION_LISTW).cast(),
                    &mut len,
                );
                let p = opts[1].Value.pszValue;
                let server = if p.is_null() {
                    String::new()
                } else {
                    let mut n = 0;
                    while n < 32768 && *p.add(n) != 0 {
                        n += 1
                    }
                    let v = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                    GlobalFree(p.cast());
                    v
                };
                if ok == 0 {
                    return Err(FAIL);
                }
                Ok(State {
                    server,
                    flags: opts[0].Value.dwValue,
                })
            }
        }
        fn write(&mut self, state: &State) -> Result<()> {
            let mut wide: Vec<_> = state.server.encode_utf16().chain([0]).collect();
            let mut opts = [
                INTERNET_PER_CONN_OPTIONW {
                    dwOption: INTERNET_PER_CONN_PROXY_SERVER,
                    Value: INTERNET_PER_CONN_OPTIONW_0 {
                        pszValue: wide.as_mut_ptr(),
                    },
                },
                INTERNET_PER_CONN_OPTIONW {
                    dwOption: INTERNET_PER_CONN_FLAGS,
                    Value: INTERNET_PER_CONN_OPTIONW_0 {
                        dwValue: state.flags,
                    },
                },
            ];
            let l = list(&mut opts);
            // SAFETY: options and their string remain live for the synchronous call.
            unsafe {
                if InternetSetOptionW(
                    null(),
                    INTERNET_OPTION_PER_CONNECTION_OPTION,
                    (&l as *const INTERNET_PER_CONN_OPTION_LISTW).cast(),
                    l.dwSize,
                ) == 0
                {
                    return Err(FAIL);
                }
                for code in [INTERNET_OPTION_SETTINGS_CHANGED, INTERNET_OPTION_REFRESH] {
                    InternetSetOptionW(null(), code, null(), 0);
                }
            }
            Ok(())
        }
    }
    fn file(create: bool) -> Result<Option<File>> {
        let dir =
            PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(FILE_ERR)?).join("DigiThroneRust");
        if create {
            std::fs::create_dir_all(&dir).map_err(|_| FILE_ERR)?
        }
        match OpenOptions::new()
            .create(create)
            .read(true)
            .write(true)
            .share_mode(0)
            .open(dir.join("proxy-owner-v1"))
        {
            Ok(f) => Ok(Some(f)),
            Err(e) if !create && e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            _ => Err(FILE_ERR),
        }
    }
    fn recover_file(f: &mut File, expected: Option<u128>) -> Result<bool> {
        let mut bytes = Vec::new();
        f.rewind().map_err(|_| FILE_ERR)?;
        f.take(19).read_to_end(&mut bytes).map_err(|_| FILE_ERR)?;
        let Some(port) = decode(&bytes, expected)? else {
            return Ok(false);
        };
        // Do not disable a replacement service that has reclaimed this exact port.
        // On conflict, leave the durable record for explicit review.
        let _reservation = if expected.is_some() {
            Some(
                std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
                    .map_err(|_| FILE_ERR)?,
            )
        } else {
            None
        };
        let restored = release(&mut Os, port)?;
        f.set_len(0).map_err(|_| FILE_ERR)?;
        Ok(restored)
    }
    pub(super) fn recover_generation(id: u128) -> Result<()> {
        if let Some(mut f) = file(false)? {
            recover_file(&mut f, Some(id))?;
        }
        Ok(())
    }
    pub struct Lease {
        guard: File,
        port: u16,
        monitor: watch::Watch,
    }
    impl Lease {
        pub fn status() -> Result<bool> {
            Ok(Os.read()? == State::empty())
        }
        pub fn recover() -> Result<bool> {
            match file(false)? {
                Some(mut f) => recover_file(&mut f, None),
                None => Ok(false),
            }
        }
        pub fn enable(addr: SocketAddr) -> Result<Self> {
            if addr.ip() != std::net::Ipv4Addr::LOCALHOST || addr.port() == 0 {
                return Err(FAIL);
            }
            let mut guard = file(true)?.ok_or(FILE_ERR)?;
            if guard.metadata().map_err(|_| FILE_ERR)?.len() != 0 {
                return Err("ابتدا پروکسی قبلی را بازیابی کنید");
            }
            if !Self::status()? {
                return Err("ویندوز پروکسی یا تنظیمات خودکار دارد. تغییری اعمال نشد");
            }
            let port = addr.port();
            let mut generation = [0u8; 16];
            getrandom::fill(&mut generation).map_err(|_| FILE_ERR)?;
            let monitor = watch::Watch::arm(u128::from_le_bytes(generation))?;
            let mut record = [0u8; 18];
            record[..2].copy_from_slice(&port.to_be_bytes());
            record[2..].copy_from_slice(&generation);
            guard
                .write_all(&record)
                .and_then(|_| guard.sync_all())
                .map_err(|_| FILE_ERR)?;
            if let Err(e) = claim(&mut Os, port) {
                if Os.read()? != State::local(port) {
                    guard.set_len(0).map_err(|_| FILE_ERR)?
                }
                return Err(e);
            }
            Ok(Self {
                guard,
                port,
                monitor,
            })
        }
        pub fn monitored(&mut self) -> bool {
            self.monitor.alive()
        }
        pub fn restore(&mut self) -> Result<()> {
            if self.port != 0 {
                release(&mut Os, self.port)?;
                self.guard.set_len(0).map_err(|_| FILE_ERR)?;
                self.port = 0;
            }
            Ok(())
        }
    }
    impl Drop for Lease {
        fn drop(&mut self) {
            let _ = self.restore();
        }
    }
}
#[cfg(windows)]
pub use native::Lease;
#[cfg(test)]
mod tests {
    use super::*;
    struct System(State, bool);
    impl Settings for System {
        fn read(&self) -> Result<State> {
            Ok(self.0.clone())
        }
        fn write(&mut self, s: &State) -> Result<()> {
            self.0 = s.clone();
            if std::mem::take(&mut self.1) {
                Err("failed after write")
            } else {
                Ok(())
            }
        }
    }
    #[test]
    fn only_a_matching_lease_can_be_recovered_automatically() {
        let p = 32001u16.to_be_bytes();
        let lease = [&p[..], &55u128.to_le_bytes()].concat();
        assert_eq!(decode(&lease, Some(55)), Ok(Some(32001)));
        assert_eq!(decode(&lease, Some(54)), Ok(None));
        assert_eq!(decode(&p, Some(55)), Ok(None));
        assert_eq!(decode(&p, None), Ok(Some(32001)));
        assert_eq!(decode(&lease, None), Ok(Some(32001)));
        assert_eq!(decode(&[], Some(55)), Ok(None));
        for n in 3..18 {
            assert!(decode(&lease[..n], None).is_err())
        }
        assert!(decode(&[0; 18], Some(0)).is_err());
        assert!(decode(&[1; 19], None).is_err());
        assert!(decode(&[1], None).is_err());
    }
    #[test]
    fn proxy_cycle() {
        let mut s = System(State::empty(), false);
        claim(&mut s, 50001).unwrap();
        assert!(release(&mut s, 50001).unwrap());
        assert!(s.0 == State::empty())
    }
    #[test]
    fn preserve_others() {
        for old in [
            State::local(1234),
            State {
                flags: 9,
                server: String::new(),
            },
            State {
                flags: 1,
                server: "saved".into(),
            },
        ] {
            let mut s = System(old.clone(), false);
            assert!(claim(&mut s, 50001).is_err());
            assert!(!release(&mut s, 50001).unwrap());
            assert!(s.0 == old)
        }
    }
    #[test]
    fn rollback_after_failed_write() {
        let mut s = System(State::empty(), true);
        assert!(claim(&mut s, 50001).is_err());
        assert!(s.0 == State::empty())
    }
}
