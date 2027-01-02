//! The selected resolver belongs to just one DNS role. Opening a menu is inert.
use super::*;
use digithrone::dns::{PRESETS, Settings};

pub(super) enum Choice {
    Cancel,
    Select(&'static str),
    Custom,
}

pub(super) fn choose_dns(hwnd: HWND, row: usize, current: &str, mut anchor: POINT) -> Choice {
    let default = if row == 3 {
        "مقصد اصلی درخواست"
    } else {
        "پیش‌فرض ویندوز"
    };
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return Choice::Custom;
        }
        let mut matched = current.is_empty();
        for (i, (name, value)) in PRESETS.iter().enumerate() {
            if i == 3 {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            let mut s = Settings::default();
            let checked = s.edit(row, value).is_ok() && s.value(row) == current;
            matched |= checked;
            let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
            AppendMenuW(menu, flags, i + 3, wide(name).as_ptr());
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(
            menu,
            MF_STRING | if matched { 0 } else { MF_CHECKED },
            1,
            w!("ویرایش نشانی سفارشی…"),
        );
        AppendMenuW(
            menu,
            MF_STRING | if current.is_empty() { MF_CHECKED } else { 0 },
            2,
            wide(default).as_ptr(),
        );
        ClientToScreen(hwnd, &mut anchor);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_LAYOUTRTL,
            anchor.x,
            anchor.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        match id {
            1 => Choice::Custom,
            2 => Choice::Select(""),
            n if n >= 3 => PRESETS
                .get(n as usize - 3)
                .map_or(Choice::Cancel, |(_, v)| Choice::Select(v)),
            _ => Choice::Cancel,
        }
    }
}
