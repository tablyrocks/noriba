//! v0.5.0 (spec §4.7): a transparent surface above the viewer WebView for
//! toasts. Created when the platform reports its WebView exists; until
//! then toasts stay in the main pass (pixel snapshots unchanged).

use super::{App, PlatformBackend};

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

    /// macOS draws its overlay in plan 3 (OverlayView).
    #[cfg(not(target_os = "windows"))]
    pub(super) fn create_overlay(&self) -> Option<PlatformBackend> {
        None
    }

    #[doc(hidden)]
    pub fn test_overlay_present_count(&self) -> Option<u64> {
        self.overlay.as_ref().map(|o| o.present_count())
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
