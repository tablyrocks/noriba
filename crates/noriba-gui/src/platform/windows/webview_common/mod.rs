//! WebView2 parts shared by every visually hosted page of this window: COM
//! setup, the visual under the window's root visual, mouse and key decisions
//! and the focus decision. They hold no per-page state and queue nothing, so
//! the viewer (and later the browser) keep their own hosts and callbacks.

pub(in crate::platform::windows) mod focus;
pub(in crate::platform::windows) mod input;
pub(in crate::platform::windows) mod visual;

use std::cell::Cell;

thread_local! {
    /// `CoInitializeEx` succeeded on this thread (balanced in `release_com`).
    static COM_INITIALIZED: Cell<bool> = const { Cell::new(false) };
}

/// `CoInitializeEx(COINIT_APARTMENTTHREADED)` once on this thread.
pub(in crate::platform::windows) fn ensure_com() -> Result<(), String> {
    if COM_INITIALIZED.with(Cell::get) {
        return Ok(());
    }
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|e| format!("CoInitializeEx: {e}"))?;
    COM_INITIALIZED.with(|c| c.set(true));
    Ok(())
}

/// Balance `ensure_com`: `CoUninitialize` once if it succeeded on this thread.
pub(in crate::platform::windows) fn release_com() {
    if COM_INITIALIZED.with(|c| c.replace(false)) {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
}
