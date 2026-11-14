//! What the App declares to the platform host each frame (the browser's
//! counterpart of `viewer::surface`).

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use noriba_viewer::web::WebUrl;

use super::event::BrowserCommand;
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
    /// The generation the App had declared for a terminal when its `Close`
    /// was queued (taken by the host with the command): a declaration made
    /// after the `Close` is a re-open and must not be suppressed by it.
    closed_at: Vec<(TerminalId, u64)>,
    data_dir: Option<PathBuf>,
    /// Confirmed "Clear browser data" requests the host has not run yet.
    clear_data: u32,
    /// Why the last "Clear browser data" could not be done, until the App
    /// has told the user.
    clear_failure: Option<String>,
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
        let mut inner = self.lock();
        if cmd == BrowserCommand::Close
            && let Some(spec) = inner.last.as_ref().filter(|s| s.terminal == tid)
        {
            let at = (tid, spec.generation);
            inner.closed_at.push(at);
        }
        inner.commands.push((tid, cmd));
    }

    /// The generation declared for `tid` when its oldest queued `Close` was
    /// queued (`None`: nothing was declared for it then).
    pub fn take_close_generation(&self, tid: TerminalId) -> Option<u64> {
        let mut inner = self.lock();
        let i = inner.closed_at.iter().position(|(t, _)| *t == tid)?;
        Some(inner.closed_at.remove(i).1)
    }

    /// Every command queued so far, oldest first (tests read it; the host
    /// takes them with [`BrowserSlot::take_commands`]).
    pub fn commands(&self) -> Vec<(TerminalId, BrowserCommand)> {
        self.lock().commands.clone()
    }

    pub fn take_commands(&self) -> Vec<(TerminalId, BrowserCommand)> {
        std::mem::take(&mut self.lock().commands)
    }

    /// "Clear browser data" was confirmed. A window-level request: the data
    /// folder is shared by every terminal's view, so it is not a command of one
    /// view and works with no view (or terminal) at all.
    pub fn request_clear_data(&self) {
        let mut inner = self.lock();
        inner.clear_data = inner.clear_data.saturating_add(1);
    }

    /// Requests made so far and not yet taken by the host (tests read it).
    pub fn clear_data_requests(&self) -> u32 {
        self.lock().clear_data
    }

    /// Takes the pending requests: `true` when the host should clear the data.
    pub fn take_clear_data(&self) -> bool {
        std::mem::take(&mut self.lock().clear_data) > 0
    }

    /// The host could not clear the data: the App tells the user.
    pub fn fail_clear(&self, reason: String) {
        self.lock().clear_failure = Some(reason);
    }

    /// Takes the reason a clear failed, once.
    pub fn take_clear_failure(&self) -> Option<String> {
        self.lock().clear_failure.take()
    }

    pub fn set_data_dir(&self, dir: PathBuf) {
        self.lock().data_dir = Some(dir);
    }

    pub fn data_dir(&self) -> Option<PathBuf> {
        self.lock().data_dir.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clear_failure_is_taken_once() {
        let slot = BrowserSlot::default();
        assert_eq!(slot.take_clear_failure(), None);
        slot.fail_clear("why".into());
        assert_eq!(slot.take_clear_failure().as_deref(), Some("why"));
        assert_eq!(slot.take_clear_failure(), None);
    }

    fn spec(tid: TerminalId, generation: u64) -> BrowserSurfaceSpec {
        BrowserSurfaceSpec {
            terminal: tid,
            generation,
            url: WebUrl::parse("https://example.com/").unwrap(),
            body_rect_dip: noriba_render::Rect::new(0.0, 0.0, 10.0, 10.0),
            scale: 1.0,
            visible: true,
            focus: false,
            background: (0, 0, 0),
            status_text: None,
        }
    }

    #[test]
    fn a_close_remembers_the_generation_declared_when_it_was_queued() {
        let slot = BrowserSlot::default();
        let tid = TerminalId::new();
        slot.set(Some(spec(tid, 3)));
        slot.push_command(tid, BrowserCommand::Close);
        // A re-open declared before the host runs: not the Close's to suppress.
        slot.set(Some(spec(tid, 4)));
        assert_eq!(slot.take_close_generation(tid), Some(3));
        assert_eq!(slot.take_close_generation(tid), None);
        // Another terminal's declaration is not recorded for this one.
        slot.set(Some(spec(TerminalId::new(), 9)));
        slot.push_command(tid, BrowserCommand::Close);
        assert_eq!(slot.take_close_generation(tid), None);
    }

    #[test]
    fn take_clear_data_reports_pending_requests_once() {
        let slot = BrowserSlot::default();
        assert!(!slot.take_clear_data());
        slot.request_clear_data();
        slot.request_clear_data();
        assert_eq!(slot.clear_data_requests(), 2);
        assert!(slot.take_clear_data(), "two requests count as one drain");
        assert_eq!(slot.clear_data_requests(), 0);
        assert!(!slot.take_clear_data());
    }
}
