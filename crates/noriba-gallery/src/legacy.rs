//! Escape hatch into the still-Direct2D-typed gallery primitives /
//! widgets (temporary: Task 9 -> Task 15). Mirrors
//! `noriba-gui/src/widget_tree/draw/helpers.rs`'s `legacy_ctx`.

#![cfg(target_os = "windows")]

use crate::primitives::DrawError;
use noriba_render::Canvas;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

/// Escape hatch (temporary, Task 9 -> Task 15): the Direct2D context
/// behind `canvas`, for calls into gallery primitives / widgets that have
/// not been migrated to `Canvas` yet.
pub(crate) fn legacy_ctx(canvas: &dyn Canvas) -> ID2D1DeviceContext {
    canvas
        .d2d_context()
        .expect("legacy D2D hatch: canvas must be a D2dCanvas")
}

/// Routes a not-yet-migrated component's draw error into the canvas's
/// deferred error, so the frame ends without presenting (D18). Mirrors
/// `noriba-gui/src/widget_tree/draw/helpers.rs`'s `legacy`.
pub(crate) fn legacy(canvas: &mut dyn Canvas, result: Result<(), DrawError>) {
    if let Err(e) = result {
        canvas.record_error(e.to_string());
    }
}
