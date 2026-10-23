//! `Window::open_path` (issue #3): open a file or folder with its default
//! app / Explorer through `ShellExecuteW`'s "open" verb. Test windows record
//! the path instead of launching anything, and answer `wsl_default_distribution`
//! from a seam instead of the registry.

use std::collections::HashMap;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

use super::{Window, wsl_registry};

#[derive(Default)]
struct TestState {
    opened: Vec<PathBuf>,
    /// The `is_dir` flag of each recorded `open_path`.
    opened_is_dir: Vec<bool>,
    wsl_default: Option<String>,
}

static TEST_WINDOWS: Mutex<Option<HashMap<isize, TestState>>> = Mutex::new(None);

/// Marks `hwnd` as a test window (called from `Window::create_test*`).
pub(super) fn register(hwnd: HWND) {
    TEST_WINDOWS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(hwnd.0 as isize, TestState::default());
}

/// Runs `f` on a test window's state; `None` for a real window.
fn with_test<R>(hwnd: HWND, f: impl FnOnce(&mut TestState) -> R) -> Option<R> {
    let mut guard = TEST_WINDOWS.lock().unwrap_or_else(PoisonError::into_inner);
    guard
        .as_mut()
        .and_then(|m| m.get_mut(&(hwnd.0 as isize)))
        .map(f)
}

impl Window {
    /// Open `path` with its default app (or Explorer for a folder) via
    /// `ShellExecuteW`'s "open" verb (files and folders alike: `is_dir` only reaches the test recorder). Best effort: a failure is only logged.
    /// Test windows record the path instead.
    pub fn open_path(&self, path: &Path, is_dir: bool) {
        let recorded = with_test(self.hwnd, |t| {
            t.opened.push(path.to_path_buf());
            t.opened_is_dir.push(is_dir);
        });
        if recorded.is_some() {
            return;
        }
        let path_wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let result = unsafe {
            ShellExecuteW(
                Some(self.hwnd),
                w!("open"),
                PCWSTR(path_wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // A pseudo-HINSTANCE <= 32 is one of the SE_ERR_* failure codes.
        if (result.0 as isize) <= 32 {
            tracing::warn!(path = %path.display(), "ShellExecuteW failed to open the path");
        }
    }

    /// Test-only: the paths `open_path` was asked to open on a window made by
    /// `create_test*` (empty for any other window).
    #[doc(hidden)]
    pub fn test_opened_paths(&self) -> Vec<PathBuf> {
        with_test(self.hwnd, |t| t.opened.clone()).unwrap_or_default()
    }

    /// Test-only: the `is_dir` flag of each path `test_opened_paths` lists.
    #[doc(hidden)]
    pub fn test_opened_path_is_dir(&self) -> Vec<bool> {
        with_test(self.hwnd, |t| t.opened_is_dir.clone()).unwrap_or_default()
    }

    /// The name of the default WSL distribution (`DefaultDistribution` under
    /// `HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss` is a GUID; the
    /// name is `DistributionName` under that GUID's key). Test windows never
    /// read the registry: they answer what `test_set_wsl_default_distribution`
    /// set (default `None`).
    pub fn wsl_default_distribution(&self) -> Option<String> {
        match with_test(self.hwnd, |t| t.wsl_default.clone()) {
            Some(seam) => seam,
            None => wsl_registry::read_default_distribution(),
        }
    }

    /// Test-only: the answer `wsl_default_distribution` gives on this test window.
    #[doc(hidden)]
    pub fn test_set_wsl_default_distribution(&self, name: Option<String>) {
        with_test(self.hwnd, |t| t.wsl_default = name);
    }
}

/// Whether `path` is an app bundle / package: macOS only, never on Windows.
pub fn platform_is_package(_path: &Path) -> bool {
    false
}
