use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, WPARAM,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, EnumWindows, GetClassNameW, GetLastActivePopup,
    GetWindowThreadProcessId, IsIconic, PostMessageW, RegisterWindowMessageW, SMTO_ABORTIFHUNG,
    SW_RESTORE, SendMessageTimeoutW, SetForegroundWindow, ShowWindow, WM_COPYDATA,
};
use windows::core::{BOOL, PCWSTR, w};

use crate::platform::{SingleInstanceGuard, SingleInstanceStatus};

pub struct SingleInstanceGuardImpl {
    mutex: HANDLE,
    pid_path: PathBuf,
}

// SAFETY: Win32 HANDLE is an OS handle that can be safely transferred across threads.
unsafe impl Send for SingleInstanceGuardImpl {}

impl Drop for SingleInstanceGuardImpl {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.pid_path);
        if !self.mutex.is_invalid() {
            unsafe {
                let _ = ReleaseMutex(self.mutex);
                let _ = CloseHandle(self.mutex);
            }
        }
    }
}

/// The registered message a second instance posts to the primary's main
/// window to ask it to come forward (handled in `wnd_proc`).
pub(crate) fn activate_message() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w!("noriba-single-instance-activate")) })
}

/// `COPYDATASTRUCT::dwData` of a toast click forwarded to the primary ("NRB1");
/// `WM_COPYDATA` from any other `dwData` is ignored.
pub(crate) const TOAST_CLICK_DATA: usize = 0x4E52_4231;

/// How long a relaunched process waits for the primary to take a forwarded click.
const FORWARD_TIMEOUT_MS: u32 = 2000;

/// The identifier of the toast click this (relaunched, packaged) process was
/// started for; `request_activation` forwards it when a primary is running.
static PENDING_CLICK: Mutex<Option<String>> = Mutex::new(None);

/// Remember the toast click this process was launched for (#399): a packaged
/// noriba is started again by Windows on a click, with the toast's identifier
/// as its argument, and only the running instance can act on it.
pub fn set_forwarded_toast_click(identifier: &str) {
    *PENDING_CLICK.lock().unwrap_or_else(PoisonError::into_inner) = Some(identifier.to_string());
}

struct TargetWindowSearch {
    pid: u32,
    found_hwnd: Option<HWND>,
}

unsafe extern "system" fn enum_windows_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let search = unsafe { &mut *(lparam.0 as *mut TargetWindowSearch) };
    let mut win_pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
    }
    if win_pid == search.pid {
        let mut class_buf = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, &mut class_buf) };
        if len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
            if class_name == "noribaWindowClass" {
                search.found_hwnd = Some(hwnd);
                return BOOL(0);
            }
        }
    }
    BOOL(1)
}

/// The main window (`noribaWindowClass`) of process `pid`, if it has one.
pub(crate) fn find_instance_window(pid: u32) -> Option<HWND> {
    let mut search = TargetWindowSearch {
        pid,
        found_hwnd: None,
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_callback),
            LPARAM(&mut search as *mut TargetWindowSearch as isize),
        );
    }
    search.found_hwnd
}

/// Second instance: let process `pid` take the foreground and ask its main
/// window to come forward. Only the process that owns the window can
/// reliably take the foreground (a launch from a terminal tab or a script
/// has no foreground rights of its own), so the primary does the work.
pub(crate) fn request_activation(hwnd: HWND, pid: u32) {
    let click = PENDING_CLICK
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    unsafe {
        let _ = AllowSetForegroundWindow(pid);
        if let Some(id) = click {
            // A toast click: the primary treats it like an in-process click
            // (bring forward, focus that terminal), so no plain activation.
            let mut cds = COPYDATASTRUCT {
                dwData: TOAST_CLICK_DATA,
                cbData: id.len() as u32,
                lpData: id.as_ptr() as *mut _,
            };
            // The primary answers TRUE only when it took the click; an older
            // build without the handler answers 0 through DefWindowProc.
            let mut result = 0usize;
            let sent = SendMessageTimeoutW(
                hwnd,
                WM_COPYDATA,
                WPARAM(0),
                LPARAM(&mut cds as *mut COPYDATASTRUCT as isize),
                SMTO_ABORTIFHUNG,
                FORWARD_TIMEOUT_MS,
                Some(&mut result),
            );
            if sent.0 != 0 && result != 0 {
                return;
            }
            tracing::debug!("The primary did not take the forwarded toast click; activating");
        }
        if let Err(e) = PostMessageW(Some(hwnd), activate_message(), WPARAM(0), LPARAM(0)) {
            tracing::debug!(error = %e, "Failed to post the single-instance activation request");
        }
    }
}

