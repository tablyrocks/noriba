//! #169: the browser's `Window` API. The web view host (per-terminal
//! WebView2s) comes later; for now the window records the declaration, the
//! queued commands and the data folder, so the App side is testable on its
//! own. `Window` is a bare `HWND`, so the slot lives here, keyed by it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use windows::Win32::Foundation::HWND;

use super::Window;
use crate::browser::event::BrowserCommand;
use crate::browser::surface::{BrowserSlot, BrowserSurfaceSpec};
use crate::state::ids::TerminalId;

static SLOTS: Mutex<Option<HashMap<isize, Arc<BrowserSlot>>>> = Mutex::new(None);

/// Give a new window an empty slot (the OS reuses HWND values).
pub(super) fn reset(hwnd: HWND) {
    SLOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(hwnd.0 as isize, Arc::default());
}

/// Drop a destroyed window's slot.
pub(super) fn remove(hwnd: HWND) {
    if let Some(m) = SLOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
    {
        m.remove(&(hwnd.0 as isize));
    }
}

fn of(hwnd: HWND) -> Arc<BrowserSlot> {
    SLOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .entry(hwnd.0 as isize)
        .or_default()
        .clone()
}

impl Window {
    /// Give the browser its profile folder (never the viewer's).
    pub fn configure_browser(&self, data_dir: PathBuf) {
        of(self.hwnd).set_data_dir(data_dir);
    }

    /// Declare the browser page for this frame (`None`: no page in front).
    pub fn set_browser_surface(&self, spec: Option<BrowserSurfaceSpec>) {
        of(self.hwnd).set(spec);
    }

    /// Queue a command for `tid`'s web view. Applied by the host outside any
    /// `App` borrow.
    pub fn browser_command(&self, tid: TerminalId, cmd: BrowserCommand) {
        of(self.hwnd).push_command(tid, cmd);
    }

    /// "Clear browser data" was confirmed: the host deletes the shared
    /// profile folder (no terminal or page needed).
    pub fn request_clear_browser_data(&self) {
        of(self.hwnd).request_clear_data();
    }

    /// Test-only: the clear-data requests not yet taken by the host.
    #[doc(hidden)]
    pub fn test_browser_clear_data_requests(&self) -> u32 {
        of(self.hwnd).clear_data_requests()
    }

    /// Test-only: the last declared browser surface.
    #[doc(hidden)]
    pub fn test_browser_surface(&self) -> Option<BrowserSurfaceSpec> {
        of(self.hwnd).last()
    }

    /// Test-only: every command queued so far.
    #[doc(hidden)]
    pub fn test_browser_commands(&self) -> Vec<(TerminalId, BrowserCommand)> {
        of(self.hwnd).commands()
    }

    /// Test-only: the data folder the browser was configured with.
    #[doc(hidden)]
    pub fn test_browser_data_dir(&self) -> Option<PathBuf> {
        of(self.hwnd).data_dir()
    }
}
