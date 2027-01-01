//! #139: hiding and showing the preview carousel of the active project.

use super::App;

impl App {
    /// Hide the active project's previews, or show them again (spec section 3.7).
    /// Does nothing without two or more rows.
    pub fn toggle_previews(&mut self) {
        let Some(pid) = self.state.active_project else {
            return;
        };
        if !self.state.previews_toggle_available(pid) {
            return;
        }
        // A hide made for an old row set is already shown, so drop it before the flip.
        self.state.reset_changed_previews_hidden(pid);
        if !self.state.toggle_previews_hidden(pid) {
            return;
        }
        self.cancel_preview_drag();
        self.mark_dirty();
        self.push_wants();
        self.window().invalidate();
    }

    /// Drop a hide that no longer matches the active project's rows, just before
    /// the widget tree is built.
    pub(super) fn sync_previews_hidden(&mut self) {
        let Some(pid) = self.state.active_project else {
            return;
        };
        if self.state.reset_changed_previews_hidden(pid) {
            self.mark_dirty();
            self.push_wants();
        }
    }
}