/// Primary: restore the main window if minimized and bring it forward. When
/// a native modal window (v0.4.19) is open the main window is disabled, so
/// the modal (the owner's last active popup) takes the foreground instead.
/// A window made by `Window::create_test*` only records the request.
pub(crate) fn bring_to_front(hwnd: HWND) {
    if super::test_activations::record(hwnd) {
        return;
    }
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let target = GetLastActivePopup(hwnd);
        let target = if target.is_invalid() { hwnd } else { target };
        let _ = SetForegroundWindow(target);
    }
}

/// Takes the single-instance lock. When another instance holds it, asks that
/// primary to come forward, and forwards a pending toast click
/// (`set_forwarded_toast_click`) to it as well.
pub fn acquire_single_instance_impl(key: &str) -> anyhow::Result<SingleInstanceStatus> {
    let mutex_name = format!("Local\\noriba-instance-{key}\0");
    let mutex_wide: Vec<u16> = mutex_name.encode_utf16().collect();

    let pid_path = std::env::temp_dir().join(format!("noriba-instance-{key}.pid"));

    let handle = unsafe { CreateMutexW(None, true, PCWSTR(mutex_wide.as_ptr())) }?;
    let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;

    if already_exists {
        unsafe {
            let _ = CloseHandle(handle);
        }
        // The primary writes its PID right after creating the mutex and
        // opens its window later, so a launch during its boot finds no
        // window and only exits.
        let target = std::fs::read_to_string(&pid_path)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .filter(|&pid| pid != std::process::id())
            .and_then(|pid| find_instance_window(pid).map(|hwnd| (hwnd, pid)));
        match target {
            Some((hwnd, pid)) => request_activation(hwnd, pid),
            None => tracing::debug!("Single-instance primary window not found"),
        }
        return Ok(SingleInstanceStatus::AlreadyRunning);
    }

    if let Err(e) = std::fs::write(&pid_path, std::process::id().to_string()) {
        tracing::warn!(error = %e, "Failed to write single-instance PID file");
    }

    Ok(SingleInstanceStatus::Acquired(SingleInstanceGuard {
        _inner: SingleInstanceGuardImpl {
            mutex: handle,
            pid_path,
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_windows_single_instance_lifecycle() {
        let test_key = format!("test_key_{}", std::process::id());
        let pid_path = std::env::temp_dir().join(format!("noriba-instance-{test_key}.pid"));

        let res1 = acquire_single_instance_impl(&test_key).expect("first acquire succeeds");
        let guard = match res1 {
            SingleInstanceStatus::Acquired(g) => g,
            SingleInstanceStatus::AlreadyRunning => panic!("first acquire should succeed"),
        };
        assert!(pid_path.exists(), "PID file should exist while acquired");

        // The PID file names this process, so no window is looked up or
        // activated (a test must never take the foreground).
        let res2 = acquire_single_instance_impl(&test_key).expect("second check succeeds");
        match res2 {
            SingleInstanceStatus::AlreadyRunning => {}
            SingleInstanceStatus::Acquired(_) => {
                panic!("second acquire should report already running")
            }
        }

        drop(guard);
        assert!(!pid_path.exists(), "PID file should be deleted on drop");

        let res3 = acquire_single_instance_impl(&test_key).expect("third acquire succeeds");
        match res3 {
            SingleInstanceStatus::Acquired(_g) => {}
            SingleInstanceStatus::AlreadyRunning => {
                panic!("third acquire after drop should succeed")
            }
        }
    }

    /// #399: a forwarded toast click the primary refuses falls back to the
    /// plain activation; one it takes is not followed by an activation. Same
    /// thread, own test window with the real `wnd_proc`: `SendMessageTimeoutW`
    /// runs its `wnd_proc` directly, and nothing is sent to another process.
    #[test]
    fn a_refused_forwarded_click_falls_back_to_the_activation_and_a_taken_one_does_not() {
        let _clicked = super::super::os_notify::CLICKED_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
        };
        let w = crate::window::Window::create_test_with_real_proc().unwrap();
        let pump = || {
            let mut msg = MSG::default();
            while unsafe { PeekMessageW(&mut msg, Some(w.hwnd()), 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&msg) };
            }
        };
        pump();
        let before = w.test_activation_requests();

        set_forwarded_toast_click("garbage");
        request_activation(w.hwnd(), std::process::id());
        pump();
        assert_eq!(
            w.test_activation_requests(),
            before + 1,
            "refused -> activate"
        );

        let id = crate::state::ids::TerminalId::new().into_uuid().to_string();
        set_forwarded_toast_click(&id);
        request_activation(w.hwnd(), std::process::id());
        // Before pumping: the posted wake is what drains the queue.
        let clicked = super::super::os_notify::take_clicked();
        assert!(clicked.contains(&id), "{clicked:?}");
        pump();
        assert_eq!(
            w.test_activation_requests(),
            before + 1,
            "taken -> no activate"
        );
    }
}
