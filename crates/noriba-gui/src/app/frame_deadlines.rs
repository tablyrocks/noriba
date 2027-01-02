//! v0.5.10 (spec §5 D): frames that must happen at a time, not on an event.
//!
//! `FrameDeadlines` is pure: one optional deadline per [`DeadlineKind`]
//! (the 32 ms echo fallback after a key, the 100 ms preview-card refresh,
//! the deadline of a request parked for the viewer page).
//! `App::arm_frame_deadline` arms one and asks the window for a wake-up at
//! the new earliest; the window coalesces (it keeps only its earliest
//! pending wake-up). On Windows the wake-up arrives as `on_deadline`, which
//! repaints only when a deadline is really due and otherwise re-arms the
//! earliest one (the wake-up was for a deadline a frame already cleared).
//! Every presented frame calls `finish_frame_deadlines`, which clears what
//! that frame satisfied and re-arms what is left, so a deadline never needs
//! a frame of its own once an earlier frame has passed it.

use std::time::{Duration, Instant};

use noriba_terminal::FedChange;

use super::{App, InputRouter};

/// How long a key that only went to the shell waits for the echo before a
/// frame is drawn anyway (spec §4 C: PSReadLine echoes in ~16 ms p50, ~25 ms
/// max).
pub const ECHO_FALLBACK: Duration = Duration::from_millis(32);

/// Wake-ups run a few ms late; a grid point this close before the asked
/// time still counts when snapping an ambient deadline.
pub const AMBIENT_SNAP_SLACK: Duration = Duration::from_millis(20);

/// Why a frame is wanted at a given time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeadlineKind {
    /// Show the screen even if the shell has not echoed a key yet.
    EchoFallback,
    /// Redraw a preview card whose refresh was held back by the throttle.
    PreviewRefresh,
    /// v0.5.14: run Phase A when a request parked for the viewer page
    /// reaches its deadline, so it is answered "did not answer" on time.
    PageRequest,
    /// #87: publish a screen held back by the mirror throttle.
    Mirror,
    /// #90: refresh the wait age (`✋ 3m`) shown in the sidebar's
    /// ELSEWHERE section, once a minute.
    SidebarAge,
    /// #140: the next frame of the sidebar's bounce.
    SidebarMotion,
    /// #158: the next frame of the bounce, a burst every `BOUNCE_FRAME` during
    /// the hop and one wake-up at the next hop's start while it rests; off the
    /// ambient grid.
    Bounce,
    /// #272: the next frame of the working-agent spinner, every `SPIN_FRAME`
    /// while one shows; off the ambient grid.
    Spin,
    /// #144: refresh the wait age the tray popup shows; its frame only
    /// needs Phase A, which runs whether or not the window is hidden.
    StatusItemAge,
    /// #148: draw background output, or anything a deferred frame left
    /// undrawn, on the shared ambient tick.
    AmbientOutput,
    /// #158: the next visible change of the active terminal's header label
    /// ("Running — Ns", "Question — 3s", "Waiting for input — 2m"), on the
    /// ambient grid (`App::sync_status_label_deadline`); #160: also the end of
    /// the residual "exit N in Ns" label.
    StatusLabel,
    /// #169: a browser notice or the URL field's highlight ends.
    BrowserNotice,
    /// #238: the tooltip's show delay ends; off the ambient grid so it shows at 500 ms.
    Tooltip,
    /// #239: the next auto-scroll step of a rail drag held near the rail's
    /// edge; never ambient.
    RailAutoScroll,
    /// #288: write the next step of a queued delivery (a held paste, or the Enter of one); only needs Phase A, which runs whether or not the window is hidden.
    Delivery,
    /// #357: show (or drop) the project mismatch notice that the 30 minute interval held back; only needs
    /// Phase A, which runs whether or not the window is hidden.
    MessagingNotice,
    /// #397: retry rebuilding a lost GPU device; never ambient.
    DeviceRecovery,
    /// #479: a resize a viewer caused that `FIT_RESIZE_INTERVAL` held back, the end of a lost viewer's grace, or
    /// this PC's own fit waiting out `FIT_SETTLE`; only needs Phase A, which runs whether or not the window is hidden.
    RemoteFit,
}

impl DeadlineKind {
    /// #148: whether this kind is drawn on the shared ambient grid.
    pub fn is_ambient(self) -> bool {
        matches!(
            self,
            DeadlineKind::AmbientOutput
                | DeadlineKind::PreviewRefresh
                | DeadlineKind::SidebarMotion
                | DeadlineKind::StatusLabel
        )
    }
}

