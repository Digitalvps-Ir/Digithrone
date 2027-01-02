//! Native modal editor with keyboard navigation, IME and screen-reader labels.
use super::view::{Colors, rgb};
use super::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED};
const HELP: &str = "فقط نشانی مورد اعتماد را وارد کنید. اطلاعات ورود و تنظیمات TLS حفظ می‌شوند";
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
    light: bool,
    invalid: std::cell::Cell<bool>,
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
            put(hwnd, 1204, HELP);
            // Keep the compact dialog centered over its owner at any DPI.
            let mut parent = RECT::default();
            let mut rect = RECT::default();
            if GetWindowRect(GetParent(hwnd), &mut parent) != 0
                && GetWindowRect(hwnd, &mut rect) != 0
            {
                let middle = |a: i32, b: i32, start: i32, end: i32| a + (b - a - (end - start)) / 2;
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    middle(parent.left, parent.right, rect.left, rect.right),
                    middle(parent.top, parent.bottom, rect.top, rect.bottom),
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            for (id, limit) in [(1101, 128), (1102, 253), (1103, 5)] {
                SendDlgItemMessageW(hwnd, id, EM_SETLIMITTEXT, limit, 0);
            }
            put(hwnd, 1101, &d.original.name);
            put(hwnd, 1102, &d.original.host);
            put(hwnd, 1103, &d.original.port.to_string());
            return 1;
        }
        let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Dialog;
        if let Some(d) = state.as_ref() {
            if msg == WM_COMMAND
                && (1101..=1103).contains(&(wp as u16))
                && wp >> 16 == EN_CHANGE as usize
                && d.invalid.replace(false)
            {
                put(hwnd, 1204, HELP);
            }
            if matches!(msg, WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT) {
                let colors = Colors::new(d.light);
                let dc = wp as HDC;
                let id = if msg == WM_CTLCOLORSTATIC {
                    GetDlgCtrlID(lp as HWND)
                } else {
                    0
                };
                let fg = match id {
                    1204 if d.invalid.get() => colors.accent,
                    1204 | 1200 => colors.muted,
                    _ => colors.fg,
                };
                let bg = if msg == WM_CTLCOLOREDIT {
                    colors.bg
                } else {
                    colors.panel
                };
                SetTextColor(dc, rgb(fg));
                SetBkColor(dc, rgb(bg));
                SetDCBrushColor(dc, rgb(bg));
                return GetStockObject(DC_BRUSH) as isize;
            }
            if msg == WM_DRAWITEM && lp != 0 && matches!(wp, 1 | 2) {
                let item = &*(lp as *const DRAWITEMSTRUCT);
                let dc = item.hDC;
                let c = Colors::new(d.light);
                let mut r = item.rcItem;
                let save = SaveDC(dc);
                let brush = GetStockObject(DC_BRUSH);
                SetDCBrushColor(dc, rgb(c.panel));
                FillRect(dc, &r, brush);
                let primary = wp == 1;
                let pressed = item.itemState & ODS_SELECTED != 0;
                let bg = if pressed {
                    c.selected
                } else if primary {
                    c.accent
                } else {
                    c.base
                };
                let fg = if pressed {
                    c.accent
                } else if primary {
                    c.bg
                } else {
                    c.fg
                };
                SelectObject(dc, brush);
                SelectObject(dc, GetStockObject(DC_PEN));
                SetDCBrushColor(dc, rgb(bg));
                SetDCPenColor(dc, rgb(if primary { c.accent } else { c.line }));
                let radius = (r.bottom - r.top) / 3;
                RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
                let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0);
                if font != 0 {
                    SelectObject(dc, font as HFONT);
                }
                SetTextColor(dc, rgb(fg));
                SetBkMode(dc, TRANSPARENT as i32);
                let mut label = [0u16; 80];
                let len = GetWindowTextW(item.hwndItem, label.as_mut_ptr(), 80);
                DrawTextW(
                    dc,
                    label.as_ptr(),
                    len,
                    &mut r,
                    DT_RTLREADING | DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                if item.itemState & ODS_FOCUS != 0 {
                    InflateRect(&mut r, -4, -4);
                    DrawFocusRect(dc, &r);
                }
                RestoreDC(dc, save);
                return 1;
            }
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
                    Err(e) => {
                        (*data).invalid.set(true);
                        put(hwnd, 1204, e)
                    }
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
        light: a.light,
        invalid: std::cell::Cell::new(false),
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
