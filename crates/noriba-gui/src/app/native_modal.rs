//! Native modal windows, `App` side (Windows since v0.4.19, macOS sheets
//! since v0.4.20).
//!
//! `App` keeps owning every modal's state (`AppState::modal_stack`) and
//! routes their input through the shared `InputRouter` as before; this
//! module only keeps the native windows in step with the stack
//! (`Window::set_modal_surfaces`) and paints them. While a native modal is
//! up, input reaches `App` with coordinates relative to the modal window's
//! client area, so `hit_test_at` and `input_scale` answer from the modal
//! window (see `platform/windows/modal.rs` / `platform/macos/modal.rs` for
//! the OS side).

use noriba_gallery::primitives::Rect;

use crate::hit_test::HitTestMap;
use crate::modal_surface::ModalSurfaceSpec;
use crate::state::modal::ModalAnimation;
use crate::widget_id::WidgetId;
use crate::widget_tree::draw::draw_modal_window;

use super::App;

impl App {
    /// `push_modal` just pushed a modal: give it a native window.
    pub(super) fn push_modal_surface(&mut self) {
        let id = self.next_modal_surface_id;
        self.next_modal_surface_id += 1;
        self.modal_surface_ids.push(id);
        self.modal_hits = HitTestMap::new();
        self.sync_modal_surfaces();
    }

    /// `pop_modal` just popped a modal: drop its native window.
    pub(super) fn pop_modal_surface(&mut self) {
        // Test helpers push and pop without an id; any id above the stack
        // belongs to a modal that is gone.
        self.modal_surface_ids
            .truncate(self.state.modal_stack.len());
        self.modal_hits = HitTestMap::new();
        self.sync_modal_surfaces();
    }

    /// Declare one native window per modal (bottom to top). A stack holding
    /// a modal pushed without `push_modal` (test helpers), or a test that
    /// forced inline modals, asks for none and is drawn inline.
    pub(super) fn sync_modal_surfaces(&mut self) {
        let aligned = self.modal_surface_ids.len() == self.state.modal_stack.len();
        let specs = if self.force_inline_modals || !aligned {
            Vec::new()
        } else {
            self.state
                .modal_stack
                .iter()
                .zip(&self.modal_surface_ids)
                .map(|(modal, &id)| {
                    let (width_dip, height_dip) = modal.desired_size();
                    ModalSurfaceSpec {
                        id,
                        width_dip,
                        height_dip,
                        background_rgb: (
                            self.palette.surface.r,
                            self.palette.surface.g,
                            self.palette.surface.b,
                        ),
                    }
                })
                .collect()
        };
        // The surfaces draw with the main backend's font loader: `App.fonts`
        // handles index into its table.
        #[cfg(target_os = "windows")]
        let fonts = self.backend.dwrite_font_loader();
        #[cfg(target_os = "macos")]
        let fonts = self.backend.coretext_font_loader();
        self.window().set_modal_surfaces(specs, Some(fonts));
        self.refresh_modal_presentation();
    }

    /// Paint the modal at stack `index` into its native window (its
    /// `WM_PAINT`). The form is laid out against the window's own client
    /// area, so the geometry the modal's state keeps (text field caret,
    /// list scrollbar tracks) is in that window's coordinates; for the top
    /// modal the hit map drawn alongside becomes `hit_test_at`'s source.
    pub fn render_modal_surface(&mut self, index: usize) {
        // macOS: no sheet frames while the main window is minimized or
        // occluded (v0.4.20 spec §5.2).
        #[cfg(target_os = "macos")]
        if self.state.window_state.is_hidden() {
            return;
        }
        self.feed_modal_live();
        let Some(modal) = self.state.modal_stack.get_mut(index) else {
            return;
        };
        let (w, h) = modal.desired_size();
        let form_view = modal.build_form_view(&self.state.projects, Rect::new(0.0, 0.0, w, h));
        let mut hits = HitTestMap::new();
        let (fonts, palette) = (&self.fonts, &self.palette);
        let drawn = self.window().draw_modal_surface(index, |canvas, size_dip| {
            draw_modal_window(canvas, fonts, palette, &form_view, size_dip, &mut hits);
        });
        match drawn {
            Ok(true) if index + 1 == self.state.modal_stack.len() => {
                self.modal_hits = hits;
                // The caret may have moved with the layout; keep the IME's
                // candidate window under it.
                self.refresh_ime_windows();
            }
            Ok(_) => {}
            // #397: a lost device is rebuilt by the modal's own backend on its next
            // paint; it is expected, not a failure.
            Err(err @ noriba_render::RenderError::DeviceLost(_)) => {
                tracing::warn!(%err, "native modal draw lost the GPU device");
            }
            Err(err) => tracing::error!(%err, "native modal draw failed"),
        }
    }

    /// The native modal window at stack `index` was asked to close (✕,
    /// Alt+F4, the system menu): cancel it like Escape does. Only the top
    /// modal can receive this — every window below it is disabled.
    pub fn on_modal_close_request(&mut self, index: usize) {
        let Some(top) = self.state.modal_stack.last() else {
            return;
        };
        if index + 1 != self.state.modal_stack.len()
            || matches!(top.animation, ModalAnimation::Closing { .. })
        {
            return;
        }
        self.close_top_modal_cancel();
    }

    /// Native modal windows appeared or went away (or one changed DPI, or
    /// a macOS sheet that waited behind another one was shown) after the
    /// last dispatch: a creation failure switched the stack to inline, and
    /// a new window needs its IME anchor.
    pub fn on_modal_surfaces_changed(&mut self) {
        // #169: a download confirmation counts its Save guard from when it
        // is really in front of the user. A native surface is made (and on
        // macOS a sheet may be shown) after the modal was pushed, so the
        // guard starts over here.
        self.restart_download_guards();
        self.refresh_modal_presentation();
        self.refresh_ime_windows();
        // #354: the top window may be a new one; give it the passcode IME state.
        self.reapply_ime_gate();
        self.invalidate();
    }

    /// `App` is going away: tear its native modal windows down now (outside
    /// any dispatch, so at once) rather than from the thread-local's
    /// destructor at thread exit.
    pub(super) fn drop_modal_surfaces(&mut self) {
        self.modal_surface_ids.clear();
        self.window().set_modal_surfaces(Vec::new(), None);
    }

    /// Test-only: centre of `widget` in the top native modal window's client
    /// area, in physical pixels, from its last paint.
    #[doc(hidden)]
    pub fn test_modal_widget_center_px(&self, widget: &WidgetId) -> Option<(i32, i32)> {
        let rect = self.modal_hits.rect_of(widget)?;
        let s = self.input_scale();
        Some((
            ((rect.x + rect.width / 2.0) * s) as i32,
            ((rect.y + rect.height / 2.0) * s) as i32,
        ))
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.drop_modal_surfaces();
    }
}
