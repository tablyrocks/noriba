//! v0.5.0 (spec §4.7): a transparent surface above the viewer WebView for
//! toasts. Created when the platform reports its WebView exists; until
//! then toasts stay in the main pass (pixel snapshots unchanged).

use super::{App, PlatformBackend};
use crate::hit_test::HitTestMap;
use crate::widget_tree::node::ToastNodeView;
use crate::widget_tree::{WidgetNode, WidgetTree};

/// The toasts the overlay last presented and their hit targets. The toast
/// layer is a pure function of the toast views (no hover, no animation), so
/// while they are unchanged the overlay keeps showing that frame and is not
/// drawn again: a blink-only partial frame, or any frame without a toast
/// change, presents nothing on the overlay (mac.5b partial redraw holds).
/// Anything that loses the presented content (a resize, a DPI change, a new
/// or dropped overlay, a failed overlay frame) clears it.
pub(super) struct OverlayDrawn {
    pub(super) toasts: Vec<ToastNodeView>,
    /// Drawn without modal gating; `draw_frame` leaves them out under a
    /// modal, as the main pass does.
    pub(super) hits: HitTestMap,
}

/// The toast views of `tree`, in draw order.
pub(super) fn toast_views(tree: &WidgetTree) -> Vec<ToastNodeView> {
    tree.nodes
        .iter()
        .filter_map(|n| match n {
            WidgetNode::ToastOverlay { toasts } => Some(toasts.iter().cloned()),
            _ => None,
        })
        .flatten()
        .collect()
}

impl App {
    #[cfg(target_os = "windows")]
    pub(super) fn create_overlay(&self) -> Option<PlatformBackend> {
        let (w, h) = self.backend.size();
        match noriba_render::d2d::D2dBackend::new_overlay(&self.backend, w.max(1), h.max(1)) {
            Ok(b) => Some(b),
            Err(e) => {
                tracing::warn!(error = %e, "toast overlay unavailable; toasts may be hidden by the viewer");
                None
            }
        }
    }

    /// macOS (plan 3): the transparent `OverlayView` the platform created
    /// with the page, drawn with the main backend's font loader (a font
    /// handle indexes one loader's table, as for the modal sheets). The
    /// clear colour is set before the first frame: it does not reach a
    /// retained partial-frame texture.
    #[cfg(target_os = "macos")]
    pub(super) fn create_overlay(&self) -> Option<PlatformBackend> {
        use noriba_render::RenderBackend;
        let layer = self.window().viewer_overlay_layer()?;
        let fonts = self.backend.coretext_font_loader();
        match noriba_render::metal::MetalBackend::new_with_fonts(layer, fonts) {
            Ok(mut b) => {
                b.set_clear_color([0.0, 0.0, 0.0, 0.0]);
                b.set_layer_opaque(false);
                let (w, h) = self.backend.size();
                if let Err(e) = b.resize(w.max(1), h.max(1)) {
                    tracing::warn!(error = %e, "toast overlay resize failed");
                }
                if let Err(e) = b.set_dpi(self.present_scale()) {
                    tracing::warn!(error = %e, "toast overlay DPI failed");
                }
                Some(b)
            }
            Err(e) => {
                tracing::warn!(error = %e, "toast overlay unavailable; toasts may be hidden by the viewer");
                None
            }
        }
    }

    /// Adopt `overlay` (or drop it); its content must be drawn afresh.
    pub(super) fn set_overlay(&mut self, overlay: Option<PlatformBackend>) {
        self.overlay = overlay;
        self.overlay_drawn = None;
    }

    #[doc(hidden)]
    pub fn test_overlay_present_count(&self) -> Option<u64> {
        self.overlay.as_ref().map(|o| o.present_count())
    }

    /// Test-only: BGRA8 read-back (row 0 = top) of the overlay's last
    /// presented frame as `(pixels, width_px, height_px)`.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn test_read_overlay_bgra(&self) -> Option<(Vec<u8>, u32, u32)> {
        let overlay = self.overlay.as_ref()?;
        let (w, h) = overlay.last_presented.as_ref()?.size_px;
        let bgra = noriba_render::metal::test_support::read_texture_bgra(overlay)?;
        Some((bgra, w, h))
    }

    /// Test-only: stack one completion toast on `tid`.
    #[doc(hidden)]
    pub fn test_push_completion_toast(&mut self, tid: crate::state::ids::TerminalId) {
        use crate::state::session_status::{CommandRecord, CompletionToast};
        use std::time::{Duration, Instant, SystemTime};
        self.state.completion_toasts.push(CompletionToast {
            tid,
            record: CommandRecord {
                command: Some("cargo build".to_string()),
                start: Instant::now(),
                duration: Duration::from_secs(12),
                exit_code: Some(0),
                finished_at: SystemTime::now(),
            },
        });
    }
}
