use super::*;

/// A translucent mint wash over `rect`, scaled by `value` (0.0 = invisible,
/// 1.0 = the same 0.7-alpha wash `resolve_row_surface`/`resolve_fill` use
/// for a *discrete* `InteractionState::Hover` elsewhere in
/// `noriba-gallery`). Drawn as a top-layer pass in `noriba-gui` — rather
/// than threaded into each gallery widget's own `draw` — because none of
/// the P3 widgets carry a continuous hover value today; this keeps that
/// (larger) API change out of Task 13's scope while still giving every
/// hit-testable control the fade the mockup calls for. A no-op for
/// `value <= 0.0` so idle widgets pay nothing extra.
pub(super) fn draw_hover_overlay(
    canvas: &mut dyn Canvas,
    palette: &Palette,
    rect: Rect,
    radius: Radius,
    value: f32,
) {
    if value <= 0.0 {
        return;
    }
    RoundedRect {
        rect,
        radius,
        fill: Some((palette.surface_subtle, 0.7 * value.clamp(0.0, 1.0))),
        stroke: None,
    }
    .draw(canvas);
}