/// The pending deadline of each kind (pure).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameDeadlines {
    echo_fallback: Option<Instant>,
    preview_refresh: Option<Instant>,
    page_request: Option<Instant>,
    mirror: Option<Instant>,
    sidebar_age: Option<Instant>,
    sidebar_motion: Option<Instant>,
    bounce: Option<Instant>,
    spin: Option<Instant>,
    status_item_age: Option<Instant>,
    ambient_output: Option<Instant>,
    status_label: Option<Instant>,
    browser_notice: Option<Instant>,
    tooltip: Option<Instant>,
    rail_auto_scroll: Option<Instant>,
    delivery: Option<Instant>,
    messaging_notice: Option<Instant>,
    device_recovery: Option<Instant>,
    remote_fit: Option<Instant>,
    /// #148: the origin of the ambient grid, set by the first snap.
    ambient_origin: Option<Instant>,
}

impl FrameDeadlines {
    /// Arm `kind` at `at`, keeping the earlier deadline when one of that
    /// kind is already armed and still ahead of `now`. A slot already past
    /// due at `now` (its wake-up fired but no frame could be presented:
    /// hidden window, sync pending, draw error) is replaced, or it would
    /// swallow every later arm without a wake-up. Returns the new earliest
    /// deadline when the window must be asked for a wake-up: it moved
    /// earlier, there was none, or the previous one is already past.
    pub fn arm(&mut self, kind: DeadlineKind, at: Instant, now: Instant) -> Option<Instant> {
        let before = self.earliest();
        let slot = match kind {
            DeadlineKind::EchoFallback => &mut self.echo_fallback,
            DeadlineKind::PreviewRefresh => &mut self.preview_refresh,
            DeadlineKind::PageRequest => &mut self.page_request,
            DeadlineKind::Mirror => &mut self.mirror,
            DeadlineKind::SidebarAge => &mut self.sidebar_age,
            DeadlineKind::SidebarMotion => &mut self.sidebar_motion,
            DeadlineKind::Bounce => &mut self.bounce,
            DeadlineKind::Spin => &mut self.spin,
            DeadlineKind::StatusItemAge => &mut self.status_item_age,
            DeadlineKind::AmbientOutput => &mut self.ambient_output,
            DeadlineKind::StatusLabel => &mut self.status_label,
            DeadlineKind::BrowserNotice => &mut self.browser_notice,
            DeadlineKind::Tooltip => &mut self.tooltip,
            DeadlineKind::RailAutoScroll => &mut self.rail_auto_scroll,
            DeadlineKind::Delivery => &mut self.delivery,
            DeadlineKind::MessagingNotice => &mut self.messaging_notice,
            DeadlineKind::DeviceRecovery => &mut self.device_recovery,
            DeadlineKind::RemoteFit => &mut self.remote_fit,
        };
        *slot = Some(match *slot {
            Some(cur) if cur > now => cur.min(at),
            _ => at,
        });
        let after = self.earliest()?;
        before
            .is_none_or(|b| b <= now || after < b)
            .then_some(after)
    }

    /// #148: the first point `>= at - AMBIENT_SNAP_SLACK` of the grid `origin + k * interval`
    /// shared by every ambient deadline; the first call sets the origin.
    pub fn snap_ambient(&mut self, at: Instant, interval: Duration) -> Instant {
        let origin = match self.ambient_origin {
            Some(o) if o <= at => o,
            _ => {
                self.ambient_origin = Some(at);
                return at;
            }
        };
        let step = interval.as_nanos();
        if step == 0 {
            return at;
        }
        let from = at.checked_sub(AMBIENT_SNAP_SLACK).unwrap_or(at).max(origin);
        let k = from.duration_since(origin).as_nanos().div_ceil(step);
        origin + Duration::from_nanos((k * step) as u64)
    }

    /// #148: the first point of the ambient grid strictly after `now`, with no
    /// slack: a frame deferred at `now` must not be drawn at once. The first
    /// call sets the origin to `now`.
    pub fn snap_ambient_after(&mut self, now: Instant, interval: Duration) -> Instant {
        let origin = *self.ambient_origin.get_or_insert(now);
        let step = interval.as_nanos();
        if step == 0 {
            return now;
        }
        if origin > now {
            // The grid runs backwards from an origin a re-arm set ahead of now.
            let ahead = origin.duration_since(now).as_nanos() % step;
            return now + Duration::from_nanos(if ahead == 0 { step } else { ahead } as u64);
        }
        let k = now.duration_since(origin).as_nanos() / step + 1;
        origin + Duration::from_nanos((k * step) as u64)
    }

