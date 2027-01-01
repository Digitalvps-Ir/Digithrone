//! The notification icon never changes the routing or connection mode.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
pub const EVENT: u32 = WM_APP + 41;
pub fn taskbar_created() -> u32 {
    static MESSAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}
pub unsafe fn notify(hwnd: HWND, add: bool) -> bool {
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            ..Default::default()
        };
        if add {
            data.hIcon = LoadIconW(GetModuleHandleW(null()), 101usize as *const u16);
            if data.hIcon.is_null() {
                return false;
            }
            data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
            data.uCallbackMessage = EVENT;
            for (dest, src) in data
                .szTip
                .iter_mut()
                .zip("DigiThrone · Rust Preview".encode_utf16())
            {
                *dest = src;
            }
        }
        Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &data) != 0
    }
}
pub unsafe fn show(hwnd: HWND) {
    unsafe {
        ShowWindow(
            hwnd,
            if IsIconic(hwnd) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        SetForegroundWindow(hwnd);
    }
}
pub unsafe fn handle(hwnd: HWND, event: u32) {
    unsafe {
        if event == WM_LBUTTONUP {
            show(hwnd);
        } else if event == WM_RBUTTONUP && IsWindowEnabled(hwnd) != 0 {
            let m = CreatePopupMenu();
            if m.is_null() {
                return;
            }
            AppendMenuW(m, MF_STRING, 1, w!("نمایش DigiThrone"));
            AppendMenuW(m, MF_STRING, 2, w!("تنظیمات"));
            AppendMenuW(m, MF_SEPARATOR, 0, null());
            AppendMenuW(m, MF_STRING, 3, w!("خروج از نسخهٔ Rust"));
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd);
            let choice = TrackPopupMenu(
                m,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_LAYOUTRTL,
                pt.x,
                pt.y,
                0,
                hwnd,
                null(),
            );
            DestroyMenu(m);
            PostMessageW(hwnd, WM_NULL, 0, 0);
            match choice {
                1 => show(hwnd),
                2 => {
                    show(hwnd);
                    PostMessageW(hwnd, WM_KEYDOWN, 0x71, 0);
                }
                3 => {
                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                _ => (),
            }
        }
    }
}
