//! #452 mockup (temporary): the proposed arrangement of the reply panel's
//! sixteen keys, in two rows and in three, each at four panel widths.
//! It is here to be looked at and compared; the chosen arrangement moves into
//! `RemoteInputPanelLayout` and this file goes away.

use crate::primitives::{Rect, RoundedRect, StrokeSpec, Text, TextAlign};
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::viewer::sections::{CANVAS_PAD_X, CAPTION_HEIGHT, SECTION_GAP, draw_caption};
use crate::widgets::{DotSurface, StatusLabel, StatusTone, draw_status_label};
use noriba_render::Canvas;

const PAD: f32 = 12.0;
const ROW_GAP: f32 = 8.0;
const FIELD_H: f32 = 36.0;
const SEND_W: f32 = 72.0;
const CLOSE_W: f32 = 24.0;
const KEY_H: f32 = 28.0;
const KEY_GAP: f32 = 6.0;
const KEY_UNIT_MAX: f32 = 48.0;
const STATUS_H: f32 = 16.0;
/// The tallest panel (three key rows); every sample gets this much room.
const PANEL_H: f32 = panel_height(3);

const fn panel_height(key_rows: usize) -> f32 {
    PAD * 2.0 + FIELD_H + ROW_GAP + (KEY_H + ROW_GAP) * key_rows as f32 + STATUS_H
}

/// The panel's width on a 1200 px terminal (62 %), the width where the rows change, one under it and the minimum.
const WIDTHS: [f32; 4] = [744.0, 520.0, 480.0, 360.0];
const NOTE_H: f32 = 22.0;
const PANEL_GAP: f32 = 12.0;
const LAYOUT_H: f32 = NOTE_H + (PANEL_H + PANEL_GAP) * WIDTHS.len() as f32 + 8.0;

/// One key row: the column weights (a column no cell covers is a blank), and
/// the cells as (first column, columns covered, label).
struct Row {
    cols: &'static [f32],
    cells: &'static [(usize, usize, &'static str)],
}

struct Arrangement {
    note: &'static str,
    rows: &'static [Row],
}

const ARRANGEMENTS: [Arrangement; 2] = [
    Arrangement {
        note: "Wide (520 px and up): two rows. Answer / erase left, arrows with Home / End, up / down pairs stacked",
        rows: &[
            Row {
                cols: &WIDE_COLS,
                cells: &[
                    (0, 1, "Esc"),
                    (1, 1, "Tab"),
                    (2, 1, "BS"),
                    (3, 1, "Del"),
                    (4, 1, "Enter"),
                    (6, 1, "Home"),
                    (7, 1, "↑"),
                    (8, 1, "End"),
                    (10, 1, "PgUp"),
                    (11, 1, "Scroll ▲"),
                ],
            },
            Row {
                cols: &WIDE_COLS,
                cells: &[
                    (0, 2, "Ctrl+C"),
                    (6, 1, "←"),
                    (7, 1, "↓"),
                    (8, 1, "→"),
                    (10, 1, "PgDn"),
                    (11, 1, "Scroll ▼"),
                ],
            },
        ],
    },
    Arrangement {
        note: "Narrow (under 520 px): three rows. The answer / erase keys get their own row",
        rows: &[
            Row {
                cols: &[1.2, 1.2, 1.2, 1.2, 1.7],
                cells: &[
                    (0, 1, "Esc"),
                    (1, 1, "Tab"),
                    (2, 1, "BS"),
                    (3, 1, "Del"),
                    (4, 1, "Enter"),
                ],
            },
            Row {
                cols: &NARROW_COLS,
                cells: &[
                    (2, 1, "Home"),
                    (3, 1, "↑"),
                    (4, 1, "End"),
                    (6, 1, "PgUp"),
                    (7, 1, "Scroll ▲"),
                ],
            },
            Row {
                cols: &NARROW_COLS,
                cells: &[
                    (0, 1, "Ctrl+C"),
                    (2, 1, "←"),
                    (3, 1, "↓"),
                    (4, 1, "→"),
                    (6, 1, "PgDn"),
                    (7, 1, "Scroll ▼"),
                ],
            },
        ],
    },
];

/// The two-row columns, shared by both rows so the pairs line up; each weight
/// follows the width its label needs, so every label fits from 520 px up.
const WIDE_COLS: [f32; 12] = [1.2, 1.2, 1.2, 1.2, 1.7, 0.2, 1.45, 1.0, 1.45, 0.2, 1.5, 2.4];

/// The columns of the lower two rows of the three-row arrangement.
const NARROW_COLS: [f32; 8] = [1.9, 0.2, 1.4, 0.95, 1.4, 0.2, 1.45, 2.3];

pub const HEIGHT: f32 = CAPTION_HEIGHT + LAYOUT_H * ARRANGEMENTS.len() as f32 + SECTION_GAP;