    /// Drop the deadline of `kind` (what it was armed for is gone).
    pub fn disarm(&mut self, kind: DeadlineKind) {
        let slot = match kind {
            DeadlineKind::EchoFallback => &mut self.echo_fallback,
            DeadlineKind::PreviewRefresh => &mut self.preview_refresh,
            DeadlineKind::PageRequest => &mut self.page_request,
            DeadlineKind::Mirror => &mut self.mirror,
            DeadlineKind::SidebarAge => &mut self.sidebar_age,
            DeadlineKind::SidebarMotion => &mut self.sidebar_motion,
            DeadlineKind::Bounce => &mut self.bounce,
            DeadlineKind::Spin => &mut self.spin,
            DeadlineKind::StatusItemAge => &mut self.status_item_age,
            DeadlineKind::AmbientOutput => &mut self.ambient_output,
            DeadlineKind::StatusLabel => &mut self.status_label,
            DeadlineKind::BrowserNotice => &mut self.browser_notice,
            DeadlineKind::Tooltip => &mut self.tooltip,
            DeadlineKind::RailAutoScroll => &mut self.rail_auto_scroll,
            DeadlineKind::Delivery => &mut self.delivery,
            DeadlineKind::MessagingNotice => &mut self.messaging_notice,
            DeadlineKind::DeviceRecovery => &mut self.device_recovery,
            DeadlineKind::RemoteFit => &mut self.remote_fit,
        };
        *slot = None;
    }

    /// A frame was presented at `now`: it shows whatever output arrived, so
    /// the echo fallback and the #148 ambient output are satisfied; a
    /// preview refresh, sidebar motion or page-request deadline only once due.
    pub fn rendered(&mut self, now: Instant) {
        self.echo_fallback = None;
        // #148: any presented frame shows the background output too.
        self.ambient_output = None;
        for slot in [
            &mut self.preview_refresh,
            &mut self.page_request,
            &mut self.mirror,
            &mut self.sidebar_age,
            &mut self.sidebar_motion,
            &mut self.bounce,
            &mut self.spin,
            &mut self.status_item_age,
            &mut self.status_label,
            &mut self.browser_notice,
            &mut self.tooltip,
            &mut self.rail_auto_scroll,
            &mut self.delivery,
            &mut self.messaging_notice,
            &mut self.remote_fit,
        ] {
            if slot.is_some_and(|at| at <= now) {
                *slot = None;
            }
        }
    }

    /// #397: a frame at `now` was lost (the GPU device could not be rebuilt).
    /// Nothing reached the screen, so `rendered` did not run and every slot
    /// that made this frame due is still armed in the past; left there, the
    /// earliest deadline stays `<= now` and `arm` asks the window to repaint
    /// at once, turning a lost device into a back-to-back repaint loop. The
    /// retry frame redraws everything anyway, so this is `rendered` (the echo
    /// fallback and the ambient output even when not yet due, every other slot
    /// only once due) plus the `DeviceRecovery` retry that made this frame.
    pub fn frame_lost(&mut self, now: Instant) {
        self.rendered(now);
        if self.device_recovery.is_some_and(|at| at <= now) {
            self.device_recovery = None;
        }
    }

    /// Whether a key's echo is awaited (an `EchoFallback` deadline is
    /// armed and no frame has been presented since).
    pub fn awaits_echo(&self) -> bool {
        self.echo_fallback.is_some()
    }

    /// v0.5.10 (Task 13): whether a frame may stay undrawn after Phase A
    /// took in output that changed `fed` (`None`: took in nothing). Only
    /// while a key's echo is awaited and no deadline is due, and only for
    /// output that changed nothing visible but the cursor visibility
    /// (PSReadLine hides the cursor ~2 ms after a key, ~15 ms before the
    /// echo). The echo's own chunk wakes the next frame, and the
    /// `EchoFallback` deadline, still armed, paints if it never comes.
    pub fn may_skip_frame(&self, fed: Option<FedChange>, now: Instant) -> bool {
        fed.is_some_and(|change| change < FedChange::Content)
            && self.awaits_echo()
            && !self.due(now)
    }

