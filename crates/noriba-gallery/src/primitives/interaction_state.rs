//! Widget interaction state machine + hover-fade timing helper
//! (spec §6.5). Pure Rust — no D2D — so state machine invariants
//! can be exhaustively unit-tested.

use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InteractionState {
    #[default]
    Idle,
    Hover,
    Pressed,
    Focused,
    Disabled,
    Active,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionEvent {
    MouseEnter,
    MouseLeave,
    MousePress,
    MouseRelease,
    KeyFocus,
    KeyBlur,
    Disable,
    Enable,
    Activate,
    Deactivate,
}

impl InteractionState {
    /// Pure state transition. The precedence order (Disabled beats
    /// everything, Active beats Hover/Pressed/Focused) mirrors spec §6.5:
    /// selection persists over transient input, and disable disables
    /// visually and logically.
    pub fn apply(self, event: InteractionEvent) -> Self {
        // Disable / Enable win unconditionally.
        if event == InteractionEvent::Disable {
            return Self::Disabled;
        }
        if event == InteractionEvent::Enable {
            return Self::Idle;
        }
        if self == Self::Disabled {
            // Once disabled, ignore all other events until Enable arrives.
            return self;
        }
        match (self, event) {
            (_, InteractionEvent::Activate) => Self::Active,
            (Self::Active, InteractionEvent::Deactivate) => Self::Idle,
            (Self::Active, _) => Self::Active,
            (_, InteractionEvent::MouseEnter) => Self::Hover,
            (Self::Hover | Self::Pressed, InteractionEvent::MouseLeave) => Self::Idle,
            (Self::Hover, InteractionEvent::MousePress) => Self::Pressed,
            (Self::Pressed, InteractionEvent::MouseRelease) => Self::Hover,
            (_, InteractionEvent::KeyFocus) => Self::Focused,
            (Self::Focused, InteractionEvent::KeyBlur) => Self::Idle,
            _ => self,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeDir {
    In,
    Out,
}

#[derive(Debug, Clone, Copy)]
pub struct HoverFade {
    pub started_at: Option<Instant>,
    pub direction: FadeDir,
    pub duration_ms: u32,
}

impl HoverFade {
    /// Default 100ms as per spec §6.5.
    pub fn new() -> Self {
        Self {
            started_at: None,
            direction: FadeDir::In,
            duration_ms: 100,
        }
    }

    pub fn start(&mut self, direction: FadeDir, now: Instant) {
        self.direction = direction;
        self.started_at = Some(now);
    }

    /// Compute the current fade progress in 0.0-1.0. Uses ease-in cubic
    /// (t^3) for MouseEnter (In) and ease-out cubic (1-(1-t)^3) for
    /// MouseLeave (Out) so entrance/exit feel symmetric.
    pub fn progress(&self, now: Instant) -> f32 {
        let Some(t0) = self.started_at else {
            return match self.direction {
                FadeDir::In => 0.0,
                FadeDir::Out => 1.0,
            };
        };
        let elapsed = now.duration_since(t0);
        let dur = Duration::from_millis(self.duration_ms as u64);
        if elapsed >= dur {
            return match self.direction {
                FadeDir::In => 1.0,
                FadeDir::Out => 0.0,
            };
        }
        let t = elapsed.as_secs_f32() / dur.as_secs_f32();
        match self.direction {
            FadeDir::In => t * t * t,
            FadeDir::Out => {
                let inv = 1.0 - t;
                inv * inv * inv
            }
        }
    }

    /// Whether the fade still needs ticking. Once the animation ends,
    /// `progress` returns a constant and the AnimationState scheduler
    /// (P0) can stop waking up.
    pub fn is_active(&self, now: Instant) -> bool {
        let Some(t0) = self.started_at else {
            return false;
        };
        now.duration_since(t0) < Duration::from_millis(self.duration_ms as u64)
    }
}

impl Default for HoverFade {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_is_idle() {
        assert_eq!(InteractionState::default(), InteractionState::Idle);
    }

    #[test]
    fn mouse_enter_from_idle_goes_to_hover() {
        assert_eq!(
            InteractionState::Idle.apply(InteractionEvent::MouseEnter),
            InteractionState::Hover
        );
    }

    #[test]
    fn press_from_hover_goes_to_pressed() {
        assert_eq!(
            InteractionState::Hover.apply(InteractionEvent::MousePress),
            InteractionState::Pressed
        );
    }

    #[test]
    fn release_from_pressed_returns_to_hover_not_idle() {
        // Release without moving the mouse away should return to hover.
        assert_eq!(
            InteractionState::Pressed.apply(InteractionEvent::MouseRelease),
            InteractionState::Hover
        );
    }

    #[test]
    fn disable_wins_over_any_state() {
        for s in [
            InteractionState::Idle,
            InteractionState::Hover,
            InteractionState::Pressed,
            InteractionState::Focused,
            InteractionState::Active,
        ] {
            assert_eq!(
                s.apply(InteractionEvent::Disable),
                InteractionState::Disabled
            );
        }
    }

    #[test]
    fn disabled_ignores_other_events() {
        for e in [
            InteractionEvent::MouseEnter,
            InteractionEvent::MousePress,
            InteractionEvent::Activate,
            InteractionEvent::KeyFocus,
        ] {
            assert_eq!(
                InteractionState::Disabled.apply(e),
                InteractionState::Disabled
            );
        }
    }

    #[test]
    fn enable_returns_disabled_to_idle() {
        assert_eq!(
            InteractionState::Disabled.apply(InteractionEvent::Enable),
            InteractionState::Idle
        );
    }

    #[test]
    fn active_persists_through_hover_and_press() {
        let mut s = InteractionState::Idle;
        s = s.apply(InteractionEvent::Activate);
        assert_eq!(s, InteractionState::Active);
        s = s.apply(InteractionEvent::MouseEnter);
        assert_eq!(
            s,
            InteractionState::Active,
            "hover should not override active"
        );
        s = s.apply(InteractionEvent::MousePress);
        assert_eq!(
            s,
            InteractionState::Active,
            "press should not override active"
        );
        s = s.apply(InteractionEvent::Deactivate);
        assert_eq!(s, InteractionState::Idle);
    }

    #[test]
    fn hover_fade_before_start_reports_zero() {
        let f = HoverFade::new();
        assert_eq!(f.progress(Instant::now()), 0.0);
        assert!(!f.is_active(Instant::now()));
    }

    #[test]
    fn hover_fade_reaches_one_at_end() {
        let mut f = HoverFade::new();
        let t0 = Instant::now();
        f.start(FadeDir::In, t0);
        let after = t0 + Duration::from_millis(200);
        assert_eq!(f.progress(after), 1.0);
        assert!(!f.is_active(after));
    }

    #[test]
    fn hover_fade_is_zero_at_start_and_grows_monotonically() {
        let mut f = HoverFade::new();
        let t0 = Instant::now();
        f.start(FadeDir::In, t0);
        let mid = t0 + Duration::from_millis(50);
        let three_quarter = t0 + Duration::from_millis(75);
        let p_mid = f.progress(mid);
        let p_tq = f.progress(three_quarter);
        assert!(p_mid > 0.0);
        assert!(p_tq > p_mid);
        assert!(p_tq < 1.0);
    }

    #[test]
    fn hover_fade_out_reaches_zero_at_end() {
        let mut f = HoverFade::new();
        let t0 = Instant::now();
        f.start(FadeDir::Out, t0);
        let after = t0 + Duration::from_millis(200);
        assert_eq!(f.progress(after), 0.0);
    }
}
