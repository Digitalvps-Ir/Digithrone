//! Same-binary, same-user recovery. Only active while WinINet belongs to this lease.
//! No service, scheduled task, polling loop or persistent startup hook.
use super::{Result, native};
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::{self, Child, Command},
    ptr::null,
};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0},
    System::Threading::{
        CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, OpenProcess, PROCESS_SYNCHRONIZE,
        SYNCHRONIZATION_SYNCHRONIZE, SetEvent, WaitForMultipleObjects,
    },
};

const FLAG: &str = "--wait-proxy-owner";
const FAILED: &str = "محافظ بازیابی پروکسی آماده نشد. پروکسی ویندوز تغییر نکرد";
fn event(id: u128, suffix: &str, create: bool) -> Result<OwnedHandle> {
    let name: Vec<_> = format!("Local\\DigiThrone.Proxy.{id:032x}.{suffix}")
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: name is NUL terminated. None of these handles are inheritable.
    unsafe {
        if create {
            let raw = CreateEventW(null(), 1, 0, name.as_ptr());
            let err = GetLastError();
            let handle = owned(raw)?;
            if err == ERROR_ALREADY_EXISTS {
                return Err(FAILED);
            }
            Ok(handle)
        } else {
            owned(OpenEventW(
                EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
                0,
                name.as_ptr(),
            ))
        }
    }
}
unsafe fn owned(raw: HANDLE) -> Result<OwnedHandle> {
    if raw.is_null() {
        return Err(FAILED);
    }
    // SAFETY: only called on a newly created process or event HANDLE.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}
pub(super) struct Watch {
    stop: OwnedHandle,
    child: Child,
}
impl Watch {
    pub(super) fn arm(id: u128) -> Result<Self> {
        let ready = event(id, "ready", true)?;
        let stop = event(id, "stop", true)?;
        let child = Command::new(std::env::current_exe().map_err(|_| FAILED)?)
            .arg(FLAG)
            .arg(process::id().to_string())
            .arg(format!("{id:032x}"))
            .spawn()
            .map_err(|_| FAILED)?;
        let watch = Self { stop, child };
        let handles = [watch.child.as_raw_handle(), ready.as_raw_handle()];
        // SAFETY: both owned handles remain live until the wait finishes.
        if unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, 3000) } != WAIT_OBJECT_0 + 1 {
            return Err(FAILED);
        }
        Ok(watch)
    }
    pub(super) fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: this process owns the event until after Drop.
        unsafe {
            SetEvent(self.stop.as_raw_handle());
        }
    }
}
fn run(pid: u32, id: u128) -> Result<()> {
    let ready = event(id, "ready", false)?;
    let stop = event(id, "stop", false)?;
    // SAFETY: request wait access only. The original process cannot be recycled
    // while this handle is held, even if Windows reuses its numeric PID.
    let parent = unsafe { owned(OpenProcess(PROCESS_SYNCHRONIZE, 0, pid))? };
    let handles = [stop.as_raw_handle(), parent.as_raw_handle()];
    // SAFETY: handles are valid throughout the wait. Explicit stop wins ties.
    unsafe {
        if SetEvent(ready.as_raw_handle()) == 0 {
            return Err(FAILED);
        }
        if WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) == WAIT_OBJECT_0 + 1 {
            native::recover_generation(id)?;
        }
    }
    Ok(())
}
/// Handle the private helper invocation before acquiring the desktop lock.
pub fn handle_invocation() -> bool {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_none_or(|a| a != FLAG) {
        return false;
    }
    let pid = args.next().and_then(|a| a.to_str()?.parse().ok());
    let id = args.next().and_then(|a| {
        let s = a.to_str()?;
        (s.len() == 32).then(|| u128::from_str_radix(s, 16).ok())?
    });
    if let (Some(pid), Some(id), None) = (pid, id, args.next()) {
        let _ = run(pid, id);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rendezvous_is_exclusive_and_disappears() {
        let id = u128::from(getrandom::u64().unwrap());
        assert!(event(id, "ready", false).is_err());
        let owner = event(id, "ready", true).unwrap();
        assert!(event(id, "ready", true).is_err());
        assert!(event(id, "ready", false).is_ok());
        drop(owner);
        assert!(event(id, "ready", false).is_err());
    }
}
