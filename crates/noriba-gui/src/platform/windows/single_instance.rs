use std::path::PathBuf;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM,
};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsIconic,
    SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
};
use windows::core::{BOOL, PCWSTR};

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

fn activate_instance_window(target_pid: u32) {
    unsafe {
        let _ = AllowSetForegroundWindow(target_pid);
    }
    let mut search = TargetWindowSearch {
        pid: target_pid,
        found_hwnd: None,
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_callback),
            LPARAM(&mut search as *mut TargetWindowSearch as isize),
        );
    }
    if let Some(hwnd) = search.found_hwnd {
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let _ = SetForegroundWindow(hwnd);
        }
    } else {
        tracing::debug!(target_pid, "Single-instance target window not found");
    }
}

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
        if let Some(target_pid) = std::fs::read_to_string(&pid_path)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
        {
            activate_instance_window(target_pid);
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
}
