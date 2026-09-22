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
    /// Builds a rect of `(w, h)` centered on `center`. v0.4.6: used by
    /// `Spinner::bounding_box` since a spinner is defined by its center
    /// and radius, not a top-left origin.
    pub fn from_center_size(center: (f32, f32), w: f32, h: f32) -> Self {
        Self {
            x: center.0 - w / 2.0,
            y: center.1 - h / 2.0,
            width: w,
            height: h,
        }
    }
    pub fn right(&self) -> f32 {
        self.x + self.width
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }
    pub fn width(&self) -> f32 {
        self.width
    }
    pub fn height(&self) -> f32 {
        self.height
    }
    /// True iff the point (x, y) is inside this rect (right / bottom
    /// edges exclusive). This is a deliberately simpler convention than
    /// `HitTestMap`'s click hit-test (which is inclusive on right/bottom):
    /// drop-zone gating and other same-shape geometry checks are the
    /// intended use.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    pub fn contains_point(&self, point: (f32, f32)) -> bool {
        point.0 >= self.x
            && point.0 <= self.right()
            && point.1 >= self.y
            && point.1 <= self.bottom()
    }
    pub fn contains_rect(&self, other: &Rect) -> bool {
        other.x >= self.x
            && other.right() <= self.right()
            && other.y >= self.y
            && other.bottom() <= self.bottom()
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
}

#[cfg(target_os = "windows")]
pub use win_impl::{pop_body_clip, push_body_clip};

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::primitives::DrawError;
    use std::mem::ManuallyDrop;
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
        D2D1_ROUNDED_RECT, ID2D1DeviceContext, ID2D1Geometry, ID2D1RenderTarget,
    };
    use windows::core::Interface;
    use windows_numerics::Matrix3x2;

    fn to_d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
        let [r, g, b, a] = rgb.to_rgba_f32(alpha);
        D2D1_COLOR_F { r, g, b, a }
    }

    /// Push a "card body" clip onto `ctx`: a rectangle with a straight
    /// top edge and `radius_px`-rounded bottom-left / bottom-right
    /// corners. That is the shape of a card body seated below its
    /// header — square where it meets the header seam, rounded where it
    /// meets the card outline.
    ///
    /// Without this, a body painter (the real grid via `GridPainter::paint`,
    /// which fills every cell background with `FillRectangle`) overpaints
    /// the card's rounded fill at the bottom corners and squares them off.
    /// A plain `PushAxisAlignedClip` cannot express a curve; `TerminalBackdrop`
    /// worked around it by not filling at all, but the real grid has to.
    ///
    /// The trick is a rounded-rect geometric layer whose bounds extend
    /// UP by `radius_px` beyond `body_rect`. The layer's top rounded
    /// corners land above `body_rect.y` and are cut away by an additional
    /// axis-aligned clip pinned to `body_rect`, leaving the top edge flat.
    ///
    /// Callers MUST pair every successful push with `pop_body_clip`.
    /// A `radius_px` of 0 collapses to a plain axis clip.
    pub fn push_body_clip(
        ctx: &ID2D1DeviceContext,
        body_rect: Rect,
        radius_px: f32,
    ) -> Result<(), DrawError> {
        let axis = D2D_RECT_F {
            left: body_rect.x,
            top: body_rect.y,
            right: body_rect.right(),
            bottom: body_rect.bottom(),
        };
        let extended = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: body_rect.x,
                top: body_rect.y - radius_px,
                right: body_rect.right(),
                bottom: body_rect.bottom(),
            },
            radiusX: radius_px,
            radiusY: radius_px,
        };
        // Build the geometry BEFORE pushing anything so a failure here
        // leaves the context's clip stack untouched (no half-pushed
        // state for `pop_body_clip` to have to unwind).
        let base_geo: ID2D1Geometry = unsafe {
            let factory = ctx
                .GetFactory()
                .map_err(|e| DrawError::D2d(format!("GetFactory: {e}")))?;
            factory
                .CreateRoundedRectangleGeometry(&extended)
                .map_err(|e| DrawError::D2d(format!("CreateRoundedRectangleGeometry: {e}")))?
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast ID2D1Geometry: {e}")))?
        };
        let mut params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: axis,
            geometricMask: ManuallyDrop::new(Some(base_geo)),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            // D2D row-vector identity: same shape `scaled_terminal_renderer`
            // constructs by hand, since `windows_numerics` in the pinned
            // 0.62 crate does not expose an `identity()` constructor.
            maskTransform: Matrix3x2 {
                M11: 1.0,
                M12: 0.0,
                M21: 0.0,
                M22: 1.0,
                M31: 0.0,
                M32: 0.0,
            },
            opacity: 1.0,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe {
            ctx.PushAxisAlignedClip(&axis, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            ctx.PushLayer(&params, None);
            // D2D retained its own reference to the geometry via PushLayer;
            // release the one this struct held so the total ref count drops
            // back to one (D2D's) until the matching `PopLayer`.
            ManuallyDrop::drop(&mut params.geometricMask);
            ManuallyDrop::drop(&mut params.opacityBrush);
        }
        Ok(())
    }

    /// Pair for `push_body_clip`. Pops the layer and axis clip in the
    /// reverse order they were pushed.
    pub fn pop_body_clip(ctx: &ID2D1DeviceContext) {
        unsafe {
            ctx.PopLayer();
            ctx.PopAxisAlignedClip();
        }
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
