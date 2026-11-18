//! #238: draws the rail / icon button tooltip. It pushes no hit, so the
//! widget under it keeps its hover and clicks.

use noriba_gallery::primitives::Rect;
use noriba_gallery::tokens::Palette;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_gallery::widgets::Tooltip;
use noriba_render::Canvas;

use crate::shadows::PhaseShadows;
use crate::state::tooltip::TooltipTarget;

/// A `None` from `Tooltip::build` (no room, or it would cover `avoid`) draws
/// nothing.
pub(super) fn draw_tooltip(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadows: &PhaseShadows,
    window: Rect,
    target: &TooltipTarget,
    avoid: &[Rect],
) {
    if let Some(tip) = Tooltip::build(
        &target.text,
        target.anchor,
        target.side,
        window,
        avoid,
        fonts,
    ) {
        tip.draw(canvas, fonts, palette, &shadows.level1);
    }
}
