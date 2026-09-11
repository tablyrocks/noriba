//! Animation state machine for widget-level continuous updates
//! (hover fade, gradient bar fade-in, splitter drag) driven by a
//! dedicated tick thread that posts WM_NORIBA_ANIM_TICK.
//!
//! Phase 0 scaffold — no animations exist yet, so `is_active` always
//! returns false and `tick` is a no-op. Later Phases will populate
//! `hovers`, `gradient_bars`, etc.

use std::time::Instant;

#[derive(Debug, Default)]
pub struct AnimationState {
    // Placeholder: Phase 2+ will add e.g.:
    //   hovers: HashMap<WidgetId, HoverAnim>,
    //   gradient_bars: HashMap<TerminalId, GradientBarAnim>,
    // For P0 the struct is intentionally empty — the API surface
    // exists so the tick thread + wnd_proc + Runner path is fully
    // wired end-to-end.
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
        false
    }

    /// Advance all active animations by the elapsed time since last tick.
    /// No-op for Phase 0.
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
}
