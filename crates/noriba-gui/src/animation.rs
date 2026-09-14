//! Animation state machine for widget-level continuous updates
//! (hover fade, gradient bar fade-in, splitter drag) driven by a
//! dedicated tick thread that posts WM_NORIBA_ANIM_TICK.
//!
//! `splitter_drag` is the first populated field (P3 Task 11). It needs
//! no periodic tick — mouse events drive it directly — so `is_active`
//! reporting it `true` only matters if a future caller decides to key
//! off it; the tick thread itself stays idle for this animation kind.

use std::time::Instant;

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

#[derive(Debug, Default)]
pub struct AnimationState {
    /// `Some` while the user is dragging the Sidebar/RightSide splitter.
    pub splitter_drag: Option<SplitterDrag>,
    // Placeholder: Phase 2+ will add e.g.:
    //   hovers: HashMap<WidgetId, HoverAnim>,
    //   gradient_bars: HashMap<TerminalId, GradientBarAnim>,
}

impl AnimationState {
    pub fn new() -> Self {
        Self::default()
    }

    /// True while any animation needs periodic ticks. The tick thread
    /// sleeps on a condvar when this returns false to save battery.
    /// Unused in the Phase 0 scaffold (nothing calls `set_anim_tick_awake`
    /// yet); P2+ will wire this into the tick thread's wake decision.
    #[allow(dead_code)]
    pub fn is_active(&self) -> bool {
        self.splitter_drag.is_some()
    }

    /// Advance all active animations by the elapsed time since last tick.
    /// Splitter drag needs no tick — mouse events drive it directly.
    pub fn tick(&mut self, _now: Instant) {}
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
