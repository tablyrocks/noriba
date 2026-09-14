//! Display zoom factor.
//!
//! Zoom lives here rather than in `noriba-render` because it describes
//! how the app chooses to present the grid, not anything the renderer
//! needs to know. `GridPainter` works in DIPs and the caller applies
//! zoom with `Frame::set_scale`.

/// Minimum and maximum zoom accepted from CLI / config. Kept generous
/// enough for presentation use but bounded to avoid ridiculous window
/// sizes or vanishingly small text.
pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 3.0;

/// Clamp a zoom factor into the accepted range, replacing NaN with 1.0.
/// Kept separate from `App` so pure-logic unit tests can exercise it
/// without a Direct2D context.
pub fn clamp_zoom(factor: f32) -> f32 {
    if factor.is_nan() {
        1.0
    } else {
        factor.clamp(MIN_ZOOM, MAX_ZOOM)
    }
}

#[cfg(test)]
mod tests {
    use super::clamp_zoom;

    #[test]
    fn clamp_zoom_leaves_reasonable_values_alone() {
        assert_eq!(clamp_zoom(1.0), 1.0);
        assert_eq!(clamp_zoom(1.5), 1.5);
        assert_eq!(clamp_zoom(2.0), 2.0);
    }

    #[test]
    fn clamp_zoom_clamps_below_min_and_above_max() {
        assert_eq!(clamp_zoom(0.1), 0.5);
        assert_eq!(clamp_zoom(5.0), 3.0);
        assert!(!clamp_zoom(f32::NAN).is_nan());
    }
}
