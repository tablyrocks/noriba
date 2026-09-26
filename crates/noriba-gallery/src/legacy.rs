//! Escape hatch into the still-Direct2D-typed gallery primitives /
//! widgets (temporary: Task 9 -> Task 15). Mirrors
//! `noriba-gui/src/widget_tree/draw/helpers.rs`'s `legacy_ctx`.

#![cfg(target_os = "windows")]

use crate::primitives::{DrawError, Rect};
use noriba_render::{Bounds, Canvas};
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

/// Escape hatch (temporary, Task 9 -> Task 15): the Direct2D context
/// behind `canvas`, for calls into gallery primitives / widgets that have
/// not been migrated to `Canvas` yet.
pub(crate) fn legacy_ctx(canvas: &dyn Canvas) -> ID2D1DeviceContext {
    canvas
        .d2d_context()
        .expect("legacy D2D hatch: canvas must be a D2dCanvas")
}

/// `Bounds` for the gallery's own `Rect` (a distinct type from
/// `noriba_render::Rect` until Task 12 moves it into noriba-render, where
/// plain `Bounds::from(rect)` takes over). Same f32 expressions as
/// `Bounds::from` / the old `D2D_RECT_F` literals: `x + width`,
/// `y + height` via `Rect::right` / `Rect::bottom`.
pub(crate) fn to_bounds(r: Rect) -> Bounds {
    Bounds {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

/// Routes a not-yet-migrated component's draw error into the canvas's
/// deferred error, so the frame ends without presenting (D18). Mirrors
/// `noriba-gui/src/widget_tree/draw/helpers.rs`'s `legacy`.
pub(crate) fn legacy(canvas: &mut dyn Canvas, result: Result<(), DrawError>) {
    if let Err(e) = result {
        canvas.record_error(e.to_string());
    }
}
