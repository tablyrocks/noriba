//! What the App declares to the platform host each frame (the browser's
//! counterpart of `viewer::surface`).

use noriba_viewer::web::WebUrl;

use crate::state::ids::TerminalId;

#[derive(Debug, Clone, PartialEq)]
pub struct BrowserSurfaceSpec {
    pub terminal: TerminalId,
    pub generation: u64,
    pub url: WebUrl,
    pub body_rect_dip: noriba_render::Rect,
    pub scale: f32,
    pub visible: bool,
    pub focus: bool,
    pub background: (u8, u8, u8),
    /// Platform error / crashed text drawn in the body.
    pub status_text: Option<String>,
}

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use super::event::BrowserCommand;

/// The last declared surface, the commands queued for the web views and the
/// data folder the host was configured with. Both platforms keep one per
/// window until the web view host drives it (`Window::set_browser_surface`
/// / `browser_command`), and the headless test windows keep nothing else.
#[derive(Debug, Default)]
pub struct BrowserSlot {
    inner: Mutex<SlotInner>,
}

#[derive(Debug, Default)]
struct SlotInner {
    last: Option<BrowserSurfaceSpec>,
    commands: Vec<(TerminalId, BrowserCommand)>,
    data_dir: Option<PathBuf>,
}

impl BrowserSlot {
    fn lock(&self) -> std::sync::MutexGuard<'_, SlotInner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set(&self, spec: Option<BrowserSurfaceSpec>) {
        self.lock().last = spec;
    }

    pub fn last(&self) -> Option<BrowserSurfaceSpec> {
        self.lock().last.clone()
    }

    pub fn push_command(&self, tid: TerminalId, cmd: BrowserCommand) {
        self.lock().commands.push((tid, cmd));
    }

    /// Every command queued so far, oldest first (tests read it; the host
    /// takes them with [`BrowserSlot::take_commands`]).
    pub fn commands(&self) -> Vec<(TerminalId, BrowserCommand)> {
        self.lock().commands.clone()
    }

    pub fn take_commands(&self) -> Vec<(TerminalId, BrowserCommand)> {
        std::mem::take(&mut self.lock().commands)
    }

    pub fn set_data_dir(&self, dir: PathBuf) {
        self.lock().data_dir = Some(dir);
    }

    pub fn data_dir(&self) -> Option<PathBuf> {
        self.lock().data_dir.clone()
    }
}
