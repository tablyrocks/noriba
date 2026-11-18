//! The canvas tooltip (#238) on the Widgets page: a short name and a long
//! folded name next to a fake rail tile, and the header's New Terminal
//! button with its label below. Kept apart from `widget_sections` to keep
//! that file under the size limit.

use crate::primitives::{ElevationShadow, IconName, Rect, RoundedRect, StrokeSpec, Text};
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::viewer::sections::{CANVAS_PAD_X, CAPTION_HEIGHT, SECTION_GAP, draw_caption};
use crate::widgets::{
    IconButton, IconButtonSize, ProjectHeader, ProjectRail, Tooltip, TooltipSide,
};
use noriba_render::Canvas;

/// Height of the sample area: room for a 3-line tooltip beside a tile.
const SAMPLE_H: f32 = 100.0;
/// Width of one sample column: a tile, the gap and a maximal tooltip.
const COLUMN_W: f32 = 400.0;

/// Height of the section.
pub(super) const HEIGHT: f32 = CAPTION_HEIGHT + SAMPLE_H + SECTION_GAP;

/// A project name that folds into three lines and ends with `…`.
const LONG_NAME: &str = "PM反省会の議事録と次の四半期に向けたロードマップ検討と社内勉強会の資料置き場とその他もろもろの共有フォルダ";

/// The tooltip (#238): two rail-tile samples (short, long) and an icon
/// button sample. Returns the height used.
pub(super) fn draw_tooltip_section(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadow: &ElevationShadow,
    canvas_width: f32,
    top_y: f32,
) -> f32 {
    let mut y = top_y;
    draw_caption(canvas, fonts, palette, y, "Tooltip (#238)");
    y += CAPTION_HEIGHT;

    let window = Rect::new(
        CANVAS_PAD_X,
        y,
        (canvas_width - CANVAS_PAD_X * 2.0).max(0.0),
        SAMPLE_H,
    );
    let tile_y = y + 8.0;

    for (i, name) in ["PM検討", LONG_NAME].into_iter().enumerate() {
        let tile = Rect::new(
            CANVAS_PAD_X + i as f32 * COLUMN_W,
            tile_y,
            ProjectRail::CELL_PX,
            ProjectRail::CELL_PX,
        );
        RoundedRect {
            rect: tile,
            radius: ProjectRail::TILE_RADIUS,
            fill: None,
            stroke: Some(StrokeSpec {
                color: palette.primary_soft,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(canvas);
        Text::new(
            Rect::new(tile.x + 6.0, tile.y + 6.0, tile.width - 12.0, 20.0),
            "PM",
            TextStyle::LabelMd,
            palette.on_surface_variant,
        )
        .draw(canvas, fonts);
        if let Some(tip) = Tooltip::build(name, tile, TooltipSide::Right, window, &[], fonts) {
            tip.draw(canvas, fonts, palette, shadow);
        }
    }

    let button = IconButton::new(
        Rect::new(CANVAS_PAD_X + 2.0 * COLUMN_W, tile_y, 28.0, 28.0),
        IconName::Terminal,
    )
    .with_size(IconButtonSize::Sm);
    button.draw(canvas, fonts, palette);
    if let Some(tip) = Tooltip::build(
        ProjectHeader::NEW_TERMINAL_LABEL,
        button.rect,
        TooltipSide::Below,
        window,
        &[],
        fonts,
    ) {
        tip.draw(canvas, fonts, palette, shadow);
    }

    HEIGHT
}
