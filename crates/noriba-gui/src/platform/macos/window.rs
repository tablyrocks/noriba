//! macOS window stub for compatibility with App / Window abstractions.

use std::path::Path;
use std::sync::Arc;

use noriba_config::settings::WindowGeometry;
use noriba_gallery::primitives::Rect;
use noriba_pty::WakeFn;

#[derive(Debug, Clone, Copy, Default)]
pub struct Window {
    _raw: isize,
}

impl Window {
    pub fn from_raw(raw: isize) -> Self {
        Self { _raw: raw }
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
    pub fn write_clipboard_text(&self, _text: &str) -> Result<(), String> {
        Ok(())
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
        Arc::new(|| {})
    }
}
