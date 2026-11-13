//! The latest viewer-surface declaration per window (v0.5.0 stub: the
//! WebView is driven from it later). `Window` is a bare `HWND`, so the slot
//! lives here.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use windows::Win32::Foundation::HWND;

use crate::viewer::surface::ViewerSlot;

static SLOTS: Mutex<Option<HashMap<isize, Arc<ViewerSlot>>>> = Mutex::new(None);

/// Give a new window an empty slot (the OS reuses HWND values).
pub(super) fn reset(hwnd: HWND) {
    super::browser::reset(hwnd);
    SLOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(hwnd.0 as isize, Arc::default());
}

/// Drop a destroyed window's slot.
pub(super) fn remove(hwnd: HWND) {
    super::browser::remove(hwnd);
    if let Some(m) = SLOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
    {
        m.remove(&(hwnd.0 as isize));
    }
}

pub(super) fn exists(hwnd: HWND) -> bool {
    SLOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|m| m.contains_key(&(hwnd.0 as isize)))
}

pub(super) fn of(hwnd: HWND) -> Arc<ViewerSlot> {
    SLOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .entry(hwnd.0 as isize)
        .or_default()
        .clone()
}
