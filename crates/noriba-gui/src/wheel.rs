//! Precision-Touchpad-friendly wheel accumulator.
//!
//! WM_MOUSEWHEEL delivers a signed 16-bit delta in the high word of
//! wParam. Traditional mice send `WHEEL_DELTA` (120) per detent, but
//! Precision Touchpads emit smaller values (typically 15-60) at higher
//! frequency; the naive `delta / WHEEL_DELTA` truncation drops them.
//! `accumulate_wheel` sums the deltas and returns the number of whole
//! notches to fire, leaving the remainder in the caller-owned
//! accumulator for the next call. When the caller reverses direction
//! (sign of `delta` differs from sign of `*acc`) the accumulator
//! resets to just the new `delta` — this matches Windows Terminal and
//! avoids the "stuck until the built-up opposite direction is
//! cancelled out" surprise on Precision Touchpad reverse gestures.

const WHEEL_DELTA: i32 = 120;

#[allow(dead_code)] // Wired up in Task 3 (Feature 2 plan).
pub(crate) fn accumulate_wheel(acc: &mut i32, delta: i32) -> i32 {
    if (*acc > 0 && delta < 0) || (*acc < 0 && delta > 0) {
        *acc = delta;
    } else {
        *acc = acc.saturating_add(delta);
    }
    let notches = *acc / WHEEL_DELTA;
    *acc -= notches * WHEEL_DELTA;
    notches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_notch_delta_returns_one_and_clears_acc() {
        let mut acc = 0;
        assert_eq!(accumulate_wheel(&mut acc, 120), 1);
        assert_eq!(acc, 0);
    }

    #[test]
    fn negative_full_notch_returns_minus_one() {
        let mut acc = 0;
        assert_eq!(accumulate_wheel(&mut acc, -120), -1);
        assert_eq!(acc, 0);
    }

    #[test]
    fn small_deltas_accumulate_then_fire_once() {
        let mut acc = 0;
        let a = accumulate_wheel(&mut acc, 30);
        let b = accumulate_wheel(&mut acc, 30);
        let c = accumulate_wheel(&mut acc, 30);
        let d = accumulate_wheel(&mut acc, 30);
        assert_eq!((a, b, c, d), (0, 0, 0, 1));
        assert_eq!(acc, 0);
    }

    #[test]
    fn overflow_keeps_remainder_in_acc() {
        let mut acc = 0;
        assert_eq!(accumulate_wheel(&mut acc, 200), 1);
        assert_eq!(acc, 80);
    }

    #[test]
    fn direction_reversal_resets_acc() {
        let mut acc = 80;
        assert_eq!(accumulate_wheel(&mut acc, -30), 0);
        assert_eq!(acc, -30);
    }
}
