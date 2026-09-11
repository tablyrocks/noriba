//! Rounded rectangle primitive — the geometric basis of every card,
//! button, and chip in the mockup. Pill shapes use `Radius::Full`,
//! which resolves to `height / 2` at draw time.

use crate::tokens::{Radius, Rgb};

/// Axis-aligned rectangle in DIPs. Origin is top-left, y grows down
/// (D2D convention). Kept as f32 so it round-trips DirectWrite metrics
/// without loss.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
    pub fn right(&self) -> f32 {
        self.x + self.width
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }
}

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
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::primitives::DrawError;
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ROUNDED_RECT, ID2D1DeviceContext, ID2D1RenderTarget,
    };
    use windows::core::Interface;

    fn to_d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
        let [r, g, b, a] = rgb.to_rgba_f32(alpha);
        D2D1_COLOR_F { r, g, b, a }
    }

    impl RoundedRect {
        /// Emit D2D calls to draw the shape into `ctx`. Assumes caller
        /// has already begun the frame (`begin_draw`).
        pub fn draw(&self, ctx: &ID2D1DeviceContext) -> Result<(), DrawError> {
            let radius = self.effective_radius();
            let rounded = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: self.rect.x,
                    top: self.rect.y,
                    right: self.rect.right(),
                    bottom: self.rect.bottom(),
                },
                radiusX: radius,
                radiusY: radius,
            };
            let rt: ID2D1RenderTarget = ctx
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
            unsafe {
                if let Some((color, alpha)) = self.fill {
                    let brush = rt
                        .CreateSolidColorBrush(&to_d2d_color(color, alpha), None)
                        .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush fill: {e}")))?;
                    ctx.FillRoundedRectangle(&rounded, &brush);
                }
                if let Some(stroke) = self.stroke {
                    let brush = rt
                        .CreateSolidColorBrush(&to_d2d_color(stroke.color, stroke.alpha), None)
                        .map_err(|e| {
                            DrawError::D2d(format!("CreateSolidColorBrush stroke: {e}"))
                        })?;
                    ctx.DrawRoundedRectangle(&rounded, &brush, stroke.width_px, None);
                }
            }
            Ok(())
        }
    }
}
