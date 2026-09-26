//! Pure geometry helpers for the grid painter: glyph-origin pixel
//! snapping and the unfocused hollow-cursor inset.

use crate::Bounds;

/// Snap a floating-point coordinate to the nearest device pixel by
/// flooring. DirectWrite uses subpixel positioning by default which,
/// when combined with our cell metrics coming out of `GetMetrics`
/// (usually not integer-valued), lets consecutive glyphs land on
/// fractional-pixel origins. That is exactly the "shimmery text"
/// symptom we want to remove — snapping origins keeps stroke
/// placement consistent from cell to cell.
///
/// `v` is a DIP coordinate. Before P2.5 the D2D context was pinned to
/// 96 DPI, so DIPs and physical pixels were the same thing and a bare
/// `floor()` snapped to the device grid. With DPI in the context a DIP
/// boundary at 150% sits 1.5 physical pixels apart, so flooring in DIP
/// space leaves glyph origins on half-pixels and the text blurs. Snap
/// in physical space and convert back.
pub(crate) fn snap_to_pixel(v: f32, dpi_scale: f32) -> f32 {
    let dpi = dpi_scale.max(0.1);
    (v * dpi).floor() / dpi
}

/// v0.4.7: geometry helper for the non-focused hollow cursor rectangle.
/// Returns the inner rect whose stroke of `stroke_width_px` centred on it
/// paints a border that fully lies inside `outer`. Clamped so an
/// exaggerated stroke width on a tiny cell never produces an inverted
/// (right < left) rect — the stroke visually collapses to the cell
/// centre-line but the rect stays coherent.
pub fn hollow_cursor_inset_rect(outer: Bounds, stroke_width_px: f32) -> Bounds {
    let half = stroke_width_px * 0.5;
    let mid_x = (outer.left + outer.right) * 0.5;
    let mid_y = (outer.top + outer.bottom) * 0.5;
    Bounds {
        left: (outer.left + half).min(mid_x),
        top: (outer.top + half).min(mid_y),
        right: (outer.right - half).max(mid_x),
        bottom: (outer.bottom - half).max(mid_y),
    }
}

#[cfg(test)]
mod v0_4_7_hollow_tests {
    use super::*;

    #[test]
    fn hollow_stroke_inset_at_100_dpi() {
        // 1-DIP stroke width means the inset rect is offset by 0.5 DIP.
        let outer = Bounds {
            left: 10.0,
            top: 20.0,
            right: 30.0,
            bottom: 40.0,
        };
        let inset = hollow_cursor_inset_rect(outer, 1.0);
        assert!((inset.left - 10.5).abs() < 1e-4);
        assert!((inset.top - 20.5).abs() < 1e-4);
        assert!((inset.right - 29.5).abs() < 1e-4);
        assert!((inset.bottom - 39.5).abs() < 1e-4);
    }

    #[test]
    fn hollow_stroke_inset_at_150_dpi() {
        // 1.5-px physical stroke → 0.75 DIP inset each side.
        let outer = Bounds {
            left: 0.0,
            top: 0.0,
            right: 20.0,
            bottom: 20.0,
        };
        let inset = hollow_cursor_inset_rect(outer, 1.5);
        assert!((inset.left - 0.75).abs() < 1e-4);
        assert!((inset.right - 19.25).abs() < 1e-4);
    }

    #[test]
    fn hollow_stroke_inset_never_produces_inverted_rect() {
        // A 2×2 cell at 200% DPI with 1-DIP stroke would need inset > half-side.
        // Guard against negative-extent output.
        let outer = Bounds {
            left: 0.0,
            top: 0.0,
            right: 2.0,
            bottom: 2.0,
        };
        let inset = hollow_cursor_inset_rect(outer, 4.0);
        assert!(inset.right >= inset.left);
        assert!(inset.bottom >= inset.top);
    }
}

#[cfg(test)]
mod snap_tests {
    use super::snap_to_pixel;

    #[test]
    fn snap_leaves_whole_numbers_alone() {
        assert_eq!(snap_to_pixel(0.0, 1.0), 0.0);
        assert_eq!(snap_to_pixel(12.0, 1.0), 12.0);
    }

    #[test]
    fn snap_floors_fractional_values() {
        assert_eq!(snap_to_pixel(8.6, 1.0), 8.0);
        assert_eq!(snap_to_pixel(17.999, 1.0), 17.0);
    }

    #[test]
    fn snap_handles_negative_values_by_flooring() {
        // Flooring pushes negatives further from zero, but the renderer
        // never asks about negative pixel origins in practice — this test
        // just pins the behaviour so it can't drift silently.
        assert_eq!(snap_to_pixel(-0.5, 1.0), -1.0);
    }

    #[test]
    fn snap_at_dpi_one_matches_a_plain_floor() {
        assert_eq!(snap_to_pixel(10.0, 1.0), 10.0);
        assert_eq!(snap_to_pixel(10.7, 1.0), 10.0);
        assert_eq!(snap_to_pixel(-0.3, 1.0), -1.0);
    }

    #[test]
    fn snap_at_dpi_one_point_five_lands_on_physical_pixels() {
        // A DIP boundary at 150% is 1.5 physical pixels, so snapping to
        // DIPs would leave glyph origins on half-pixels. Snapping in
        // physical space and converting back gives 1/1.5 DIP steps.
        //
        // 11.7 is chosen so a plain `floor()` cannot pass: it gives 11.0,
        // which sits at 16.5 physical pixels — half a pixel off. (10.7
        // would floor to 10.0 = 15.0 physical, a whole pixel by accident,
        // and pin nothing.)
        let snapped = snap_to_pixel(11.7, 1.5);
        let physical = snapped * 1.5;
        assert!(
            (physical - physical.round()).abs() < 1e-4,
            "snapped {snapped} DIPs is {physical} physical pixels, not a whole pixel"
        );
        assert!(snapped <= 11.7);
    }

    #[test]
    fn snap_never_rounds_up() {
        for dpi in [1.0_f32, 1.25, 1.5, 2.0] {
            for v in [0.0_f32, 0.4, 7.9, 100.1] {
                assert!(snap_to_pixel(v, dpi) <= v + 1e-4, "v={v} dpi={dpi}");
            }
        }
    }
}
