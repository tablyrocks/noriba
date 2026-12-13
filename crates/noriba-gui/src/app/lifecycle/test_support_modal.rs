//! Modal and Notice `test_*` helpers for `App`, split out of
//! `test_support.rs` (#359) to keep that file under ~1,000 lines.

#[cfg(target_os = "macos")]
use noriba_gallery::primitives::Rect;

use super::super::App;

impl App {
    /// Test-only: push a dummy modal for predicate testing (does not go
    /// through `App::push_modal`'s focus bookkeeping).
    #[doc(hidden)]
    pub fn test_push_dummy_modal(&mut self) {
        self.state
            .modal_stack
            .push(crate::state::modal::Modal::exit_app(0));
    }

    /// Test-only (#359): let the top modal's closing animation finish (backdate
    /// its start by 1 s) and drive it, so its `on_complete` runs.
    #[doc(hidden)]
    pub fn test_finish_modal_close(&mut self) {
        if let Some(crate::state::modal::ModalAnimation::Closing { started_at, .. }) =
            self.state.modal_stack.last_mut().map(|m| &mut m.animation)
        {
            *started_at = std::time::Instant::now() - std::time::Duration::from_secs(1);
        }
        self.drive_modal_animation();
    }

    /// Test-only (#359): how many Notices wait for the modal stack to empty.
    #[doc(hidden)]
    pub fn test_pending_notice_count(&self) -> usize {
        self.pending_notices.len()
    }

    /// Test-only: pop the top modal.
    #[doc(hidden)]
    pub fn test_pop_modal(&mut self) {
        self.state.modal_stack.pop();
        self.pop_modal_surface();
    }

    /// Test-only: draw modals over the main window even where native
    /// surfaces exist (the Windows window, the macOS sheet), as the creation
    /// fallback does, so OS-neutral tests of the inline modal (scrim
    /// included) run on both OSes.
    #[doc(hidden)]
    pub fn test_force_inline_modals(&mut self) {
        self.force_inline_modals = true;
        self.sync_modal_surfaces();
    }

    /// Test-only: paint every native modal now, as their paint callbacks
    /// would (tests have no run loop), so `hit_test_at` answers from the
    /// top modal. A headless macOS window has no sheet to draw into: its
    /// top modal's hit map comes from an offscreen draw of the same
    /// `draw_modal_window`. A no-op where modals are inline.
    #[doc(hidden)]
    pub fn test_render_modal_surfaces(&mut self) {
        for index in 0..self.state.modal_stack.len() {
            self.render_modal_surface(index);
        }
        #[cfg(target_os = "macos")]
        if self.modal_is_native() && self.window().modal_surface_count() == 0 {
            self.test_paint_top_modal_hits_offscreen();
        }
    }

    /// Test-only (macOS headless): make a headless window present modals
    /// natively, then re-declare the current stack.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn test_headless_native_modals(&mut self) {
        self.window().test_set_headless_native_modals(true);
        self.sync_modal_surfaces();
    }

    /// Build the top modal's hit map from an offscreen Metal draw of its
    /// native surface (`test_render_modal_surfaces` on a headless window).
    #[cfg(target_os = "macos")]
    fn test_paint_top_modal_hits_offscreen(&mut self) {
        let scale = self.input_scale();
        self.feed_network_live();
        let Some(modal) = self.state.modal_stack.last_mut() else {
            return;
        };
        let (w, h) = modal.desired_size();
        let form_view = modal.build_form_view(&self.state.projects, Rect::new(0.0, 0.0, w, h));
        let size_px = (
            ((w * scale).round() as u32).max(1),
            ((h * scale).round() as u32).max(1),
        );
        let (fonts, palette) = (&self.fonts, &self.palette);
        let mut hits = crate::hit_test::HitTestMap::new();
        let drawn = self
            .backend
            .render_offscreen(size_px.0, size_px.1, scale, |canvas| {
                // `render_offscreen` runs the closure several times; keep
                // the last run's map.
                hits = crate::hit_test::HitTestMap::new();
                crate::widget_tree::draw::draw_modal_window(
                    canvas,
                    fonts,
                    palette,
                    &form_view,
                    (w, h),
                    &mut hits,
                );
            });
        if let Err(err) = drawn {
            tracing::error!(%err, "offscreen modal hit map failed");
            return;
        }
        self.modal_hits = hits;
        self.refresh_ime_windows();
    }
}
