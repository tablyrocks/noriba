//! Dirty-rect math for `MetalBackend::begin_partial_frame`
//! (v0.5.0-mac.5b spec §1-2). Pure; unit-tested without a device.

use objc2_metal::MTLScissorRect;

use crate::Rect;

/// `dirty` (DIP) as a physical-pixel scissor on a `drawable` of
/// `(width, height)` px: edges rounded outward so a fractional scale
/// never leaves a half-covered pixel behind, then clamped to the
/// drawable. `None` when nothing is left.
pub fn dirty_to_px(dirty: Rect, scale: f32, drawable: (u32, u32)) -> Option<MTLScissorRect> {
    let (w, h) = (drawable.0 as f32, drawable.1 as f32);
    let left = (dirty.x * scale).floor().clamp(0.0, w);
    let top = (dirty.y * scale).floor().clamp(0.0, h);
    let right = (dirty.right() * scale).ceil().clamp(0.0, w);
    let bottom = (dirty.bottom() * scale).ceil().clamp(0.0, h);
    if !(right > left && bottom > top) {
        return None;
    }
    Some(MTLScissorRect {
        x: left as usize,
        y: top as usize,
        width: (right - left) as usize,
        height: (bottom - top) as usize,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tuple(r: MTLScissorRect) -> (usize, usize, usize, usize) {
        (r.x, r.y, r.width, r.height)
    }

    #[test]
    fn integer_scale_maps_exactly() {
        let r = dirty_to_px(Rect::new(10.0, 20.0, 8.0, 16.0), 2.0, (800, 600)).unwrap();
        assert_eq!(tuple(r), (20, 40, 16, 32));
    }

    #[test]
    fn dirty_px_rounds_outward_at_fractional_scale() {
        // 10.3 * 1.5 = 15.45 -> 15; (10.3 + 8.2) * 1.5 = 27.75 -> 28.
        let r = dirty_to_px(Rect::new(10.3, 10.3, 8.2, 8.2), 1.5, (800, 600)).unwrap();
        assert_eq!(tuple(r), (15, 15, 13, 13));
    }

    #[test]
    fn clamps_to_the_drawable_and_rejects_empty() {
        let r = dirty_to_px(Rect::new(-5.0, 590.0, 20.0, 50.0), 1.0, (800, 600)).unwrap();
        assert_eq!(tuple(r), (0, 590, 15, 10));
        assert!(dirty_to_px(Rect::new(900.0, 0.0, 10.0, 10.0), 1.0, (800, 600)).is_none());
        assert!(dirty_to_px(Rect::new(0.0, 0.0, 0.0, 10.0), 1.0, (800, 600)).is_none());
    }
}
