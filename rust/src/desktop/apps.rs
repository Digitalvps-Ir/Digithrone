//! Native executable picker and rule menu. Nothing selected here is executed.
use super::*;
use digithrone::{library, split::Rules, uplink};
pub fn items(db: &Snapshot) -> Vec<(String, String)> {
    Rules::from_snapshot(db)
        .map(|p| p.items())
        .unwrap_or_default()
}
fn add(hwnd: HWND, r: &mut Rules) -> Result<bool> {
    let Some(path) = choose(hwnd, true)? else {
        return Ok(false);
    };
    let exe = path
        .to_str()
        .filter(|v| v.to_lowercase().ends_with(".exe"))
        .ok_or("فایل اجرایی برنامه را انتخاب کنید")?;
    let aliases = uplink::aliases()?;
    let choice = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return Err("منوی قوانین باز نشد");
        }
        if r.list.is_empty() || r.mode == "include" {
            AppendMenuW(
                menu,
                MF_STRING,
                1,
                w!("فقط برنامه‌های انتخابی از پروکسی عبور کنند"),
            );
        }
        if r.list.is_empty() || r.mode == "exclude" {
            AppendMenuW(menu, MF_STRING, 2, w!("این برنامه مستقیم وصل شود"));
        }
        if !aliases.is_empty() {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        }
        for (i, name) in aliases.iter().enumerate() {
            let title = wide(&format!("اتصال مستقیم از  {}", name.replace('&', "&&")));
            AppendMenuW(menu, MF_STRING, i + 3, title.as_ptr());
        }
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_LAYOUTRTL,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        id
    };
    match choice {
        0 => return Ok(false),
        1 => r.add(exe, "include", None)?,
        2 => r.add(exe, "exclude", None)?,
        n if n >= 3 => {
            let alias = aliases.get(n as usize - 3).ok_or("کارت شبکه پیدا نشد")?;
            r.add(exe, "", Some((alias, &uplink::adapter_id(alias)?)))?
        }
        _ => return Err("انتخاب برنامه معتبر نیست"),
    }
    Ok(true)
}
pub fn change(hwnd: HWND, rule: Result<Rules>, hit: Hit, index: usize) -> Result<bool> {
    if hit == Hit::RestoreSplit {
        if unsafe {
            MessageBoxW(
                hwnd,
                w!("قوانین محلی برنامه‌ها پاک شوند و قوانین واردشده بازگردند؟"),
                w!("DigiThrone"),
                MB_RTLREADING | MB_RIGHT | MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
            )
        } != IDYES
        {
            return Ok(false);
        }
        library::reset_split()?;
        return Ok(true);
    }
    let mut rule = rule?;
    if hit == Hit::ModeSplit {
        if rule.list.is_empty() {
            return Err("ابتدا یک برنامه به فهرست اضافه کنید");
        }
        let choice = unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return Err("منوی حالت فهرست باز نشد");
            }
            for (id, mode, title) in [
                (1, "off", "غیرفعال کردن فهرست"),
                (2, "include", "فقط برنامه‌های فهرست از پروکسی عبور کنند"),
                (3, "exclude", "برنامه‌های فهرست مستقیم وصل شوند"),
            ] {
                let flags = if rule.mode == mode {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                };
                AppendMenuW(menu, flags, id, wide(title).as_ptr());
            }
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            let mode = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_LAYOUTRTL,
                pt.x,
                pt.y,
                0,
                hwnd,
                null(),
            );
            DestroyMenu(menu);
            mode
        };
        let mode = match choice {
            1 => "off",
            2 => "include",
            3 => "exclude",
            _ => return Ok(false),
        };
        if mode == rule.mode {
            return Ok(false);
        }
        rule.mode = mode.into();
    } else if hit == Hit::RemoveSplit {
        let items = rule.items();
        let name = items.get(index).ok_or("ابتدا یک قانون را انتخاب کنید")?;
        let text = wide(&format!("قانون این برنامه حذف شود؟\n{}", name.0));
        if unsafe {
            MessageBoxW(
                hwnd,
                text.as_ptr(),
                w!("DigiThrone"),
                MB_RTLREADING | MB_RIGHT | MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
            )
        } != IDYES
        {
            return Ok(false);
        }
        rule.remove(index)?
    } else if !add(hwnd, &mut rule)? {
        return Ok(false);
    }
    library::save_split(&rule)?;
    Ok(true)
}
