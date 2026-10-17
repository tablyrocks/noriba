//! `Canvas` trait: the OS-neutral immediate-mode drawing surface handed
//! to widget `draw` methods (spec §4.2).

use crate::backend::ShadowId;
use crate::text_api::TextRun;
use crate::{Affine, Bounds, ClipShape, Color, Paint, Point};

/// Identifies one cached layer for `Canvas::draw_cached_layer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerRequest {
    /// One stored image per id (e.g. one per preview card).
    pub id: u64,
    /// The content version; a different version means the stored image is
    /// out of date.
    pub version: u64,
    /// Reuse the stored image even if its version differs (throttled refresh).
    /// A missing image, or one of a different pixel size, is always redrawn.
    pub allow_stale: bool,
}

/// Immediate-mode drawing surface. One method corresponds to one D2D
/// call sequence in the current implementation (e.g. `push_clip(BottomRounded)`
/// is the same "axis clip + rounded geometric layer" pair as the former
/// gallery `push_body_clip`), so migrating a call site to `Canvas` does not move
/// a pixel.
///
/// Every op is infallible (D5): if the D2D backend fails to build a
/// brush / geometry / layer, it skips that op and defers the first error
/// to `RenderFrame::end_frame`, which then does not present (D18).
pub trait Canvas: AsDynCanvas {
    fn clear(&mut self, color: Color);
    fn fill_rect(&mut self, bounds: Bounds, color: Color);
    fn stroke_rect(&mut self, bounds: Bounds, color: Color, width: f32);
    fn fill_rounded_rect(&mut self, bounds: Bounds, radius: f32, paint: &Paint);
    fn stroke_rounded_rect(&mut self, bounds: Bounds, radius: f32, color: Color, width: f32);
    /// Angles in radians; the arc ends at `start_rad + sweep_rad`. Used by
    /// `Spinner`, matching today's `spinner.rs` `CreatePathGeometry` + `AddArc`.
    fn stroke_arc(
        &mut self,
        center: Point,
        radius: f32,
        start_rad: f32,
        sweep_rad: f32,
        color: Color,
        width: f32,
    );
    fn draw_text(&mut self, run: &TextRun<'_>);
    /// Draws one terminal-grid glyph. Backends may cache the rasterized
    /// glyph; the run is always one cell (or one wide / ambiguous cell pair).
    /// The default draws it as ordinary text.
    fn draw_grid_glyph(&mut self, run: &TextRun<'_>) {
        self.draw_text(run);
    }
    fn draw_shadow(&mut self, shadow: ShadowId, bounds: Bounds);
    /// Draws what `draw` draws inside `bounds` (page coordinates, the same
    /// coordinates `draw` uses). Backends may keep the result as an image
    /// per `req.id` and show it again instead of calling `draw` (see
    /// `LayerRequest`); anything `draw` paints outside `bounds` may then be
    /// lost. The default calls `draw` on this canvas every time.
    fn draw_cached_layer(
        &mut self,
        req: LayerRequest,
        bounds: Bounds,
        draw: &mut dyn FnMut(&mut dyn Canvas),
    ) {
        let _ = (req, bounds);
        draw(self.as_dyn_canvas())
    }
    fn push_clip(&mut self, clip: ClipShape);
    fn pop_clip(&mut self);
    fn transform(&self) -> Affine;
    fn set_transform(&mut self, t: Affine);
    /// Physical-pixel snapping basis (1.5 = 150%). Not a drawing scale.
    fn dpi_scale(&self) -> f32;
}

/// Lets a default `Canvas` method hand `self` on as `&mut dyn Canvas`
/// (a default method cannot coerce an unsized `Self`). Implemented for
/// every sized `Canvas`; not nameable outside this crate.
pub trait AsDynCanvas {
    fn as_dyn_canvas(&mut self) -> &mut dyn Canvas;
}

impl<T: Canvas> AsDynCanvas for T {
    fn as_dyn_canvas(&mut self) -> &mut dyn Canvas {
        self
    }
}