/// The width of a weight-1 column that lets `row` fit in `inner_w`.
fn unit_for(row: &Row, inner_w: f32) -> f32 {
    let gaps = KEY_GAP * (row.cols.len() - 1) as f32;
    let total: f32 = row.cols.iter().sum();
    ((inner_w - gaps).max(0.0) / total).min(KEY_UNIT_MAX)
}

/// Draws the section and returns the height it used.
pub fn draw_remote_key_layout_mockup(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    top_y: f32,
) -> f32 {
    draw_caption(
        canvas,
        fonts,
        palette,
        top_y,
        "#452 mockup — reply panel key arrangements (744, 520, 480 and the 360 px minimum)",
    );
    let mut y = top_y + CAPTION_HEIGHT;
    for arrangement in &ARRANGEMENTS {
        Text::new(
            Rect::new(CANVAS_PAD_X, y, 1100.0, NOTE_H),
            arrangement.note,
            TextStyle::BodySm,
            palette.on_surface_variant,
        )
        .draw(canvas, fonts);
        y += NOTE_H;
        for width in WIDTHS {
            draw_panel(
                canvas,
                fonts,
                palette,
                Rect::new(CANVAS_PAD_X, y, width, panel_height(arrangement.rows.len())),
                arrangement,
            );
            y += PANEL_H + PANEL_GAP;
        }
        y += 8.0;
    }
    HEIGHT
}

fn draw_panel(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    frame: Rect,
    arrangement: &Arrangement,
) {
    outlined(canvas, palette, frame, palette.outline_variant);
    let inner_x = frame.x + PAD;
    let inner_w = frame.width - PAD * 2.0;

    // The field row: field, send, close.
    let row_y = frame.y + PAD;
    let close_x = inner_x + inner_w - CLOSE_W;
    let send_x = close_x - ROW_GAP - SEND_W;
    let field = Rect::new(inner_x, row_y, send_x - ROW_GAP - inner_x, FIELD_H);
    outlined(canvas, palette, field, palette.outline);
    label(
        canvas,
        fonts,
        Rect::new(field.x + 8.0, field.y, field.width - 8.0, field.height),
        "reply text",
        palette.on_surface_variant,
        TextAlign::Leading,
    );
    let send = Rect::new(send_x, row_y, SEND_W, FIELD_H);
    RoundedRect {
        rect: send,
        radius: Radius::Sm,
        fill: Some((palette.primary, 1.0)),
        stroke: None,
    }
    .draw(canvas);
    label(
        canvas,
        fonts,
        send,
        "Send",
        palette.on_primary,
        TextAlign::Center,
    );
    label(
        canvas,
        fonts,
        Rect::new(close_x, row_y, CLOSE_W, FIELD_H),
        "×",
        palette.on_surface,
        TextAlign::Center,
    );

    // One unit for both rows, so a key keeps its size from row to row.
    let unit = arrangement
        .rows
        .iter()
        .map(|row| unit_for(row, inner_w))
        .fold(f32::INFINITY, f32::min);
    let mut key_y = row_y + FIELD_H + ROW_GAP;
    for row in arrangement.rows {
        let mut xs = Vec::with_capacity(row.cols.len());
        let mut x = inner_x;
        for weight in row.cols {
            xs.push((x, unit * weight));
            x += unit * weight + KEY_GAP;
        }
        for (first, span, text) in row.cells {
            let (x0, _) = xs[*first];
            let (x1, w1) = xs[first + span - 1];
            let rect = Rect::new(x0, key_y, x1 + w1 - x0, KEY_H);
            outlined(canvas, palette, rect, palette.outline);
            label(
                canvas,
                fonts,
                rect,
                text,
                palette.on_surface,
                TextAlign::Center,
            );
        }
        key_y += KEY_H + ROW_GAP;
    }

    // The status line as the app draws it, with the hint for an old peer.
    draw_status_label(
        canvas,
        fonts,
        palette,
        Rect::new(inner_x, key_y, inner_w, STATUS_H),
        &StatusLabel::plain(
            "BS / Del / Home / End need v1.1.0+".to_string(),
            StatusTone::Waiting,
        ),
        TextStyle::LabelSm,
        DotSurface::Panel,
        None,
    );
}

fn outlined(canvas: &mut dyn Canvas, palette: &Palette, rect: Rect, color: crate::tokens::Rgb) {
    RoundedRect {
        rect,
        radius: Radius::Sm,
        fill: Some((palette.surface, 1.0)),
        stroke: Some(StrokeSpec {
            color,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(canvas);
}

fn label(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    rect: Rect,
    text: &str,
    color: crate::tokens::Rgb,
    align: TextAlign,
) {
    let style = TextStyle::LabelMd;
    let lh = style.line_height_px();
    Text::new(
        Rect::new(rect.x, rect.y + (rect.height - lh) / 2.0, rect.width, lh),
        text,
        style,
        color,
    )
    .with_align(align)
    .draw(canvas, fonts);
}
