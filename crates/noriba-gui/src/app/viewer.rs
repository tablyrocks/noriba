//! Viewer header operations on `App` (v0.5.0).

use noriba_config::settings::PersistedCopyFormat;
use noriba_viewer::quote::CopyFormat;

use super::App;
use crate::state::ids::TerminalId;
use crate::viewer::state::ViewMode;

impl App {
    pub fn viewer_set_mode(&mut self, tid: TerminalId, mode: ViewMode) {
        if let Some(s) = self.state.viewer.get_mut(tid)
            && s.mode != mode
        {
            s.mode = mode;
            self.mark_dirty();
            self.invalidate();
        }
    }

    pub fn viewer_set_copy_format(&mut self, format: CopyFormat) {
        self.state.viewer.copy_format = format;
        self.settings.viewer.copy_format = match format {
            CopyFormat::Quote => PersistedCopyFormat::Quote,
            CopyFormat::Plain => PersistedCopyFormat::Plain,
        };
        self.mark_settings_dirty();
        self.invalidate();
    }

    pub fn close_viewer(&mut self, tid: TerminalId) {
        if self.state.viewer.close(tid) {
            self.mark_dirty();
            self.invalidate();
        }
    }

    /// The viewer body was clicked (the real page focus is the platform's).
    pub(super) fn viewer_focus_body(&mut self) {
        self.state.viewer.focused = true;
        self.invalidate();
    }

    /// Test-only: the hit rect of `id` in DIP, from the last drawn frame.
    #[doc(hidden)]
    pub fn test_widget_rect(
        &self,
        id: &crate::widget_id::WidgetId,
    ) -> Option<noriba_gallery::primitives::Rect> {
        self.hits.rect_of(id)
    }
}
