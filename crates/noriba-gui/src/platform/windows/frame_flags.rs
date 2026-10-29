//! #148: the [`FrameCauseFlags`] of each window. `Window` is a bare `HWND`
//! (`Copy`, rebuilt by `from_hwnd`), and `wnd_proc` only has the handle, so
//! the flags live here, keyed by it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use windows::Win32::Foundation::HWND;

use crate::platform::frame_cause::FrameCauseFlags;

static FLAGS: Mutex<Option<HashMap<isize, Arc<FrameCauseFlags>>>> = Mutex::new(None);

/// The flags of `hwnd`, created on first use.
pub(super) fn of(hwnd: HWND) -> Arc<FrameCauseFlags> {
    FLAGS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .entry(hwnd.0 as isize)
        .or_default()
        .clone()
}

/// Drop a destroyed window's flags (the OS reuses HWND values).
pub(super) fn remove(hwnd: HWND) {
    if let Some(m) = FLAGS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
    {
        m.remove(&(hwnd.0 as isize));
    }
}
