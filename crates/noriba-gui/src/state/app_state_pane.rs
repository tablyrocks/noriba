//! #169: which pane (file or web) of a terminal is in front. The pure rule
//! is `browser::pane::effective_front`; these wrap it for `AppState`.
//! A slot-specific operation never touches the other slot (spec §5.2).

use noriba_viewer::web::WebUrl;

use crate::browser::pane::{self, PaneFront};
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;

impl AppState {
    /// Both slots filled: the stored front (default File); one: that one;
    /// none: `None`.
    pub fn effective_front(&self, tid: TerminalId) -> Option<PaneFront> {
        pane::effective_front(
            self.viewer.get(tid).is_some(),
            self.browser.get(tid).is_some(),
            self.pane_front.get(&tid).copied(),
        )
    }

    /// Whether the terminal has a pane beside it (a file, a page or both).
    pub fn pane_open(&self, tid: TerminalId) -> bool {
        self.effective_front(tid).is_some()
    }

    pub fn set_front(&mut self, tid: TerminalId, front: PaneFront) {
        self.pane_front.insert(tid, front);
    }

    /// Opens (or replaces) the web slot of `tid` and brings it forward.
    /// Returns the page's generation.
    pub fn open_web(&mut self, tid: TerminalId, url: WebUrl) -> u64 {
        let generation = self.browser.open(tid, url);
        self.set_front(tid, PaneFront::Web);
        generation
    }

    /// Closes the web slot only. A file still open comes forward; with
    /// nothing left the stored front is dropped. `true` when there was a page.
    pub fn close_web(&mut self, tid: TerminalId) -> bool {
        let closed = self.browser.close(tid);
        if closed {
            if self.viewer.get(tid).is_some() {
                self.set_front(tid, PaneFront::File);
            } else {
                self.pane_front.remove(&tid);
            }
        }
        closed
    }

    /// Opens (or replaces) the file slot of `tid` and brings it forward.
    /// Returns the document's generation.
    pub fn open_file(&mut self, tid: TerminalId, path: std::path::PathBuf, active: bool) -> u64 {
        let generation = self.viewer.open(tid, path, active);
        self.set_front(tid, PaneFront::File);
        generation
    }

    /// Closes the file slot only. A page still open comes forward; with
    /// nothing left the stored front is dropped. `true` when there was a file.
    pub fn close_file(&mut self, tid: TerminalId, active: bool) -> bool {
        let closed = self.viewer.close(tid, active);
        if closed {
            if self.browser.get(tid).is_some() {
                self.set_front(tid, PaneFront::Web);
            } else {
                self.pane_front.remove(&tid);
            }
        }
        closed
    }
}
