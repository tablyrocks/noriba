//! #397: a lost GPU device. `D2dBackend` rebuilds the device itself on the
//! next `begin_frame` (see `noriba-render`'s recovery); while that fails the
//! frame returns `RenderError::DeviceLost`, and the App asks for another
//! frame on a `DeadlineKind::DeviceRecovery` deadline with a doubling delay.
//! Once the backend reports a new `device_generation`, the App forgets what
//! it kept about the old device's layers.

use std::time::{Duration, Instant};

use noriba_render::{RenderBackend, RenderError};

use super::{App, AppError, DeadlineKind};

/// The first retry delay after a lost frame.
const DEVICE_RETRY_INITIAL: Duration = Duration::from_millis(250);
/// The retry delay never grows past this.
const DEVICE_RETRY_CAP: Duration = Duration::from_secs(4);

/// The delay after `previous`: `INITIAL` for the first loss, then doubling up
/// to `CAP` (pure).
fn next_device_retry(previous: Option<Duration>) -> Duration {
    previous.map_or(DEVICE_RETRY_INITIAL, |d| (d * 2).min(DEVICE_RETRY_CAP))
}

impl App {
    /// Called once per Phase B frame result. A `DeviceLost` frame arms the
    /// next retry; a presented frame ends the sequence, so the next loss
    /// starts again at 250 ms. Any other error leaves the retry as it is.
    pub(super) fn on_frame_result_device<T>(&mut self, result: &Result<T, AppError>, now: Instant) {
        match result {
            Err(AppError::Render(RenderError::DeviceLost(reason))) => {
                let delay = next_device_retry(self.device_retry);
                self.device_retry = Some(delay);
                tracing::warn!(
                    delay_ms = delay.as_millis() as u64,
                    %reason,
                    "GPU device lost; retrying the rebuild"
                );
                // Nothing was presented, so the deadlines that made this frame
                // due are still armed in the past; they would keep the earliest
                // deadline reached and repaint at once, in a loop.
                self.frame_deadlines.frame_lost(now);
                self.disarm_redrawn_wake_ups();
                // The frame that failed is the retry (or a frame in between): a new
                // retry replaces whatever deadline was pending, or `arm` would keep
                // the earlier one and the delay would never grow.
                self.frame_deadlines.disarm(DeadlineKind::DeviceRecovery);
                self.arm_frame_deadline(DeadlineKind::DeviceRecovery, now + delay);
            }
            Ok(_) => {
                self.device_retry = None;
                self.frame_deadlines.disarm(DeadlineKind::DeviceRecovery);
            }
            Err(_) => {}
        }
    }

    /// Top of Phase B, before the preview cards are planned: when the backend
    /// rebuilt its device since the last frame, every kept card image is gone
    /// with the old device, so forget the cards (each refreshes on this
    /// frame) and repaint what the main frame does not draw (native modals).
    /// The generation changes inside the `begin_frame` of the frame that
    /// recovers, which already drew everything fresh; seeing it at the start
    /// of the next frame is enough.
    pub(super) fn sync_device_generation(&mut self) {
        let generation = RenderBackend::device_generation(&self.backend);
        if generation == self.seen_device_generation {
            return;
        }
        self.seen_device_generation = generation;
        self.preview_cache.frame_failed();
        self.invalidate();
        // The status popup is its own window, outside `invalidate`: its image
        // is gone with the old device only if it shares it, and its own
        // backend may have rebuilt too, so draw it again (it recovers in its
        // own `begin_frame`).
        if self.status_popup.is_some() {
            self.render_status_popup();
        }
    }

    /// After a lost frame, drop the timed wake-ups that only ask for a redraw
    /// and that every full frame arms again, so that during a loss only
    /// `DeviceRecovery` paces the retries: a spinner re-armed on every lost
    /// frame (15 fps) would otherwise spend the five hardware attempts in
    /// about 0.3 s, and a driver reset of ~2 s would end on WARP for a minute.
    ///
    /// The order makes this stick: Phase B arms these kinds before it draws, and
    /// `on_frame_result_device` runs after the draw. The retry is a full frame
    /// and arms them again (`sync_status_motion_deadline`,
    /// `sync_sidebar_age_deadline` and `plan_preview_cards` in Phase B,
    /// `sync_status_label_deadline` in Phase A).
    ///
    /// Kept on purpose: every kind whose expiry does Phase A work (`PageRequest`,
    /// `Mirror`, `StatusItemAge`, `RailAutoScroll`, `Delivery`, `MessagingNotice`),
    /// and `Tooltip` / `BrowserNotice`: an event arms them once and no frame
    /// re-arms them, so dropping one would lose it (a tooltip that never shows,
    /// a notice that never ends); one expiry costs one early attempt, not a
    /// loop. `EchoFallback` and `AmbientOutput` are already cleared by
    /// `FrameDeadlines::frame_lost`.
    fn disarm_redrawn_wake_ups(&mut self) {
        for kind in [
            DeadlineKind::Spin,
            DeadlineKind::Bounce,
            DeadlineKind::SidebarMotion,
            DeadlineKind::PreviewRefresh,
            DeadlineKind::StatusLabel,
            DeadlineKind::SidebarAge,
        ] {
            self.frame_deadlines.disarm(kind);
        }
    }

    /// A presented frame during which the backend rebuilt its device
    /// (`generation_before` was read before the draw). On Windows the frame
    /// can be a partial `WM_PAINT`: the device is rebuilt in its `begin_frame`
    /// and only the update rect is drawn on the fresh buffer, so ask for one
    /// more, full, frame (it survives the `ValidateRect` that follows the paint).
    pub(super) fn after_presented_frame_device(&mut self, generation_before: u64) {
        if RenderBackend::device_generation(&self.backend) != generation_before {
            self.window().request_frame_after_render();
        }
    }
}
