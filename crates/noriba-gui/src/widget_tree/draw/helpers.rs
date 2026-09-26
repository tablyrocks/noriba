use noriba_gallery::primitives::DrawError;
use noriba_gallery::tokens::Rgb;
use noriba_render::{Canvas, Color};
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

/// `rgb` at `alpha` as a Canvas colour — the same four f32 values the old
/// `to_d2d_color` produced (both go through `Rgb::to_rgba_f32`).
pub(super) fn to_color(rgb: Rgb, alpha: f32) -> Color {
    let [r, g, b, a] = rgb.to_rgba_f32(alpha);
    Color { r, g, b, a }
}

/// Escape hatch (temporary, Task 8 → Task 15): the Direct2D context behind
/// `canvas`, for calls into gallery widgets / primitives and `GridPainter`
/// that have not been migrated to `Canvas` yet.
pub(super) fn legacy_ctx(canvas: &dyn Canvas) -> ID2D1DeviceContext {
    canvas
        .d2d_context()
        .expect("legacy D2D hatch: canvas must be a D2dCanvas")
}

/// Routes a not-yet-migrated component's draw error into the canvas's
/// deferred error, so the frame ends without presenting (D18).
pub(super) fn legacy(canvas: &mut dyn Canvas, result: Result<(), DrawError>) {
    if let Err(e) = result {
        canvas.record_error(e.to_string());
    }
}
