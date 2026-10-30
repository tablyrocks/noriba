//! Animation state machine for widget-level continuous updates
//! (hover fade, gradient bar fade-in, splitter drag) driven by a
//! dedicated tick thread that posts WM_NORIBA_ANIM_TICK.
//!
//! `splitter_drag` is the first populated field (P3 Task 11). It needs
//! no periodic tick — mouse events drive it directly — so `is_active`
//! reporting it `true` only matters if a future caller decides to key
//! off it; the tick thread itself stays idle for this animation kind.
//!
//! `hovers` and `gradient_bars` (P3 Task 13) reuse
//! `noriba_gallery::primitives::HoverFade` rather than defining a
//! parallel type — its `{started_at, direction, duration_ms}` shape and
//! `progress`/`is_active` already cover both a widget's hover wash and
//! a `PreviewCard`'s active-accent-bar transition; only the duration
//! differs (100ms hover per spec §6.5, 200ms gradient bar).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use noriba_gallery::primitives::{FadeDir, HoverFade};
use noriba_gallery::widgets::status_motion::MotionPhase;

use crate::state::ids::TerminalId;
use crate::widget_id::WidgetId;

/// Gradient bar fade duration (spec §3.2 #10) — slower than the 100ms
/// hover wash since it is transferring "which card is active" rather
/// than a transient pointer-over cue.
const GRADIENT_BAR_DURATION_MS: u32 = 200;

/// Snapshot taken when a splitter drag begins: the pointer's starting
/// x (client-area DIPs) and the sidebar width at that moment. Every
/// subsequent `App::drag_splitter_to` computes the new width as
/// `drag_start_width + (x - drag_start_x)`, clamped to
/// `AppState::SIDEBAR_MIN_PX..=AppState::SIDEBAR_MAX_PX`.
#[derive(Debug, Clone, Copy)]
pub struct SplitterDrag {
    pub drag_start_x: f32,
    pub drag_start_width: f32,
}

/// Snapshot taken when a viewer splitter drag begins: the span of terminal +
/// splitter + viewer, which the ratio is computed against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewerSplitterDrag {
    pub area: noriba_gallery::primitives::Rect,
}

#[derive(Debug)]
pub struct AnimationState {
    /// `Some` while the user is dragging the terminal/viewer splitter.
    pub viewer_splitter_drag: Option<ViewerSplitterDrag>,
    /// `Some` while the user is dragging the Sidebar/RightSide splitter.
    pub splitter_drag: Option<SplitterDrag>,
    /// Per-widget hover wash fade, keyed by the widget currently (or
    /// most recently) hovered. An `Out` entry lingers here until it
    /// finishes fading (`tick` prunes it); an `In` entry is left in
    /// place forever at its terminal value 1.0 until superseded by a
    /// fresh `Out`.
    pub hovers: HashMap<WidgetId, HoverFade>,
    /// Per-terminal `PreviewCard` accent-bar fade, keyed by
    /// `TerminalId`. `App::on_hover_change`'s sibling —
    /// `App`'s active-terminal transitions — starts an `Out` on the
    /// previous active terminal and an `In` on the new one so the bar
    /// visibly hands off rather than jump-cutting.
    pub gradient_bars: HashMap<TerminalId, HoverFade>,
    /// #140: the instant the sidebar's bounce clock
    /// started; every motion phase is the time elapsed since it.
    pub motion_origin: Instant,
    /// #140: `[sidebar] motion` — whether the sidebar's status indicators
    /// move at all (copied from the settings once at boot, so a restart
    /// applies a change).
    pub sidebar_motion: bool,
}

impl Default for AnimationState {
    fn default() -> Self {
        Self {
            viewer_splitter_drag: None,
            splitter_drag: None,
            hovers: HashMap::new(),
            gradient_bars: HashMap::new(),
            motion_origin: Instant::now(),
            sidebar_motion: true,
        }
    }
}

impl AnimationState {
    pub fn new() -> Self {
        Self::default()
    }

    /// #140: the phase of a motion of length `period` at `now`, counted
    /// from `motion_origin` (a `now` before the origin reads as phase 0).
    pub fn motion_phase(&self, now: Instant, period: Duration) -> MotionPhase {
        MotionPhase::from_elapsed(now.saturating_duration_since(self.motion_origin), period)
    }

