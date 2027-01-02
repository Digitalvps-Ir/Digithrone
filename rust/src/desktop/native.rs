//! Windows owns the phonebook, secrets and authentication dialog. Never modify
//! a production profile from a subscription. Never hang up an unowned RAS handle.
use super::*;
use std::{
    fs::File,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::PathBuf,
};
use windows_sys::Win32::{NetworkManagement::Rras::*, System::Registry::*};

const ERROR: &str = "خواندن اطلاعات VPN ویندوز ممکن نیست";
const BLOCKED: &str = "ابتدا تونل، پروکسی ویندوز و اتصال VPN دیگر را متوقف کنید";
const OWNERSHIP: &str = "مالکیت اتصال تأیید نشد. وضعیت VPN را در ویندوز بررسی کنید";
const POLICY: &str = "پروفایل قابل استفاده نیست. نوع ثابت VPN و رمزگذاری اجباری را بررسی کنید";
#[derive(PartialEq, Eq, Clone)]
struct Entry {
    name: String,
    host: String,
    kind: &'static str,
    id: u128,
    flags: [u32; 3],
}
struct Identity {
    handle: HRASCONN,
    correlation: u128,
    entry: u128,
}
pub(super) struct Session {
    _exclusive: File,
    id: Identity,
}
fn guid(g: windows_sys::core::GUID) -> u128 {
    ((g.data1 as u128) << 96)
        | ((g.data2 as u128) << 80)
        | ((g.data3 as u128) << 64)
        | (u64::from_be_bytes(g.data4) as u128)
}
fn directory(local: bool) -> Result<PathBuf> {
    let d = std::env::var_os(if local { "LOCALAPPDATA" } else { "APPDATA" })
        .map(PathBuf::from)
        .ok_or(ERROR)?;
    if !d.is_absolute() {
        return Err(ERROR);
    }
    Ok(d)
}
fn book(create: bool) -> Result<Vec<u16>> {
    let dir = directory(false)?.join(r"Microsoft\Network\Connections\Pbk");
    if create {
        std::fs::create_dir_all(&dir).map_err(|_| ERROR)?
    }
    let path = dir.join("rasphone.pbk");
    if !create && !path.is_file() {
        return Err("ابتدا یک پروفایل شخصی VPN بسازید");
    }
    Ok(path.as_os_str().encode_wide().chain([0]).collect())
}
fn text(raw: &[u16]) -> Option<String> {
    let value = String::from_utf16(&raw[..raw.iter().position(|v| *v == 0)?]).ok()?;
    (!value.is_empty()
        && !value
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')))
    .then_some(value)
}
fn protocol(p: &RASENTRYW) -> Option<&'static str> {
    if p.dwType != RASET_Vpn
        || ![ET_Require, ET_RequireMax].contains(&p.dwEncryptionType)
        || p.dwfOptions
            & (RASEO_RequirePAP
                | RASEO_RequireSPAP
                | RASEO_RequireCHAP
                | RASEO_RequireMsCHAP
                | RASEO_UseLogonCredentials
                | RASEO_CustomScript)
            != 0
        || p.dwfOptions2 & (RASEO2_ReconnectIfDropped | RASEO2_DisableIKENameEkuCheck) != 0
        || p.szScript[0] != 0
        || p.szPrerequisiteEntry[0] != 0
        || p.szPrerequisitePbk[0] != 0
        || p.szAutodialDll[0] != 0
        || p.szCustomDialDll[0] != 0
    {
        return None;
    }
    if p.dwVpnStrategy == VS_L2tpOnly {
        Some("L2TP/IPsec")
    } else if p.dwVpnStrategy == VS_Ikev2Only {
        Some("IKEv2")
    } else if p.dwVpnStrategy == VS_PptpOnly && p.dwfOptions & RASEO_RequireMsCHAP2 != 0 {
        Some("PPTP")
    } else {
        None
    }
}
fn entries(path: &[u16]) -> Result<Vec<Entry>> {
    let mut list = vec![RASENTRYNAMEW::default(); 512];
    list[0].dwSize = size_of::<RASENTRYNAMEW>() as u32;
    let mut size = std::mem::size_of_val(list.as_slice()) as u32;
    let mut count = 0;
    let rc = unsafe {
        RasEnumEntriesW(
            null(),
            path.as_ptr(),
            list.as_mut_ptr(),
            &mut size,
            &mut count,
        )
    };
    if rc != 0 || count as usize > list.len() {
        return Err(ERROR);
    }
    let mut entries = Vec::new();
    for row in &list[..count as usize] {
        if row.dwFlags & 1 != 0 {
            continue;
        }
        let Some(name) = text(&row.szEntryName) else {
            continue;
        };
        let mut data = vec![RASENTRYW::default(); 4];
        let mut n = std::mem::size_of_val(data.as_slice()) as u32;
        data[0].dwSize = size_of::<RASENTRYW>() as u32;
        if unsafe {
            RasGetEntryPropertiesW(
                path.as_ptr(),
                row.szEntryName.as_ptr(),
                data.as_mut_ptr(),
                &mut n,
                null_mut(),
                null_mut(),
            )
        } != 0
        {
            continue;
        }
        let p = &data[0];
        let Some(kind) = protocol(p) else { continue };
        let Some(host) = text(&p.szLocalPhoneNumber) else {
            continue;
        };
        if guid(p.guidId) == 0 || digithrone::profile_edit::valid_host(&host).is_err() {
            continue;
        }
        entries.push(Entry {
            name,
            host,
            kind,
            id: guid(p.guidId),
            flags: [p.dwfOptions, p.dwfOptions2, p.dwEncryptionType],
        })
    }
    Ok(entries)
}
fn connection() -> Result<Option<Identity>> {
    let mut c = RASCONNW {
        dwSize: size_of::<RASCONNW>() as u32,
        ..Default::default()
    };
    let mut size = c.dwSize;
    let mut count = 0;
    if unsafe { RasEnumConnectionsW(&mut c, &mut size, &mut count) } != 0 || count > 1 {
        return Err(BLOCKED);
    }
    if count == 0 {
        return Ok(None);
    }
    Ok(Some(Identity {
        handle: c.hrasconn,
        entry: guid(c.guidEntry),
        correlation: guid(c.guidCorrelationId),
    }))
}
pub(super) fn idle() -> Result<()> {
    if connection()?.is_some() {
        return Err(BLOCKED);
    }
    Ok(())
}
fn check(entry: &Entry) -> Result<()> {
    idle()?;
    if !digithrone::proxy::Lease::status()? || digithrone::routes::check_conflict().is_err() {
        return Err(BLOCKED);
    }
    digithrone::uplink::check_vpn_idle()?;
    if entry.kind == "L2TP/IPsec" {
        let mut flag = 0u32;
        let mut n = 4;
        let rc = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!("SYSTEM\\CurrentControlSet\\Services\\RasMan\\Parameters"),
                w!("ProhibitIpSec"),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&mut flag as *mut u32).cast(),
                &mut n,
            )
        };
        if !(rc == ERROR_FILE_NOT_FOUND || (rc == ERROR_SUCCESS && n == 4 && flag == 0)) {
            return Err(POLICY);
        }
    }
    Ok(())
}
fn create(hwnd: HWND) -> Result<&'static str> {
    let mut dlg = RASENTRYDLGW {
        dwSize: size_of::<RASENTRYDLGW>() as u32,
        hwndOwner: hwnd,
        dwFlags: RASEDFLAG_NewEntry | RASEDFLAG_NewTunnelEntry,
        ..Default::default()
    };
    let path = book(true)?;
    if unsafe { RasEntryDlgW(path.as_ptr(), null(), &mut dlg) } == 0 {
        return if dlg.dwError == 0 {
            Ok("ساخت پروفایل لغو شد")
        } else {
            Err(ERROR)
        };
    }
    let name = text(&dlg.szEntry).ok_or(ERROR)?;
    if !entries(&path)?.iter().any(|v| v.name == name) {
        return Err("پروفایل در ویندوز ذخیره شد اما سیاست اتصال را ندارد");
    }
    Ok("پروفایل شخصی ویندوز ذخیره شد. اتصال خودکار خاموش است")
}

