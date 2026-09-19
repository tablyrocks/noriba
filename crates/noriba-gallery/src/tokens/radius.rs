//! Corner radius tokens (spec §6.3 — Pill Philosophy).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Radius {
    Xs,
    Sm,
    Default,
    Md,
    Lg,
    Full,
}

impl Radius {
    /// Resolve the radius in device pixels for a container of the given
    /// height. Only `Full` cares about `height`; the fixed variants
    /// return their nominal px value directly.
    pub fn px(&self, height: f32) -> f32 {
        match self {
            Self::Xs => 4.0,
            Self::Sm => 16.0,
            Self::Default => 20.0,
            Self::Md => 24.0,
            Self::Lg => 28.0,
            Self::Full => (height / 2.0).max(0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_variants_ignore_height() {
        assert_eq!(Radius::Xs.px(100.0), 4.0);
        assert_eq!(Radius::Sm.px(100.0), 16.0);
        assert_eq!(Radius::Default.px(1.0), 20.0);
        assert_eq!(Radius::Md.px(50.0), 24.0);
        assert_eq!(Radius::Lg.px(500.0), 28.0);
    }

    #[test]
    fn full_returns_half_height() {
        assert_eq!(Radius::Full.px(32.0), 16.0);
        assert_eq!(Radius::Full.px(48.0), 24.0);
    }

    #[test]
    fn full_clamps_negative_height_to_zero() {
        assert_eq!(Radius::Full.px(-10.0), 0.0);
    }
}