    /// True while any animation needs periodic ticks. The tick thread
    /// sleeps on a condvar when this returns false to save battery.
    pub fn is_active(&self) -> bool {
        self.is_active_at(Instant::now())
    }

    /// `is_active`, but against an explicit instant rather than
    /// `Instant::now()` — lets tests check "still active" / "done"
    /// without sleeping.
    pub(crate) fn is_active_at(&self, now: Instant) -> bool {
        self.splitter_drag.is_some()
            || self.viewer_splitter_drag.is_some()
            || self.hovers.values().any(|h| h.is_active(now))
            || self.gradient_bars.values().any(|h| h.is_active(now))
    }

    /// Advance all active animations by dropping ones that no longer
    /// need to be drawn: a fade that finished going `Out` has reached
    /// alpha 0 and can be forgotten; a finished `In` stays (it reads as
    /// a constant 1.0 via `HoverFade::progress` and is cheap to keep in
    /// case the same widget/terminal fades out later). Splitter drag
    /// needs no tick — mouse events drive it directly.
    pub fn tick(&mut self, now: Instant) {
        self.hovers
            .retain(|_, h| h.direction != FadeDir::Out || h.is_active(now));
        self.gradient_bars
            .retain(|_, h| h.direction != FadeDir::Out || h.is_active(now));
    }

    /// Start (or restart) `wid`'s hover wash fading in.
    pub fn start_hover_in(&mut self, wid: WidgetId, now: Instant) {
        self.hovers.entry(wid).or_default().start(FadeDir::In, now);
    }

    /// Start (or restart) `wid`'s hover wash fading out.
    pub fn start_hover_out(&mut self, wid: WidgetId, now: Instant) {
        self.hovers.entry(wid).or_default().start(FadeDir::Out, now);
    }

    /// Current hover wash intensity for `wid`, 0.0 (not hovered / fully
    /// faded out) .. 1.0 (fully hovered). 0.0 when `wid` has never been
    /// hovered.
    pub fn hover_value(&self, wid: WidgetId, now: Instant) -> f32 {
        self.hovers
            .get(&wid)
            .map(|h| h.progress(now))
            .unwrap_or(0.0)
    }

    /// Start (or restart) `tid`'s `PreviewCard` accent bar fading in —
    /// called when `tid` becomes the active terminal.
    pub fn start_gradient_in(&mut self, tid: TerminalId, now: Instant) {
        self.gradient_bar_entry(tid).start(FadeDir::In, now);
    }

    /// Start (or restart) `tid`'s `PreviewCard` accent bar fading out —
    /// called when `tid` stops being the active terminal.
    pub fn start_gradient_out(&mut self, tid: TerminalId, now: Instant) {
        self.gradient_bar_entry(tid).start(FadeDir::Out, now);
    }

    /// Current accent-bar alpha for `tid`'s `PreviewCard`, 0.0 (no bar)
    /// .. 1.0 (fully shown). 0.0 when `tid` has never been active.
    pub fn gradient_value(&self, tid: TerminalId, now: Instant) -> f32 {
        self.gradient_bars
            .get(&tid)
            .map(|h| h.progress(now))
            .unwrap_or(0.0)
    }

