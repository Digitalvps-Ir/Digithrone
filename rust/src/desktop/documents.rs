//! Explicit file actions for the preview. No change to Windows proxy or resolver settings.
use super::*;
use std::io::{Read, Write};
use std::os::windows::ffi::OsStringExt;
use windows_sys::Win32::UI::Controls::Dialogs::*;

pub(super) fn pick(
    hwnd: HWND,
    filter: &str,
    name: Option<&str>,
) -> Result<Option<std::path::PathBuf>> {
    let mut buffer = vec![0u16; 32768];
    let filters = wide(filter);
    let save = name.is_some();
    if let Some(n) = name {
        let text = wide(n);
        buffer[..text.len()].copy_from_slice(&text);
    }
    let mut dlg = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filters.as_ptr(),
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    unsafe {
        let ok = if save {
            GetSaveFileNameW(&mut dlg)
        } else {
            GetOpenFileNameW(&mut dlg)
        };
        if ok == 0 {
            if CommDlgExtendedError() != 0 {
                return Err("انتخاب فایل انجام نشد");
            }
            return Ok(None);
        }
    }
    let end = buffer
        .iter()
        .position(|v| *v == 0)
        .ok_or("مسیر معتبر نیست")?;
    Ok(Some(std::ffi::OsString::from_wide(&buffer[..end]).into()))
}
pub(super) fn save_new(path: &std::path::Path, contents: &str) -> Result<()> {
    let mut f = std::fs::File::create_new(path)
        .map_err(|_| "برای خروجی یک نام تازه و قابل نوشتن انتخاب کنید")?;
    f.write_all(contents.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|_| "ذخیرهٔ فایل کامل نشد")
}
pub(super) fn dns(
    hwnd: HWND,
    settings: &digithrone::dns::Settings,
    export: bool,
) -> Result<Option<digithrone::dns::Settings>> {
    let Some(path) = pick(
        hwnd,
        "DigiThrone DNS\0*.json\0",
        export.then_some("DigiThrone-DNS.json"),
    )?
    else {
        return Ok(None);
    };
    if export {
        save_new(&path, &settings.to_json()?)?;
        return Ok(Some(settings.clone()));
    }
    let mut bytes = Vec::new();
    let f = std::fs::File::open(path).map_err(|_| "فایل DNS باز نشد")?;
    if !f.metadata().is_ok_and(|m| m.is_file() && m.len() <= 16384) {
        return Err("فایل JSON باید حداکثر ۱۶ کیلوبایت باشد");
    }
    f.take(16385)
        .read_to_end(&mut bytes)
        .map_err(|_| "خواندن فایل DNS انجام نشد")?;
    let next = settings.with_json(&bytes)?;
    let fields = [
        "راهبرد دامنه",
        "مستقیم",
        "سرور اتصال",
        "داخل تونل",
        "نام‌های ثابت",
        "مهلت پاسخ",
        "فیلتر",
        "آزمون UDP",
        "ظرفیت کش",
        "تشخیص دامنه",
        "FakeIP",
        "نگاشت معکوس",
        "تبدیل نام به IP",
    ];
    let mut summary = String::new();
    for (i, key) in fields.iter().enumerate() {
        let text = next.value(i);
        if settings.value(i) != text {
            let val = if text.is_empty() {
                "پیش‌فرض"
            } else {
                &text
            };
            summary.push_str(&format!("{key}   {val}\n"));
        }
    }
    if summary.is_empty() {
        return Err("تنظیمات فعلی با فایل یکسان است");
    }
    summary
        .push_str("\nاین تغییرات در اتصال بعدی اعمال شوند؟ فقط از فایل مورد اعتماد استفاده کنید");
    let accept = unsafe {
        MessageBoxW(
            hwnd,
            wide(&summary).as_ptr(),
            w!("بازبینی تنظیمات DNS"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION | MB_RTLREADING | MB_RIGHT,
        ) == IDYES
    };
    Ok(accept.then_some(next))
}