    /// Whether any armed deadline has been reached.
    pub fn due(&self, now: Instant) -> bool {
        self.earliest().is_some_and(|at| at <= now)
    }

    /// Test-only: the deadline armed for `kind`.
    #[doc(hidden)]
    pub fn deadline_of(&self, kind: DeadlineKind) -> Option<Instant> {
        match kind {
            DeadlineKind::EchoFallback => self.echo_fallback,
            DeadlineKind::PreviewRefresh => self.preview_refresh,
            DeadlineKind::PageRequest => self.page_request,
            DeadlineKind::Mirror => self.mirror,
            DeadlineKind::SidebarAge => self.sidebar_age,
            DeadlineKind::SidebarMotion => self.sidebar_motion,
            DeadlineKind::Bounce => self.bounce,
            DeadlineKind::Spin => self.spin,
            DeadlineKind::StatusItemAge => self.status_item_age,
            DeadlineKind::AmbientOutput => self.ambient_output,
            DeadlineKind::StatusLabel => self.status_label,
            DeadlineKind::BrowserNotice => self.browser_notice,
            DeadlineKind::Tooltip => self.tooltip,
            DeadlineKind::RailAutoScroll => self.rail_auto_scroll,
            DeadlineKind::Delivery => self.delivery,
            DeadlineKind::MessagingNotice => self.messaging_notice,
            DeadlineKind::DeviceRecovery => self.device_recovery,
            DeadlineKind::RemoteFit => self.remote_fit,
        }
    }

