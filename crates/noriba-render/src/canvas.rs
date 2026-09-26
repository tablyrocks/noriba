//! `Canvas` trait: the OS-neutral immediate-mode drawing surface handed
//! to widget `draw` methods (spec §4.2).

use crate::backend::ShadowId;
use crate::text_api::TextRun;
use crate::{Affine, Bounds, ClipShape, Color, Paint, Point};

/// Immediate-mode drawing surface. One method corresponds to one D2D
/// call sequence in the current implementation (e.g. `push_clip(BottomRounded)`
/// is the same "axis clip + rounded geometric layer" pair as the former
/// gallery `push_body_clip`), so migrating a call site to `Canvas` does not move
/// a pixel.
///
/// Every op is infallible (D5): if the D2D backend fails to build a
/// brush / geometry / layer, it skips that op and defers the first error
/// to `RenderFrame::end_frame`, which then does not present (D18).
pub trait Canvas {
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
    fn draw_shadow(&mut self, shadow: ShadowId, bounds: Bounds);
    fn push_clip(&mut self, clip: ClipShape);
    fn pop_clip(&mut self);
    fn transform(&self) -> Affine;
    fn set_transform(&mut self, t: Affine);
    /// Physical-pixel snapping basis (1.5 = 150%). Not a drawing scale.
    fn dpi_scale(&self) -> f32;

    /// Escape hatch for code not yet migrated off raw D2D. Windows-only,
    /// temporary: exists only between Task 7 and Task 15 and is removed
    /// once migration completes (spec §5.1).
    #[cfg(target_os = "windows")]
    #[doc(hidden)]
    fn d2d_context(&self) -> Option<windows::Win32::Graphics::Direct2D::ID2D1DeviceContext> {
        None
    }
    /// Escape hatch: records a deferred error raised by legacy-path code
    /// still calling raw D2D directly (temporary, see `d2d_context`).
    #[cfg(target_os = "windows")]
    #[doc(hidden)]
    fn record_error(&mut self, message: String) {
        let _ = message;
    }
}
