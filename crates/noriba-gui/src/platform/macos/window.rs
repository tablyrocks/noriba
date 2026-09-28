//! macOS window stub for compatibility with App / Window abstractions.
//!
//! Intentionally a no-op stub in mac.3 Task 5 — Task 7 replaces the
//! bodies below with real AppKit/`RedrawScheduler` behavior (spec §2.6).
//! `Clone` (not `Copy`) because the real implementation wraps an `Arc`
//! (`RedrawScheduler`) and a view handle that cannot be duplicated
//! bitwise the way Windows' bare-`HWND` `Window` can.

use std::path::Path;

use noriba_config::settings::WindowGeometry;
use noriba_gallery::primitives::Rect;
use noriba_pty::WakeFn;

#[derive(Debug, Clone, Default)]
pub struct Window {}

impl Window {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_window_active(&self) -> bool {
        true
    }

    pub fn play_bell_sound(&self) {}
    pub fn flash_taskbar(&self) {}
    pub fn invalidate(&self) {}
    pub fn get_update_rect(&self, _scale: f32) -> Option<Rect> {
        None
    }
    pub fn cancel_ime_composition(&self) {}
    pub fn position_ime_window(&self, _anchor: (i32, i32), _exclude: (i32, i32, i32, i32)) {}
    pub fn post_quit(&self) {}
    pub fn open_reports_folder(&self, _dir: &Path) {}
    /// Returns whether the write succeeded, matching the Windows
    /// signature (D17). Stub until Task 7: nothing is written, so it
    /// reports failure rather than a silent success.
    pub fn write_clipboard_text(&self, _text: &str) -> bool {
        false
    }
    pub fn read_clipboard_text(&self) -> Option<String> {
        None
    }
    pub fn geometry(&self) -> Option<WindowGeometry> {
        None
    }
    pub fn client_size(&self) -> (u32, u32) {
        (800, 600)
    }
    pub fn make_wake_fn(&self) -> WakeFn {
        std::sync::Arc::new(|| {})
    }
}
