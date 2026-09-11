//! Rounded-rectangle hit testing. Pure computation — used by
//! IconButton / TerminalListItem / ProjectNode in P2 to route mouse
//! clicks to the right widget.

use crate::primitives::{Rect, RoundedRect};

pub trait HitTest {
    /// True if the point (in the same coordinate space as the widget's
    /// rect) is inside the widget's visible fill area.
    fn hit_test(&self, point: (f32, f32)) -> bool;
}

/// True if `point` is inside the rounded-rectangle described by `rect`
/// and `corner_radius`. Algorithm:
/// 1. Point must be inside the outer bounding rect.
/// 2. If the point is inside the inner "cross" (rect minus corner
///    squares), it's a hit unconditionally.
/// 3. Otherwise it must be inside the nearest corner's circle.
///
/// Undefined for `corner_radius > min(width, height) / 2`; callers
/// should have clamped already via `Radius::px(height)`.
pub fn hit_test_rounded_rect(rect: &Rect, corner_radius: f32, point: (f32, f32)) -> bool {
    let (px, py) = point;
    if px < rect.x || px > rect.right() || py < rect.y || py > rect.bottom() {
        return false;
    }
    // Inside the inner cross (no corner concern).
    let r = corner_radius.max(0.0);
    let inside_horizontal_band = py >= rect.y + r && py <= rect.bottom() - r;
    let inside_vertical_band = px >= rect.x + r && px <= rect.right() - r;
    if inside_horizontal_band || inside_vertical_band {
        return true;
    }
    // Otherwise we're in one of four corner squares — check distance to
    // the nearest corner's arc center.
    let cx = if px < rect.x + r {
        rect.x + r
    } else {
        rect.right() - r
    };
    let cy = if py < rect.y + r {
        rect.y + r
    } else {
        rect.bottom() - r
    };
    let dx = px - cx;
    let dy = py - cy;
    (dx * dx + dy * dy) <= r * r
}

impl HitTest for RoundedRect {
    fn hit_test(&self, point: (f32, f32)) -> bool {
        hit_test_rounded_rect(&self.rect, self.effective_radius(), point)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::Radius;

    fn rect() -> Rect {
        Rect::new(10.0, 20.0, 100.0, 40.0)
    }

    #[test]
    fn point_outside_bounding_rect_is_miss() {
        assert!(!hit_test_rounded_rect(&rect(), 10.0, (9.9, 30.0)));
        assert!(!hit_test_rounded_rect(&rect(), 10.0, (110.1, 30.0)));
        assert!(!hit_test_rounded_rect(&rect(), 10.0, (50.0, 19.9)));
        assert!(!hit_test_rounded_rect(&rect(), 10.0, (50.0, 60.1)));
    }

    #[test]
    fn point_inside_center_is_hit() {
        assert!(hit_test_rounded_rect(&rect(), 10.0, (60.0, 40.0)));
    }

    #[test]
    fn point_at_corner_square_outside_arc_is_miss() {
        // Top-left corner square: arc center at (20, 30), radius 10.
        // Point (11, 21) is inside the square but distance to (20,30)
        // is sqrt(9^2 + 9^2) ≈ 12.7 > 10, so it misses.
        assert!(!hit_test_rounded_rect(&rect(), 10.0, (11.0, 21.0)));
    }

    #[test]
    fn point_at_corner_square_inside_arc_is_hit() {
        // Point (18, 28): distance to (20,30) = sqrt(4+4) ≈ 2.83 < 10.
        assert!(hit_test_rounded_rect(&rect(), 10.0, (18.0, 28.0)));
    }

    #[test]
    fn zero_radius_is_plain_rect() {
        assert!(hit_test_rounded_rect(&rect(), 0.0, (10.0, 20.0)));
        assert!(hit_test_rounded_rect(&rect(), 0.0, (110.0, 60.0)));
    }

    #[test]
    fn rounded_rect_impl_uses_effective_radius() {
        let rr = RoundedRect {
            rect: Rect::new(0.0, 0.0, 200.0, 40.0),
            radius: Radius::Full, // -> 20 px
            fill: None,
            stroke: None,
        };
        // Middle: hit.
        assert!(rr.hit_test((100.0, 20.0)));
        // Outside bounding rect: miss.
        assert!(!rr.hit_test((-1.0, 20.0)));
        // Corner arc: sample a point that's inside the top-left corner
        // square (0..20, 0..20) but outside the arc centered at (20,20).
        // (1,1) → distance to (20,20) = sqrt(361+361) ≈ 26.9 > 20 -> miss.
        assert!(!rr.hit_test((1.0, 1.0)));
    }
}