fn connect(hwnd: HWND) -> Result<Option<Session>> {
    let path = book(false)?;
    let choices = entries(&path)?;
    if choices.is_empty() {
        return Err(POLICY);
    }
    for entry in choices {
        check(&entry)?;
        let warning = if entry.kind == "PPTP" {
            "\nPPTP قدیمی و ناامن است. فقط برای آزمون استفاده شود.\n"
        } else {
            ""
        };
        let msg = format!(
            "{}   ·   {}\n{}\n{warning}\nاتصال ویندوز می‌تواند مسیر اینترنت و DNS را تغییر دهد و دسترسی از راه دور را قطع کند. اتصال برقرار شود؟\n\nبله برای اتصال، خیر برای مورد بعدی و لغو برای بازگشت",
            entry.kind, entry.name, entry.host
        );
        match unsafe {
            MessageBoxW(
                hwnd,
                wide(&msg).as_ptr(),
                w!("DigiThrone · Windows VPN"),
                MB_ICONWARNING | MB_YESNOCANCEL | MB_DEFBUTTON3 | MB_RTLREADING | MB_RIGHT,
            )
        } {
            IDYES => (),
            IDNO => continue,
            _ => return Ok(None),
        }
        let lock = directory(true)?.join("DigiThrone-network-v1.lock");
        let exclusive = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(lock)
            .map_err(|_| BLOCKED)?;
        if !entries(&path)?.contains(&entry) {
            return Err(POLICY);
        }
        check(&entry)?;
        let mut dlg = RASDIALDLG {
            dwSize: size_of::<RASDIALDLG>() as u32,
            hwndOwner: hwnd,
            ..Default::default()
        };
        if unsafe { RasDialDlgW(path.as_ptr(), wide(&entry.name).as_ptr(), null(), &mut dlg) } == 0
        {
            return if dlg.dwError == 0 {
                Ok(None)
            } else {
                Err("اتصال ویندوز انجام نشد. تنظیمات VPN را بررسی کنید")
            };
        }
        let id = connection()?.ok_or(OWNERSHIP)?;
        let mut state = RASCONNSTATUSW {
            dwSize: size_of::<RASCONNSTATUSW>() as u32,
            ..Default::default()
        };
        if id.entry != entry.id
            || id.correlation == 0
            || id.handle.is_null()
            || unsafe { RasGetConnectStatusW(id.handle, &mut state) } != 0
            || state.rasconnstate != RASCS_Connected
        {
            return Err(OWNERSHIP);
        }
        return Ok(Some(Session {
            _exclusive: exclusive,
            id,
        }));
    }
    Ok(None)
}
impl Identity {
    fn owns(&self, live: &Self) -> bool {
        !self.handle.is_null()
            && self.entry != 0
            && self.correlation != 0
            && self.handle == live.handle
            && self.entry == live.entry
            && self.correlation == live.correlation
    }
}
impl Session {
    fn stop(&self) -> Result<()> {
        if let Some(live) = connection()? {
            if !self.id.owns(&live) {
                return Err(OWNERSHIP);
            }
            if unsafe { RasHangUpW(live.handle) } != 0 {
                return Err("ویندوز قطع اتصال را نپذیرفت");
            }
        }
        Ok(())
    }
}
impl App {
    pub(super) fn refresh_native(&mut self) {
        if let Some(s) = &self.native
            && let Ok(live) = connection()
            && !live.is_some_and(|id| s.id.owns(&id))
        {
            self.native = None;
            self.status = "نشست قبلی VPN ویندوز پایان یافت".into()
        }
    }
    pub(super) fn native_action(&mut self, hwnd: HWND) -> Result<&'static str> {
        if self.index == 11
            && let Some(s) = &self.native
        {
            if unsafe {
                MessageBoxW(
                    hwnd,
                    w!("اتصال ویندوز این نشست قطع شود؟"),
                    w!("DigiThrone"),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_RTLREADING,
                )
            } != IDYES
            {
                return Ok("عملیات لغو شد");
            }
            s.stop()?;
            return Ok("درخواست قطع به ویندوز ارسال شد");
        }
        if self.in_use() || self.want_system || self.want_tun {
            return Err(BLOCKED);
        }
        if self.index == 10 {
            return create(hwnd);
        }
        self.native = connect(hwnd)?;
        if self.native.is_some() {
            Ok("نشست VPN ویندوز برقرار شد. عبور اینترنت را جداگانه بررسی کنید")
        } else {
            Ok("اتصالی برقرار نشد")
        }
    }
    pub(super) fn end_native(&mut self) {
        if let Some(s) = self.native.take() {
            let _ = s.stop();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phonebook_rejects_downgrades_and_command_hooks() {
        let mut p = RASENTRYW {
            dwType: RASET_Vpn,
            dwEncryptionType: ET_Require,
            dwfOptions: RASEO_RequireMsCHAP2,
            dwVpnStrategy: VS_PptpOnly,
            ..Default::default()
        };
        assert_eq!(protocol(&p), Some("PPTP"));
        for flag in [
            RASEO_UseLogonCredentials,
            RASEO_RequirePAP,
            RASEO_RequireSPAP,
            RASEO_CustomScript,
        ] {
            let bad = RASENTRYW {
                dwfOptions: p.dwfOptions | flag,
                ..p
            };
            assert_eq!(protocol(&bad), None)
        }
        p.dwVpnStrategy = VS_L2tpOnly;
        assert_eq!(protocol(&p), Some("L2TP/IPsec"));
        p.dwVpnStrategy = VS_Ikev2Only;
        assert_eq!(protocol(&p), Some("IKEv2"));
        p.dwVpnStrategy = VS_Ikev2First;
        assert_eq!(protocol(&p), None);
        p.dwVpnStrategy = VS_L2tpOnly;
        p.szScript[0] = 1;
        assert_eq!(protocol(&p), None)
    }
    #[test]
    fn never_disconnect_reused_handles_or_replaced_profiles() {
        let id = |entry, correlation| Identity {
            entry,
            correlation,
            handle: std::ptr::dangling_mut(),
        };
        assert!(id(11, 12).owns(&id(11, 12)));
        assert!(!id(11, 12).owns(&id(11, 13)));
        assert!(!id(11, 12).owns(&id(1, 12)));
        assert!(!id(11, 0).owns(&id(11, 0)));
    }
}
