//! #158: sidebar status motion (the bounce of the appealing dots); every motion is a pure function of a 0..1 phase, drawn through existing `Canvas` methods on both backends.

use std::time::Duration;

/// One full cycle of the appealing-dot bounce: a hop, then rest.
pub const BOUNCE_PERIOD: Duration = Duration::from_millis(2400);
/// The part of each cycle the dot spends hopping.
pub const BOUNCE_HOP: Duration = Duration::from_millis(650);
/// Redraw interval while the dot hops (about 30 fps); the rest of the cycle needs no frames.
pub const BOUNCE_FRAME: Duration = Duration::from_millis(33);

/// One full turn of the working-agent spinner (#272).
pub const SPIN_PERIOD: Duration = Duration::from_millis(900);
/// Redraw interval while a spinner shows (about 15 fps).
pub const SPIN_FRAME: Duration = Duration::from_millis(66);

/// Keyframes of the hop from the approved mockup: `(hop time, dy px, sx, sy)`.
const BOUNCE_KEYS: [(f32, f32, f32, f32); 6] = [
    (0.0, 0.0, 1.0, 1.0),
    (0.17, 0.0, 1.15, 0.85),
    (0.42, -7.0, 0.92, 1.08),
    (0.67, 0.0, 1.15, 0.85),
    (0.83, -2.0, 1.0, 1.0),
    (1.0, 0.0, 1.0, 1.0),
];

/// Vertical offset (px, negative is up) and scale of the bouncing dot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounce {
    pub dy: f32,
    pub sx: f32,
    pub sy: f32,
}

/// Position of `phase` within the hop (`0.0..1.0`), or `None` while the dot rests.
fn hop_time(phase: MotionPhase) -> Option<f32> {
    let t = phase.0 * BOUNCE_PERIOD.as_secs_f32() / BOUNCE_HOP.as_secs_f32();
    (t < 1.0).then_some(t.max(0.0))
}

/// True while the dot is hopping, so the caller only needs frames then.
pub fn in_hop(phase: MotionPhase) -> bool {
    hop_time(phase).is_some()
}

/// The bounce at `phase`: keyframes interpolated per segment with smoothstep, still outside the hop.
pub fn bounce(phase: MotionPhase) -> Bounce {
    let rest = Bounce {
        dy: 0.0,
        sx: 1.0,
        sy: 1.0,
    };
    let Some(t) = hop_time(phase) else {
        return rest;
    };
    for pair in BOUNCE_KEYS.windows(2) {
        let (t0, dy0, sx0, sy0) = pair[0];
        let (t1, dy1, sx1, sy1) = pair[1];
        if t <= t1 {
            let u = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            let e = u * u * (3.0 - 2.0 * u);
            let lerp = |a: f32, b: f32| a + (b - a) * e;
            return Bounce {
                dy: lerp(dy0, dy1),
                sx: lerp(sx0, sx1),
                sy: lerp(sy0, sy1),
            };
        }
    }
    rest
}

/// Animation cursor in `0.0..1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionPhase(pub f32);

impl MotionPhase {
    /// The phase reached `elapsed` into a repeating `period`, wrapped into `0.0..1.0`.
    pub fn from_elapsed(elapsed: Duration, period: Duration) -> MotionPhase {
        let period_ns = period.as_nanos().max(1);
        let rem = elapsed.as_nanos() % period_ns;
        let phase = rem as f64 / period_ns as f64;
        MotionPhase((phase as f32).min(0.999_999))
    }
}

/// The motion of one status dot this frame: a bounce phase (only for dots that bounce)
/// and a spin phase (only for dots that spin); `None` draws the dot still.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DotMotion {
    pub bounce: Option<MotionPhase>,
    pub spin: Option<MotionPhase>,
}

/// Motion state of one terminal row (#158, #272): the bounce phase of its appealing dot and the spin phase of a working agent.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RowMotion {
    pub bounce: Option<MotionPhase>,
    pub spin: Option<MotionPhase>,
}

/// Motion state of one project tile (#158, #272): the bounce phase of its appealing dot and the spin phase of a working agent.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RailMotion {
    pub bounce: Option<MotionPhase>,
    pub spin: Option<MotionPhase>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_wraps_within_the_period() {
        assert_eq!(
            MotionPhase::from_elapsed(Duration::ZERO, BOUNCE_PERIOD).0,
            0.0
        );
        assert!(
            (MotionPhase::from_elapsed(Duration::from_millis(1200), BOUNCE_PERIOD).0 - 0.5).abs()
                < 1e-6
        );
        assert!(
            (MotionPhase::from_elapsed(Duration::from_millis(3000), BOUNCE_PERIOD).0
                - 600.0 / 2400.0)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn the_bounce_cycle_matches_the_spec() {
        assert_eq!(BOUNCE_PERIOD, Duration::from_millis(2400));
        assert_eq!(BOUNCE_HOP, Duration::from_millis(650));
        assert_eq!(BOUNCE_FRAME, Duration::from_millis(33));
    }

    #[test]
    fn the_spin_cycle_matches_the_spec() {
        assert_eq!(SPIN_PERIOD, Duration::from_millis(900));
        assert_eq!(SPIN_FRAME, Duration::from_millis(66));
    }

    #[test]
    fn dot_motion_defaults_to_still() {
        assert_eq!(
            DotMotion::default(),
            DotMotion {
                bounce: None,
                spin: None
            }
        );
    }

    #[test]
    fn bounce_is_still_outside_the_hop() {
        let rest = MotionPhase(0.5);
        assert_eq!(
            bounce(rest),
            Bounce {
                dy: 0.0,
                sx: 1.0,
                sy: 1.0
            }
        );
        assert!(!in_hop(rest));
    }

    #[test]
    fn bounce_peaks_seven_px_up() {
        let hop = BOUNCE_HOP.as_secs_f32() / BOUNCE_PERIOD.as_secs_f32();
        let top = (0..=200)
            .map(|i| bounce(MotionPhase(hop * i as f32 / 200.0)).dy)
            .fold(0.0, f32::min);
        assert!((top + 7.0).abs() < 0.25, "{top}");
        assert!(in_hop(MotionPhase(hop * 0.5)));
    }

    #[test]
    fn bounce_squashes_on_take_off_and_landing() {
        let hop = BOUNCE_HOP.as_secs_f32() / BOUNCE_PERIOD.as_secs_f32();
        for t in [0.17, 0.67] {
            let b = bounce(MotionPhase(hop * t));
            assert!(
                (b.sx - 1.15).abs() < 0.01 && (b.sy - 0.85).abs() < 0.01,
                "{t}: {b:?}"
            );
        }
    }
}
