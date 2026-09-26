//! Rounded rectangle primitive — the geometric basis of every card,
//! button, and chip in the mockup. Pill shapes use `Radius::Full`,
//! which resolves to `height / 2` at draw time.

use crate::tokens::{Radius, Rgb};
use noriba_render::{Bounds, Canvas, Paint};

/// Re-exported from `noriba-render` (v0.5.0-mac.1b) so gallery,
/// gui, and render share one layout rectangle type and `Bounds::from`
/// applies everywhere. Keeps the `noriba_gallery::primitives::Rect` path.
pub use noriba_render::Rect;

#[derive(Debug, Clone, Copy)]
pub struct StrokeSpec {
    pub color: Rgb,
    pub alpha: f32,
    pub width_px: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct RoundedRect {
    pub rect: Rect,
    pub radius: Radius,
    /// Fill (color, alpha). None = no fill (outline-only).
    pub fill: Option<(Rgb, f32)>,
    /// Optional stroke on top of the fill.
    pub stroke: Option<StrokeSpec>,
}

impl RoundedRect {
    /// The px radius the shape will actually be drawn with. Pulled out
    /// so unit tests can verify pill / fixed variants without a D2D
    /// context.
    pub fn effective_radius(&self) -> f32 {
        self.radius.px(self.rect.height)
    }

    /// Draw the shape: the fill first, then the stroke on top of it.
    pub fn draw(&self, canvas: &mut dyn Canvas) {
        let radius = self.effective_radius();
        if let Some((color, alpha)) = self.fill {
            canvas.fill_rounded_rect(
                Bounds::from(self.rect),
                radius,
                &Paint::Solid(color.with_alpha(alpha)),
            );
        }
        if let Some(stroke) = self.stroke {
            canvas.stroke_rounded_rect(
                Bounds::from(self.rect),
                radius,
                stroke.color.with_alpha(stroke.alpha),
                stroke.width_px,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_radius_is_half_height() {
        let r = RoundedRect {
            rect: Rect::new(0.0, 0.0, 200.0, 40.0),
            radius: Radius::Full,
            fill: Some((Rgb::new(0, 0, 0), 1.0)),
            stroke: None,
        };
        assert_eq!(r.effective_radius(), 20.0);
    }

    #[test]
    fn default_radius_ignores_height() {
        let r = RoundedRect {
            rect: Rect::new(0.0, 0.0, 300.0, 200.0),
            radius: Radius::Default,
            fill: None,
            stroke: None,
        };
        assert_eq!(r.effective_radius(), 20.0);
    }

    #[test]
    fn rect_right_and_bottom_derive_from_origin_plus_size() {
        let r = Rect::new(10.0, 20.0, 100.0, 50.0);
        assert_eq!(r.right(), 110.0);
        assert_eq!(r.bottom(), 70.0);
    }

    #[test]
    fn from_center_size_centers_on_the_given_point() {
        let r = Rect::from_center_size((10.0, 10.0), 16.0, 16.0);
        assert_eq!(r.x, 2.0);
        assert_eq!(r.y, 2.0);
        assert_eq!(r.width(), 16.0);
        assert_eq!(r.height(), 16.0);
    }

    #[test]
    fn rect_contains_point_and_rect() {
        let r = Rect::new(10.0, 20.0, 100.0, 50.0);
        assert!(r.contains_point((10.0, 20.0)));
        assert!(r.contains_point((110.0, 70.0)));
        assert!(!r.contains_point((9.0, 20.0)));
        assert!(!r.contains_point((111.0, 70.0)));

        let inner = Rect::new(20.0, 30.0, 40.0, 20.0);
        assert!(r.contains_rect(&inner));
        let outer = Rect::new(5.0, 20.0, 100.0, 50.0);
        assert!(!r.contains_rect(&outer));
    }

    #[test]
    fn draw_fills_then_strokes_with_the_same_bounds_and_radius() {
        use noriba_render::{Bounds, DrawCmd, Paint, RecordingCanvas};
        let rect = Rect::new(10.0, 20.0, 100.0, 40.0);
        let fill = Rgb::new(10, 20, 30);
        let stroke = Rgb::new(200, 100, 50);
        let r = RoundedRect {
            rect,
            radius: Radius::Full,
            fill: Some((fill, 0.5)),
            stroke: Some(StrokeSpec {
                color: stroke,
                alpha: 0.25,
                width_px: 2.0,
            }),
        };
        let mut canvas = RecordingCanvas::new(1.0);
        r.draw(&mut canvas);
        assert_eq!(
            canvas.cmds,
            vec![
                DrawCmd::FillRoundedRect {
                    bounds: Bounds::from(rect),
                    radius: 20.0,
                    paint: Paint::Solid(fill.with_alpha(0.5)),
                },
                DrawCmd::StrokeRoundedRect {
                    bounds: Bounds::from(rect),
                    radius: 20.0,
                    color: stroke.with_alpha(0.25),
                    width: 2.0,
                },
            ]
        );
    }
}
