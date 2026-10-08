//! v0.5.1: collapsing the sidebar into the rail. The keyboard shortcut,
//! the `«` / `»` buttons and the View menu item all end up here.

use super::App;

impl App {
    /// Flip `AppState::sidebar_collapsed`. `sidebar_width` is left alone
    /// so expanding restores the width. A splitter drag in progress is
    /// ended (the splitter is gone while collapsed and must not resize the
    /// hidden sidebar). The next frame relays the layout, which resizes
    /// the PTYs and moves the viewer like a splitter drag does.
    pub fn toggle_sidebar(&mut self) {
        self.end_splitter_drag();
        self.state.sidebar_collapsed = !self.state.sidebar_collapsed;
        self.mark_dirty();
        // Main window only: a modal blocks the toggle, so no modal window
        // shows anything that changed.
        self.window().invalidate();
    }
}
