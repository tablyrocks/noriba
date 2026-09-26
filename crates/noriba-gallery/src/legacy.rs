//! Escape hatch into `GridPainter`, the last Direct2D-typed painter the
//! gallery calls (temporary: Task 9 -> Task 15). Mirrors
//! `noriba-gui/src/widget_tree/draw/helpers.rs`'s `legacy_ctx`.

#![cfg(target_os = "windows")]

use noriba_render::Canvas;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

/// Escape hatch (temporary, Task 9 -> Task 15): the Direct2D context
/// behind `canvas`, for `GridPainter::paint`, which has not been migrated
/// to `Canvas` yet.
pub(crate) fn legacy_ctx(canvas: &dyn Canvas) -> ID2D1DeviceContext {
    canvas
        .d2d_context()
        .expect("legacy D2D hatch: canvas must be a D2dCanvas")
}

/// Routes a not-yet-migrated painter's error into the canvas's deferred
/// error, so the frame ends without presenting (D18). Mirrors
/// `noriba-gui/src/widget_tree/draw/helpers.rs`'s `legacy`.
pub(crate) fn legacy(canvas: &mut dyn Canvas, result: Result<(), String>) {
    if let Err(e) = result {
        canvas.record_error(e);
    }
}