    /// The earliest armed deadline.
    pub fn earliest(&self) -> Option<Instant> {
        [
            self.echo_fallback,
            self.preview_refresh,
            self.page_request,
            self.mirror,
            self.sidebar_age,
            self.sidebar_motion,
            self.bounce,
            self.spin,
            self.status_item_age,
            self.ambient_output,
            self.status_label,
            self.browser_notice,
            self.tooltip,
            self.rail_auto_scroll,
            self.delivery,
            self.messaging_notice,
            self.device_recovery,
            self.remote_fit,
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

impl App {
    /// Arm a deadline frame of `kind` at `at` and, when it became the
    /// earliest, ask the window to wake at it.
    pub fn arm_frame_deadline(&mut self, kind: DeadlineKind, at: Instant) {
        if let Some(earliest) = self.frame_deadlines.arm(kind, at, Instant::now()) {
            self.window().request_frame_at(earliest);
        }
    }

    /// #148: arm an ambient `kind` at `at` snapped to the shared tick grid
    /// (the motion interval: 100 ms, 250 ms deferred on battery; #158: the
    /// bounce itself uses the off-grid `Bounce` kind unless deferred).
    pub fn arm_ambient_deadline(&mut self, kind: DeadlineKind, at: Instant) {
        debug_assert!(kind.is_ambient());
        let interval_ms = self.ambient_frame_interval_ms();
        let at = self
            .frame_deadlines
            .snap_ambient(at, Duration::from_millis(interval_ms));
        self.arm_frame_deadline(kind, at);
    }

    /// #148: arm `AmbientOutput` for output taken in at `now`, on the first
    /// grid point strictly after it (`FrameDeadlines::snap_ambient_after`).
    pub fn arm_ambient_output(&mut self, now: Instant) {
        let interval_ms = self.ambient_frame_interval_ms();
        let at = self
            .frame_deadlines
            .snap_ambient_after(now, Duration::from_millis(interval_ms));
        self.arm_frame_deadline(DeadlineKind::AmbientOutput, at);
    }

    /// End of a presented frame (`render`'s Phase B): clear the deadlines
    /// it satisfied and re-arm the window for the earliest one left (the
    /// window coalesces, so repeating an already-pending wake-up is free).
    pub(super) fn finish_frame_deadlines(&mut self, now: Instant) {
        self.frame_deadlines.rendered(now);
        if let Some(at) = self.frame_deadlines.earliest() {
            self.window().request_frame_at(at);
        }
    }
}

impl InputRouter {
    /// The window's deadline wake-up fired: repaint when a deadline is due,
    /// otherwise re-arm the earliest one (a frame in between cleared the
    /// deadline this wake-up was for). Never repaints for nothing. Every
    /// deadline kind concerns the main window (the echo of a key the shell
    /// got, a preview card, the #140 / #158 sidebar motion frame), so native modal
    /// windows are not repainted.
    pub fn on_deadline(&mut self, app: &mut App) {
        // #144 / #154 / #288 / #357 / #479: a hidden window presents no frame; the tray age, the publish throttle, a queued delivery, a held-back messaging notice and a remote fit still need Phase A.
        if app.state.window_state.is_hidden()
            && app.wake_hidden_for_phase_a_deadlines(Instant::now())
        {
            return;
        }
        if app.frame_deadlines.due(Instant::now()) {
            app.window().invalidate();
        } else if let Some(at) = app.frame_deadlines.earliest() {
            app.window().request_frame_at(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use noriba_terminal::FedChange;

    use super::{AMBIENT_SNAP_SLACK, DeadlineKind, FrameDeadlines};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn arm_keeps_the_earliest_per_kind() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        assert_eq!(
            d.arm(DeadlineKind::PreviewRefresh, t0 + ms(100), t0),
            Some(t0 + ms(100))
        );
        assert_eq!(
            d.arm(DeadlineKind::PreviewRefresh, t0 + ms(150), t0),
            None,
            "a later deadline of the same kind keeps the earlier one"
        );
        assert_eq!(d.earliest(), Some(t0 + ms(100)));
        assert_eq!(
            d.arm(DeadlineKind::EchoFallback, t0 + ms(32), t0),
            Some(t0 + ms(32)),
            "an earlier deadline of another kind moves the earliest"
        );
        assert_eq!(d.arm(DeadlineKind::PreviewRefresh, t0 + ms(80), t0), None);
        assert_eq!(d.earliest(), Some(t0 + ms(32)));
        assert_eq!(
            d.arm(DeadlineKind::EchoFallback, t0 + ms(10), t0),
            Some(t0 + ms(10))
        );
    }

    #[test]
    fn sidebar_motion_is_its_own_slot() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        assert_eq!(
            d.arm(DeadlineKind::SidebarMotion, t0 + ms(100), t0),
            Some(t0 + ms(100))
        );
        assert_eq!(
            d.deadline_of(DeadlineKind::SidebarMotion),
            Some(t0 + ms(100))
        );
        d.rendered(t0 + ms(50));
        assert_eq!(
            d.deadline_of(DeadlineKind::SidebarMotion),
            Some(t0 + ms(100)),
            "not due yet, kept"
        );
        d.rendered(t0 + ms(100));
        assert_eq!(
            d.deadline_of(DeadlineKind::SidebarMotion),
            None,
            "a due deadline is cleared by the frame"
        );
        d.arm(DeadlineKind::SidebarMotion, t0 + ms(300), t0 + ms(100));
        d.disarm(DeadlineKind::SidebarMotion);
        assert_eq!(d.earliest(), None);
    }

    #[test]
    fn spin_is_its_own_slot() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::Bounce, t0 + ms(200), t0);
        assert_eq!(
            d.arm(DeadlineKind::Spin, t0 + ms(80), t0),
            Some(t0 + ms(80))
        );
        assert_eq!(d.deadline_of(DeadlineKind::Spin), Some(t0 + ms(80)));
        assert_eq!(d.deadline_of(DeadlineKind::Bounce), Some(t0 + ms(200)));
        assert_eq!(d.earliest(), Some(t0 + ms(80)));
        d.rendered(t0 + ms(50));
        assert_eq!(d.deadline_of(DeadlineKind::Spin), Some(t0 + ms(80)));
        d.rendered(t0 + ms(80));
        assert_eq!(d.deadline_of(DeadlineKind::Spin), None);
        assert_eq!(d.deadline_of(DeadlineKind::Bounce), Some(t0 + ms(200)));
        d.arm(DeadlineKind::Spin, t0 + ms(160), t0 + ms(80));
        d.disarm(DeadlineKind::Spin);
        assert_eq!(d.deadline_of(DeadlineKind::Spin), None);
        assert_eq!(d.earliest(), Some(t0 + ms(200)));
    }

    #[test]
    fn arm_replaces_a_past_due_slot() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::EchoFallback, t0 + ms(32), t0);
        // No frame could be presented (hidden window, draw error), so the
        // slot is still armed when the next key comes, past its deadline.
        assert_eq!(
            d.arm(DeadlineKind::EchoFallback, t0 + ms(82), t0 + ms(50)),
            Some(t0 + ms(82)),
            "the stale slot is replaced and the window re-armed"
        );
        assert_eq!(d.earliest(), Some(t0 + ms(82)));
        assert!(!d.due(t0 + ms(60)));
    }

