//! #144: the tray status item (notification area icon) and its popup on Windows (spec §5.1).
//! This file starts with the `Window` contract and the test-window recorder; the notify icon
//! and the popup window of real windows are added below it.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use noriba_gallery::widgets::status_popup::POPUP_WIDTH_DIP;
use noriba_render::{Canvas, RecordingCanvas};
use windows::Win32::Foundation::HWND;

use super::Window;
use crate::status_item::StatusItemView;

/// The height cap of a test window's popup (the stand-in for 70% of the work area).
const TEST_POPUP_MAX_HEIGHT: f32 = 600.0;

/// What a `Window::create_test*` window records instead of a tray icon and a popup window.
mod recorder {
    use super::*;

    #[derive(Default)]
    pub(super) struct Slot {
        pub(super) view: Option<StatusItemView>,
        pub(super) pushes: usize,
        /// The content height of the open popup; `None` while closed.
        pub(super) popup_height: Option<f32>,
    }

    static SLOTS: Mutex<Option<HashMap<isize, Slot>>> = Mutex::new(None);

    pub(in crate::platform::windows) fn register(hwnd: HWND) {
        SLOTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashMap::new)
            .insert(hwnd.0 as isize, Slot::default());
    }

    pub(super) fn with<R>(hwnd: HWND, f: impl FnOnce(&mut Slot) -> R) -> Option<R> {
        let mut guard = SLOTS.lock().unwrap_or_else(PoisonError::into_inner);
        guard.as_mut()?.get_mut(&(hwnd.0 as isize)).map(f)
    }
}

pub(super) use recorder::register as register_test_window;

impl Window {
    /// Show `view` in the notification area; `None` removes the icon. The shell call is deferred
    /// off the App borrow.
    pub fn set_status_item(&self, view: Option<StatusItemView>) {
        // Real windows get their notify icon with the tray host.
        let _ = recorder::with(self.hwnd(), move |s| {
            s.view = view;
            s.pushes += 1;
        });
    }

    /// Open the popup, or resize it when open, for content `content_height_dip` tall; the height
    /// is capped by the work area.
    pub fn show_status_popup(&self, content_height_dip: f32) {
        let _ = recorder::with(self.hwnd(), |s| s.popup_height = Some(content_height_dip));
    }

    pub fn hide_status_popup(&self) {
        let _ = recorder::with(self.hwnd(), |s| s.popup_height = None);
    }

    /// Draw one frame of the open popup: `f` gets its canvas and size in DIPs. `false` when
    /// there is no popup surface.
    pub fn draw_status_popup(&self, f: impl FnOnce(&mut dyn Canvas, (f32, f32))) -> bool {
        // Read the height first: `f` must not run under the recorder lock.
        let Some(Some(height)) = recorder::with(self.hwnd(), |s| s.popup_height) else {
            return false;
        };
        let mut canvas = RecordingCanvas::new(1.0);
        f(
            &mut canvas,
            (POPUP_WIDTH_DIP, height.min(TEST_POPUP_MAX_HEIGHT)),
        );
        true
    }

    /// Test-only: the view last pushed to a test window.
    #[doc(hidden)]
    pub fn test_status_item(&self) -> Option<StatusItemView> {
        recorder::with(self.hwnd(), |s| s.view.clone()).flatten()
    }

    /// Test-only: how many times `set_status_item` was called on a test window.
    #[doc(hidden)]
    pub fn test_status_item_pushes(&self) -> usize {
        recorder::with(self.hwnd(), |s| s.pushes).unwrap_or(0)
    }

    /// Test-only: whether a test window's popup is open.
    #[doc(hidden)]
    pub fn test_status_popup_open(&self) -> bool {
        recorder::with(self.hwnd(), |s| s.popup_height.is_some()).unwrap_or(false)
    }
}
