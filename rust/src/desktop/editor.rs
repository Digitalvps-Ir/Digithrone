//! Native modal editor with keyboard navigation, IME and screen-reader labels.
use super::*;
use digithrone::{
    library::edit::save_changes,
    profile_edit::{self, Fields},
};
struct Dialog {
    app: *const std::cell::RefCell<App>,
    id: i64,
    fingerprint: String,
    original: Fields,
    saved: Option<i64>,
}
unsafe fn put(hwnd: HWND, id: i32, text: &str) {
    unsafe {
        SetDlgItemTextW(hwnd, id, wide(text).as_ptr());
    }
}
unsafe fn field(hwnd: HWND, id: i32) -> String {
    let mut buffer = [0u16; 260];
    let length = unsafe { GetDlgItemTextW(hwnd, id, buffer.as_mut_ptr(), 260) };
    String::from_utf16_lossy(&buffer[..length as usize])
}
unsafe fn commit(hwnd: HWND, d: &Dialog) -> Result<i64> {
    let f = unsafe {
        Fields {
            name: field(hwnd, 1101),
            host: field(hwnd, 1102),
            port: field(hwnd, 1103)
                .parse()
                .map_err(|_| "پورت باید بین ۱ و ۶۵۵۳۵ باشد")?,
        }
    };
    let app = unsafe { &*d.app }
        .try_borrow()
        .map_err(|_| "برنامه مشغول است")?;
    if app.in_use()
        || app
            .db
            .profiles
            .get(&d.id)
            .is_none_or(|p| p.fingerprint() != d.fingerprint)
    {
        return Err("پروفایل تغییر کرده است. فهرست را بازخوانی کنید");
    }
    save_changes(&app.db, d.id, &f)
}
unsafe extern "system" fn dialog(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    // DialogBoxParamW runs synchronously. Its stack-owned Dialog lives through WM_NCDESTROY.
    unsafe {
        if msg == WM_INITDIALOG {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, lp);
            let d = &*(lp as *const Dialog);
            let local = profile_edit::local(d.id);
            SetWindowTextW(
                hwnd,
                wide(if local {
                    "ویرایش پروفایل"
                } else {
                    "ساخت نسخهٔ محلی"
                })
                .as_ptr(),
            );
            put(
                hwnd,
                1200,
                if local {
                    "تغییرات فقط در کتابخانهٔ محلی ذخیره می‌شوند"
                } else {
                    "برای ساخت نسخهٔ مستقل، نشانی یا پورت را تغییر دهید. پروفایل اصلی حفظ می‌شود"
                },
            );
            for (id, s) in [
                (1201, "نام پروفایل"),
                (1202, "نشانی سرور"),
                (1203, "پورت"),
                (2, "انصراف"),
            ] {
                put(hwnd, id, s)
            }
            put(
                hwnd,
                1,
                if local {
                    "ذخیره"
                } else {
                    "ذخیرهٔ نسخهٔ محلی"
                },
            );
            put(
                hwnd,
                1204,
                "فقط نشانی سرور مورد اعتماد را وارد کنید. اطلاعات ورود و تنظیمات TLS قبلی حفظ می‌شوند",
            );
            for (id, limit) in [(1101, 128), (1102, 253), (1103, 5)] {
                SendDlgItemMessageW(hwnd, id, EM_SETLIMITTEXT, limit, 0);
            }
            put(hwnd, 1101, &d.original.name);
            put(hwnd, 1102, &d.original.host);
            put(hwnd, 1103, &d.original.port.to_string());
            return 1;
        }
        if msg == WM_CLOSE || (msg == WM_COMMAND && wp as u16 == 2) {
            EndDialog(hwnd, 2);
            return 1;
        }
        if msg == WM_COMMAND && wp as u16 == 1 {
            let data = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Dialog;
            if !data.is_null() {
                match commit(hwnd, &*data) {
                    Ok(id) => {
                        (*data).saved = Some(id);
                        EndDialog(hwnd, 1);
                    }
                    Err(e) => put(hwnd, 1204, e),
                }
            }
            return 1;
        }
    }
    0
}
pub(super) unsafe fn show(
    hwnd: HWND,
    ptr: *const std::cell::RefCell<App>,
    visible: usize,
) -> Result<()> {
    let owner = unsafe { &*ptr };
    let mut a = owner.try_borrow_mut().map_err(|_| "برنامه مشغول است")?;
    if a.in_use() {
        return Err("ابتدا اتصال و آزمون‌ها را متوقف کنید");
    }
    let p = a
        .rows
        .get(a.index)
        .and_then(|id| a.db.profiles.get(id))
        .ok_or("ابتدا یک پروفایل انتخاب کنید")?;
    let mut d = Dialog {
        app: ptr,
        id: p.id,
        original: profile_edit::read(p)?,
        fingerprint: p.fingerprint(),
        saved: None,
    };
    a.modal = true;
    drop(a);
    let code = unsafe {
        DialogBoxParamW(
            GetModuleHandleW(null()),
            201usize as *const u16,
            hwnd,
            Some(dialog),
            (&raw mut d) as isize,
        )
    };
    let mut a = owner.try_borrow_mut().map_err(|_| "برنامه مشغول است")?;
    a.modal = false;
    if code == -1 {
        return Err("باز کردن ویرایشگر ممکن نشد");
    }
    if let Some(id) = d.saved {
        a.reload()?;
        if let Some(index) = a.rows.iter().position(|v| *v == id) {
            a.select(index, visible);
        }
        a.status = "پروفایل در کتابخانهٔ محلی ذخیره شد".into();
    }
    Ok(())
}