    #[test]
    fn rendered_clears_the_echo_fallback() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::EchoFallback, t0 + ms(32), t0);
        // Any presented frame shows whatever arrived, even before the deadline.
        d.rendered(t0 + ms(5));
        assert_eq!(d.earliest(), None);
        assert!(!d.due(t0 + ms(40)));
    }

    #[test]
    fn preview_refresh_survives_an_earlier_render() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::PreviewRefresh, t0 + ms(100), t0);
        d.arm(DeadlineKind::EchoFallback, t0 + ms(32), t0);
        d.rendered(t0 + ms(32));
        assert_eq!(
            d.earliest(),
            Some(t0 + ms(100)),
            "a frame before the refresh deadline leaves it armed"
        );
        d.rendered(t0 + ms(100));
        assert_eq!(d.earliest(), None, "the frame at the deadline clears it");
    }

    #[test]
    fn due_only_after_the_deadline() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        assert!(!d.due(t0));
        d.arm(DeadlineKind::PreviewRefresh, t0 + ms(100), t0);
        assert!(!d.due(t0 + ms(99)));
        assert!(d.due(t0 + ms(100)));
        assert!(d.due(t0 + ms(150)));
    }

    #[test]
    fn only_a_cursor_visibility_chunk_in_the_echo_wait_is_skipped() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        let hide = Some(FedChange::CursorVisibility);
        assert!(!d.may_skip_frame(hide, t0), "no key waits for its echo");
        d.arm(DeadlineKind::PreviewRefresh, t0 + ms(10), t0);
        assert!(
            !d.may_skip_frame(hide, t0),
            "a preview refresh is no echo wait"
        );
        d.arm(DeadlineKind::EchoFallback, t0 + ms(32), t0);
        assert!(d.may_skip_frame(hide, t0));
        assert!(
            d.may_skip_frame(Some(FedChange::Nothing), t0),
            "an SGR-only chunk"
        );
        assert!(!d.may_skip_frame(None, t0), "a frame that took in nothing");
        assert!(!d.may_skip_frame(Some(FedChange::Content), t0));
        assert!(
            !d.may_skip_frame(hide, t0 + ms(10)),
            "a due preview refresh paints"
        );
        d.rendered(t0 + ms(10));
        d.arm(DeadlineKind::EchoFallback, t0 + ms(42), t0 + ms(10));
        assert!(d.may_skip_frame(hide, t0 + ms(41)));
        assert!(
            !d.may_skip_frame(hide, t0 + ms(42)),
            "the due echo fallback paints"
        );
    }

    #[test]
    fn snap_puts_ambient_deadlines_on_one_grid() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        assert_eq!(d.snap_ambient(t0, ms(100)), t0);
        assert_eq!(d.snap_ambient(t0 + ms(30), ms(100)), t0 + ms(100));
        assert_eq!(d.snap_ambient(t0 + ms(100), ms(100)), t0 + ms(100));
        assert_eq!(d.snap_ambient(t0 + ms(115), ms(100)), t0 + ms(100));
        assert_eq!(d.snap_ambient(t0 + ms(125), ms(100)), t0 + ms(200));
        assert_eq!(d.snap_ambient(t0 + ms(170), ms(100)), t0 + ms(200));
    }

    #[test]
    fn snap_never_waits_more_than_one_interval_after_an_interval_change() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.snap_ambient(t0, ms(100));
        for step in 0..=85u64 {
            let t = t0 + ms(1 + step * 7);
            let s = d.snap_ambient(t, ms(250));
            assert!(s + AMBIENT_SNAP_SLACK >= t, "at most the slack early");
            assert!(s < t + ms(250), "less than one interval late");
        }
    }

    #[test]
    fn motion_rearm_after_a_late_frame_stays_one_interval() {
        let g = Instant::now();
        let mut d = FrameDeadlines::default();
        assert_eq!(d.snap_ambient(g, ms(100)), g);
        for k in 1..=5u64 {
            for delta in [1, 5, 19] {
                let now = g + ms(k * 100 + delta);
                assert_eq!(
                    d.snap_ambient(now + ms(100), ms(100)),
                    g + ms((k + 1) * 100)
                );
            }
        }
    }

    #[test]
    fn ambient_output_snaps_strictly_after_now() {
        let g = Instant::now();
        let mut d = FrameDeadlines::default();
        assert_eq!(d.snap_ambient(g, ms(100)), g);
        for delta in [0, 1, 15, 99] {
            assert_eq!(
                d.snap_ambient_after(g + ms(delta), ms(100)),
                g + ms(100),
                "{delta} ms after the grid point"
            );
        }
        assert_eq!(d.snap_ambient_after(g + ms(100), ms(100)), g + ms(200));
    }

    #[test]
    fn ambient_output_before_an_origin_ahead_stays_on_the_grid() {
        let g = Instant::now();
        let mut d = FrameDeadlines::default();
        // A re-arm one interval ahead set the origin in the future.
        assert_eq!(d.snap_ambient(g + ms(100), ms(100)), g + ms(100));
        assert_eq!(d.snap_ambient_after(g + ms(5), ms(100)), g + ms(100));
        assert_eq!(d.snap_ambient_after(g, ms(100)), g + ms(100));
    }

    #[test]
    fn the_first_ambient_output_waits_one_interval() {
        let g = Instant::now();
        let mut d = FrameDeadlines::default();
        assert_eq!(d.snap_ambient_after(g, ms(100)), g + ms(100));
        assert_eq!(d.snap_ambient(g + ms(150), ms(100)), g + ms(200));
    }

    #[test]
    fn snap_keeps_the_origin() {
        let g = Instant::now();
        let mut d = FrameDeadlines::default();
        d.snap_ambient(g, ms(100));
        d.snap_ambient(g + ms(333), ms(100));
        d.snap_ambient(g + ms(1234), ms(100));
        assert_eq!(d.snap_ambient(g + ms(40), ms(100)), g + ms(100));
        assert_eq!(d.snap_ambient(g + ms(990), ms(100)), g + ms(1000));
    }

    #[test]
    fn ambient_output_is_cleared_by_any_presented_frame() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::AmbientOutput, t0 + ms(100), t0);
        d.arm(DeadlineKind::SidebarMotion, t0 + ms(100), t0);
        d.rendered(t0 + ms(10));
        assert_eq!(d.deadline_of(DeadlineKind::AmbientOutput), None);
        assert_eq!(
            d.deadline_of(DeadlineKind::SidebarMotion),
            Some(t0 + ms(100))
        );
    }

    #[test]
    fn is_ambient_covers_exactly_the_ambient_kinds() {
        use DeadlineKind::*;
        // No wildcard: a new kind fails to compile until it is classified.
        fn expected(k: DeadlineKind) -> bool {
            match k {
                AmbientOutput | PreviewRefresh | SidebarMotion | StatusLabel => true,
                EchoFallback | PageRequest | Mirror | SidebarAge | Bounce | Spin
                | StatusItemAge | BrowserNotice | Tooltip | RailAutoScroll | Delivery
                | MessagingNotice | DeviceRecovery | RemoteFit => false,
            }
        }
        for k in [
            EchoFallback,
            PreviewRefresh,
            PageRequest,
            Mirror,
            SidebarAge,
            SidebarMotion,
            Bounce,
            Spin,
            StatusItemAge,
            AmbientOutput,
            StatusLabel,
            BrowserNotice,
            Tooltip,
            RailAutoScroll,
            Delivery,
            MessagingNotice,
            DeviceRecovery,
            RemoteFit,
        ] {
            assert_eq!(k.is_ambient(), expected(k), "{k:?}");
        }
    }

    #[test]
    fn frame_lost_drops_due_slots_and_keeps_future_ones() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::EchoFallback, t0, t0);
        d.arm(DeadlineKind::Tooltip, t0 - ms(5), t0 - ms(10));
        d.arm(DeadlineKind::Spin, t0 + ms(80), t0);
        d.arm(DeadlineKind::DeviceRecovery, t0 - ms(1), t0 - ms(10));
        d.frame_lost(t0);
        assert_eq!(d.deadline_of(DeadlineKind::EchoFallback), None);
        assert_eq!(d.deadline_of(DeadlineKind::Tooltip), None);
        assert_eq!(d.deadline_of(DeadlineKind::Spin), Some(t0 + ms(80)));
        assert_eq!(
            d.deadline_of(DeadlineKind::DeviceRecovery),
            None,
            "the retry that made this frame is dropped"
        );
        assert!(!d.due(t0));
    }

    #[test]
    fn frame_lost_clears_a_not_yet_due_echo_and_ambient_like_rendered() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::EchoFallback, t0 + ms(20), t0);
        d.arm(DeadlineKind::AmbientOutput, t0 + ms(100), t0);
        d.arm(DeadlineKind::DeviceRecovery, t0 + ms(250), t0);
        d.frame_lost(t0);
        assert_eq!(d.deadline_of(DeadlineKind::EchoFallback), None);
        assert_eq!(d.deadline_of(DeadlineKind::AmbientOutput), None);
        assert_eq!(
            d.deadline_of(DeadlineKind::DeviceRecovery),
            Some(t0 + ms(250)),
            "a retry still ahead is kept"
        );
    }

    #[test]
    fn device_recovery_is_not_ambient() {
        assert!(!DeadlineKind::DeviceRecovery.is_ambient());
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::DeviceRecovery, t0 + ms(250), t0);
        assert_eq!(
            d.deadline_of(DeadlineKind::DeviceRecovery),
            Some(t0 + ms(250))
        );
        assert_eq!(d.earliest(), Some(t0 + ms(250)));
        d.disarm(DeadlineKind::DeviceRecovery);
        assert_eq!(d.deadline_of(DeadlineKind::DeviceRecovery), None);
    }

    #[test]
    fn delivery_deadline_is_armed_reported_and_disarmed() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::Delivery, t0 + ms(300), t0);
        assert_eq!(d.deadline_of(DeadlineKind::Delivery), Some(t0 + ms(300)));
        assert_eq!(d.earliest(), Some(t0 + ms(300)));
        d.rendered(t0 + ms(299));
        assert_eq!(d.deadline_of(DeadlineKind::Delivery), Some(t0 + ms(300)));
        d.rendered(t0 + ms(300));
        assert_eq!(d.deadline_of(DeadlineKind::Delivery), None);
        d.arm(DeadlineKind::Delivery, t0 + ms(600), t0);
        d.disarm(DeadlineKind::Delivery);
        assert_eq!(d.deadline_of(DeadlineKind::Delivery), None);
    }

    #[test]
    fn messaging_notice_deadline_is_armed_reported_and_disarmed() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::MessagingNotice, t0 + ms(300), t0);
        assert_eq!(
            d.deadline_of(DeadlineKind::MessagingNotice),
            Some(t0 + ms(300))
        );
        assert_eq!(d.earliest(), Some(t0 + ms(300)));
        d.rendered(t0 + ms(299));
        assert_eq!(
            d.deadline_of(DeadlineKind::MessagingNotice),
            Some(t0 + ms(300))
        );
        d.rendered(t0 + ms(300));
        assert_eq!(d.deadline_of(DeadlineKind::MessagingNotice), None);
        d.arm(DeadlineKind::MessagingNotice, t0 + ms(600), t0);
        d.disarm(DeadlineKind::MessagingNotice);
        assert_eq!(d.deadline_of(DeadlineKind::MessagingNotice), None);
    }

    #[test]
    fn rail_auto_scroll_deadline_is_armed_reported_and_disarmed() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::RailAutoScroll, t0 + ms(16), t0);
        assert_eq!(
            d.deadline_of(DeadlineKind::RailAutoScroll),
            Some(t0 + ms(16))
        );
        assert_eq!(d.earliest(), Some(t0 + ms(16)));
        d.rendered(t0 + ms(16));
        assert_eq!(d.deadline_of(DeadlineKind::RailAutoScroll), None);
        d.arm(DeadlineKind::RailAutoScroll, t0 + ms(32), t0);
        d.disarm(DeadlineKind::RailAutoScroll);
        assert_eq!(d.deadline_of(DeadlineKind::RailAutoScroll), None);
    }

    #[test]
    fn tooltip_is_off_the_ambient_grid() {
        assert!(!DeadlineKind::Tooltip.is_ambient());
    }

    #[test]
    fn tooltip_deadline_is_reported_by_deadline_of() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::Tooltip, t0 + ms(500), t0);
        assert_eq!(d.deadline_of(DeadlineKind::Tooltip), Some(t0 + ms(500)));
        assert_eq!(d.earliest(), Some(t0 + ms(500)));
    }

    #[test]
    fn tooltip_deadline_is_cleared_by_a_frame_at_or_after_it_and_kept_before() {
        let t0 = Instant::now();
        let mut d = FrameDeadlines::default();
        d.arm(DeadlineKind::Tooltip, t0 + ms(500), t0);
        d.rendered(t0 + ms(499));
        assert_eq!(d.deadline_of(DeadlineKind::Tooltip), Some(t0 + ms(500)));
        d.rendered(t0 + ms(500));
        assert_eq!(d.deadline_of(DeadlineKind::Tooltip), None);
    }
}
