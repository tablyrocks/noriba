//! v0.5.3: dark window chrome for dark app themes (spec §6.3).

use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::{Mutex, PoisonError};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::core::BOOL;

use super::Window;

/// `create_test*` windows record instead of calling DWM.
static RECORDED: Mutex<Option<HashMap<isize, Vec<bool>>>> = Mutex::new(None);

pub(super) fn register_test_window(hwnd: HWND) {
    RECORDED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(hwnd.0 as isize, Vec::new());
}

fn record(hwnd: HWND, dark: bool) -> bool {
    let mut guard = RECORDED.lock().unwrap_or_else(PoisonError::into_inner);
    match guard.as_mut().and_then(|m| m.get_mut(&(hwnd.0 as isize))) {
        Some(calls) => {
            calls.push(dark);
            true
        }
        None => false,
    }
}

thread_local! {
    /// The last requested value per window, applied by `flush` outside any
    /// `&mut App` (DWM may send non-client messages synchronously).
    static PENDING: Cell<Option<(isize, bool)>> = const { Cell::new(None) };
}

/// The one `DwmSetWindowAttribute` call, shared by `flush` and
/// `Window::create` (which applies it before the first `ShowWindow` so a dark
/// theme never flashes a light title bar).
pub(super) fn apply_dark_mode(hwnd: HWND, dark: bool) {
    let value = BOOL::from(dark);
    let r = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &value as *const _ as *const c_void,
            size_of::<BOOL>() as u32,
        )
    };
    if let Err(e) = r {
        // Older Windows 10 builds do not know the attribute.
        tracing::debug!(error = %e, "dark title bar not applied");
    }
}

impl Window {
    /// Dark (`true`) or light title bar for the main window.
    pub fn set_dark_chrome(&self, dark: bool) {
        if record(self.hwnd(), dark) {
            return;
        }
        PENDING.with(|p| p.set(Some((self.hwnd().0 as isize, dark))));
    }

    /// Whether this window's OS dark mode is active.
    /// Consults hermetic test override or defaults to false for test windows,
    /// querying the live registry for production windows.
    pub fn os_apps_use_dark(&self) -> bool {
        super::app_uses_dark_for(self.hwnd())
    }

    #[doc(hidden)]
    pub fn test_dark_chrome_requests(&self) -> Vec<bool> {
        RECORDED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
            .and_then(|m| m.get_mut(&(self.hwnd().0 as isize)))
            .map(std::mem::take)
            .unwrap_or_default()
    }
}

/// Apply a pending request. Called only by `wnd_proc` at dispatch depth 0;
/// the initial value is applied by `Window::create` before the window is
/// shown.
pub(crate) fn flush() {
    let Some((raw, dark)) = PENDING.with(Cell::take) else {
        return;
    };
    apply_dark_mode(HWND(raw as _), dark);
}
