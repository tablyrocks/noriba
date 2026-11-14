//! Viewer keyboard focus on `App` (v0.5.0): the page takes keys only while
//! it is declared visible. Moved out of `viewer.rs` unchanged (#169, to make
//! room for the browser's focus rules, which sit beside these).

use super::App;
use crate::browser::pane::PaneFront;
use crate::viewer::surface::ViewerSurfaceSpec;

impl App {
    /// Move keyboard focus to / from the viewer page (the platform layer
    /// calls this when the page gains or loses real focus).
    pub fn set_viewer_focused(&mut self, focused: bool) {
        if self.state.viewer.focused != focused {
            self.state.viewer.focused = focused;
            self.invalidate();
        }
    }

    /// Whether the viewer may take keyboard focus: the active terminal has a
    /// viewer, the platform can show it, and the last frame declared its
    /// surface visible (not hidden by an inline modal, not laid out away).
    /// A page that is not on screen must never hold the keys.
    pub(in crate::app) fn viewer_focusable(&self) -> bool {
        self.state.viewer.platform_error.is_none()
            && self.state.active_terminal.is_some_and(|t| {
                self.viewer_declared == Some(t)
                    && self.state.viewer.get(t).is_some()
                    && self.state.effective_front(t) == Some(PaneFront::File)
            })
    }

    /// Phase B, before drawing: drop viewer focus when the frame about to
    /// be drawn cannot show the page (no viewer card in `tree`, an inline
    /// modal over it, or a platform error), so the declaration that follows
    /// carries `focus: false` and the cursor is drawn solid at once.
    pub(in crate::app) fn drop_viewer_focus_if_hidden(&mut self, tree_shows_viewer: bool) {
        let shown = tree_shows_viewer
            && !self.inline_modal_shown()
            && self.state.viewer.platform_error.is_none()
            && self.state.active_terminal.is_some_and(|t| {
                self.state.viewer.get(t).is_some()
                    && self.state.effective_front(t) == Some(PaneFront::File)
            });
        if !shown {
            self.set_viewer_focused(false);
        }
    }

    /// The page gained or lost real focus. Gaining it counts only for the
    /// active terminal's viewer while it is shown (switching terminals
    /// clears focus, and a late GotFocus must not focus a viewer that is no
    /// longer shown).
    pub fn on_viewer_platform_focus(&mut self, focused: bool) {
        if focused && !self.viewer_focusable() {
            // Still render once: the next declaration (focus: false) is
            // what lets the platform take real focus back from the page.
            self.invalidate();
            return;
        }
        self.set_viewer_focused(focused);
    }

    #[doc(hidden)]
    pub fn test_viewer_focused(&self) -> bool {
        self.state.viewer.focused
    }

    /// Whether the terminal cursor is drawn as if its window were focused:
    /// a focused viewer page hollows it (spec D6). Focus reports to the
    /// shell (`attention.rs`) deliberately keep using the window state.
    pub(in crate::app) fn grid_window_focused(&self) -> bool {
        self.state.window_state.focused && !self.state.viewer.focused && !self.state.browser.focused
    }

    /// Whether the active terminal's viewer page currently has focus.
    pub(in crate::app) fn viewer_has_focus(&self) -> bool {
        self.state.viewer.focused
            && self
                .state
                .active_terminal
                .is_some_and(|t| self.state.viewer.get(t).is_some())
    }

    /// The viewer body was clicked (the real page focus is the platform's).
    pub(in crate::app) fn viewer_focus_body(&mut self) {
        if self.viewer_focusable() {
            self.set_viewer_focused(true);
        }
    }

    /// The viewer focus shortcut / menu item: moves focus between the
    /// terminal and a page that can take it.
    pub(in crate::app) fn toggle_viewer_focus(&mut self) {
        if self.state.viewer.focused {
            self.set_viewer_focused(false);
        } else if self.state.browser.focused {
            self.set_browser_focused(false);
        } else if self.viewer_focusable() {
            self.set_viewer_focused(true);
        } else if self.browser_focusable() {
            self.set_browser_focused(true);
        }
    }

    /// Record what the frame just presented declared (see
    /// `viewer_focusable`).
    pub(in crate::app) fn note_viewer_declared(&mut self, surface: Option<&ViewerSurfaceSpec>) {
        self.viewer_declared = surface.filter(|s| s.visible).map(|s| s.terminal);
    }
}