    fn gradient_bar_entry(&mut self, tid: TerminalId) -> &mut HoverFade {
        self.gradient_bars.entry(tid).or_insert_with(|| {
            let mut f = HoverFade::new();
            f.duration_ms = GRADIENT_BAR_DURATION_MS;
            f
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_gallery::widgets::status_motion::BOUNCE_PERIOD;

    #[test]
    fn motion_phase_runs_from_the_origin() {
        let mut s = AnimationState::new();
        let t0 = Instant::now();
        s.motion_origin = t0;
        assert_eq!(s.motion_phase(t0, BOUNCE_PERIOD).0, 0.0);
        assert!(
            (s.motion_phase(t0 + Duration::from_millis(600), BOUNCE_PERIOD)
                .0
                - 0.25)
                .abs()
                < 1e-6
        );
        assert_eq!(
            s.motion_phase(t0 - Duration::from_millis(5), BOUNCE_PERIOD)
                .0,
            0.0,
            "before the origin reads as zero"
        );
    }

    #[test]
    fn new_animation_state_is_inactive() {
        let s = AnimationState::new();
        assert!(!s.is_active());
    }

    #[test]
    fn tick_on_inactive_state_is_noop() {
        let mut s = AnimationState::new();
        s.tick(Instant::now());
        assert!(!s.is_active());
    }

    #[test]
    fn splitter_drag_makes_state_active() {
        let mut s = AnimationState::new();
        s.splitter_drag = Some(SplitterDrag {
            drag_start_x: 100.0,
            drag_start_width: 288.0,
        });
        assert!(s.is_active());
    }

    #[test]
    fn hover_in_starts_at_0_and_increases() {
        let mut s = AnimationState::new();
        let t0 = Instant::now();
        s.start_hover_in(WidgetId::NewProjectButton, t0);
        assert_eq!(s.hover_value(WidgetId::NewProjectButton, t0), 0.0);
        let mid = t0 + Duration::from_millis(50);
        let v = s.hover_value(WidgetId::NewProjectButton, mid);
        assert!(v > 0.0 && v < 1.0);
        let done = t0 + Duration::from_millis(200);
        assert_eq!(s.hover_value(WidgetId::NewProjectButton, done), 1.0);
    }

    #[test]
    fn hover_out_starts_at_current_and_decreases() {
        let mut s = AnimationState::new();
        let t0 = Instant::now();
        s.start_hover_in(WidgetId::NewProjectButton, t0);
        let faded_in = t0 + Duration::from_millis(200);
        assert_eq!(s.hover_value(WidgetId::NewProjectButton, faded_in), 1.0);

        s.start_hover_out(WidgetId::NewProjectButton, faded_in);
        let mid = faded_in + Duration::from_millis(50);
        let v = s.hover_value(WidgetId::NewProjectButton, mid);
        assert!(v > 0.0 && v < 1.0);
        let done = faded_in + Duration::from_millis(200);
        assert_eq!(s.hover_value(WidgetId::NewProjectButton, done), 0.0);
    }

    #[test]
    fn gradient_in_starts_and_completes() {
        let mut s = AnimationState::new();
        let tid = TerminalId::new();
        let t0 = Instant::now();
        s.start_gradient_in(tid, t0);
        assert_eq!(s.gradient_value(tid, t0), 0.0);
        let done = t0 + Duration::from_millis(200);
        assert_eq!(s.gradient_value(tid, done), 1.0);
        assert_eq!(s.gradient_value(TerminalId::new(), done), 0.0);
    }

    #[test]
    fn tick_drops_completed_out_animations() {
        let mut s = AnimationState::new();
        let wid = WidgetId::NewProjectButton;
        let tid = TerminalId::new();
        let t0 = Instant::now();
        s.start_hover_in(wid.clone(), t0);
        s.start_gradient_in(tid, t0);
        let faded_in = t0 + Duration::from_millis(200);
        s.start_hover_out(wid.clone(), faded_in);
        s.start_gradient_out(tid, faded_in);
        let done = faded_in + Duration::from_millis(200);

        s.tick(done);
        assert!(!s.hovers.contains_key(&wid));
        assert!(!s.gradient_bars.contains_key(&tid));
    }

    #[test]
    fn tick_keeps_completed_in_animations() {
        let mut s = AnimationState::new();
        let wid = WidgetId::NewProjectButton;
        let t0 = Instant::now();
        s.start_hover_in(wid.clone(), t0);
        let done = t0 + Duration::from_millis(200);

        s.tick(done);
        assert!(s.hovers.contains_key(&wid));
        assert_eq!(s.hover_value(wid.clone(), done), 1.0);
    }

    #[test]
    fn is_active_true_while_any_hover_incomplete() {
        let mut s = AnimationState::new();
        let t0 = Instant::now();
        s.start_hover_in(WidgetId::NewProjectButton, t0);
        assert!(s.is_active_at(t0));
        let mid = t0 + Duration::from_millis(50);
        assert!(s.is_active_at(mid));
        let done = t0 + Duration::from_millis(200);
        assert!(!s.is_active_at(done));
    }
}
