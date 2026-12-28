//! #452 mockup (temporary): three candidate arrangements of the reply panel's
//! fourteen keys, each at a wide panel and at the panel's minimum width.
//! It is here to be looked at and compared; the chosen arrangement moves into
//! `RemoteInputPanelLayout` and this file goes away.

use crate::primitives::{Rect, RoundedRect, StrokeSpec, Text, TextAlign};
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::viewer::sections::{CANVAS_PAD_X, CAPTION_HEIGHT, SECTION_GAP, draw_caption};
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
const PANEL_H: f32 = PAD * 2.0 + FIELD_H + ROW_GAP + KEY_H + ROW_GAP + KEY_H + ROW_GAP + STATUS_H;

/// The panel's width on a 1200 px terminal (62 %), a middle width and its minimum width.
const WIDTHS: [f32; 3] = [744.0, 520.0, 360.0];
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
    rows: [Row; 2],
}

const ARRANGEMENTS: [Arrangement; 4] = [
    Arrangement {
        note: "A. by purpose, 7 + 7: choose and answer / erase, stop, look back",
        rows: [
            Row {
                cols: &[1.0, 1.0, 1.0, 1.0, 0.4, 1.6, 1.2, 1.2],
                cells: &[
                    (0, 1, "↑"),
                    (1, 1, "↓"),
                    (2, 1, "←"),
                    (3, 1, "→"),
                    (5, 1, "Enter"),
                    (6, 1, "Esc"),
                    (7, 1, "Tab"),
                ],
            },
            Row {
                cols: &[1.2, 1.2, 0.4, 1.8, 0.4, 1.5, 1.5, 1.9, 1.9],
                cells: &[
                    (0, 1, "BS"),
                    (1, 1, "Del"),
                    (3, 1, "Ctrl+C"),
                    (5, 1, "PgUp"),
                    (6, 1, "PgDn"),
                    (7, 1, "Scroll ▲"),
                    (8, 1, "Scroll ▼"),
                ],
            },
        ],
    },
    Arrangement {
        note: "B. keys that reach the app (9) / Ctrl+C apart, then the view keys",
        rows: [
            Row {
                cols: &[1.0, 1.0, 1.0, 1.0, 0.4, 1.6, 1.2, 1.2, 0.4, 1.2, 1.2],
                cells: &[
                    (0, 1, "↑"),
                    (1, 1, "↓"),
                    (2, 1, "←"),
                    (3, 1, "→"),
                    (5, 1, "Enter"),
                    (6, 1, "Esc"),
                    (7, 1, "Tab"),
                    (9, 1, "BS"),
                    (10, 1, "Del"),
                ],
            },
            Row {
                cols: &[1.8, 1.2, 1.5, 1.5, 1.9, 1.9],
                cells: &[
                    (0, 1, "Ctrl+C"),
                    (2, 1, "PgUp"),
                    (3, 1, "PgDn"),
                    (4, 1, "Scroll ▲"),
                    (5, 1, "Scroll ▼"),
                ],
            },
        ],
    },
    Arrangement {
        note: "C. keyboard-like: answer / erase left, arrows as an inverted T, up / down pairs stacked",
        rows: [
            Row {
                cols: &C_COLS,
                cells: &[
                    (0, 1, "Esc"),
                    (1, 1, "Tab"),
                    (2, 1, "BS"),
                    (3, 1, "Del"),
                    (4, 1, "Enter"),
                    (7, 1, "↑"),
                    (10, 1, "PgUp"),
                    (11, 1, "Scroll ▲"),
                ],
            },
            Row {
                cols: &C_COLS,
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
        note: "D. C with Home / End beside the up arrow (16 keys)",
        rows: [
            Row {
                cols: &D_COLS,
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
                cols: &D_COLS,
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
];

/// Arrangement D's columns: the arrow block's side columns are wide enough for Home / End.
const D_COLS: [f32; 12] = [1.2, 1.2, 1.2, 1.2, 1.6, 0.3, 1.4, 1.0, 1.4, 0.3, 1.5, 1.9];

/// Arrangement C's columns, shared by both rows so the pairs line up.
const C_COLS: [f32; 12] = [1.2, 1.2, 1.2, 1.2, 1.6, 0.3, 1.0, 1.0, 1.0, 0.3, 1.5, 1.9];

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
        "#452 mockup — reply panel key arrangements (744 px, 520 px and the 360 px minimum)",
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
                Rect::new(CANVAS_PAD_X, y, width, PANEL_H),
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
    for row in &arrangement.rows {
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

    label(
        canvas,
        fonts,
        Rect::new(inner_x, key_y, inner_w, STATUS_H),
        "Delivered",
        palette.on_surface_variant,
        TextAlign::Leading,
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
