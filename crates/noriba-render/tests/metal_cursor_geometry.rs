//! v0.4.16 (RENDER-005): the Metal twin of `cursor_geometry.rs` — on a real
//! Metal device a block cursor on a full-width glyph covers both cells,
//! whether it sits on the leader cell or on the continuation cell. Run with
//! `NORIBA_REQUIRE_METAL=1` on a Mac so a missing device fails instead of
//! skipping.
#![cfg(target_os = "macos")]

use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::GridPainter;
use noriba_render::metal::test_support::Offscreen;
use noriba_terminal::{Cell, Color, CursorStyle, Row};

const SCALE: f32 = 2.0;
const RED: (u8, u8, u8) = (255, 0, 0);

fn close(actual: (u8, u8, u8), expected: (u8, u8, u8)) -> bool {
    let d = |a: u8, b: u8| (a as i16 - b as i16).abs() <= 8;
    d(actual.0, expected.0) && d(actual.1, expected.1) && d(actual.2, expected.2)
}

/// A row whose cells 0 and 1 hold a red-background full-width glyph.
fn wide_glyph_row() -> Row {
    let mut row = Row::blank(10);
    let red = Cell {
        ch: 'あ',
        text: None,
        fg: Color::Rgb(0, 0, 0),
        bg: Color::Rgb(255, 0, 0),
        attrs: Default::default(),
        link: None,
    };
    row.cells[0] = red.clone();
    row.cells[1] = Cell { ch: ' ', ..red };
    row
}

/// Renders the row with an optional block cursor at `cursor_col` and
/// returns the pixel at the top-right corner of cell 1, away from glyph ink.
fn cell1_corner(test: &str, cursor_col: Option<u16>) -> Option<(u8, u8, u8)> {
    let off = Offscreen::new(test, 256, 64)?;
    let font = FontConfig {
        family: "Menlo".into(),
        size: 16.0,
    };
    let mut painter = GridPainter::new(
        off.font_loader.as_ref(),
        &font,
        &ThemeConfig::default(),
        SCALE,
    )
    .expect("GridPainter::new");
    let (cw, _ch) = painter.cell_size();
    let row = wide_glyph_row();
    let cursor = cursor_col.map(|col| (col, 0u16, CursorStyle::Block));
    let buf = off.render(SCALE, |canvas| {
        painter.paint(
            canvas,
            (0.0, 0.0),
            &[&row],
            10,
            1,
            cursor,
            true,
            &[],
            None,
            &[],
        );
    });
    let x = ((2.0 * cw) * SCALE) as usize - 3;
    Some(off.rgb(&buf, x, 2))
}

#[test]
fn without_a_cursor_cell1_keeps_the_red_background() {
    let Some(px) = cell1_corner("metal_cursor_without_cursor", None) else {
        return;
    };
    assert!(close(px, RED), "control: cell 1 is red, got {px:?}");
}

#[test]
fn block_cursor_on_wide_char_spans_two_cells() {
    let Some(px) = cell1_corner("metal_cursor_on_leader_cell", Some(0)) else {
        return;
    };
    assert!(
        !close(px, RED),
        "cell 1 must be covered by the cursor block, got {px:?}"
    );
}

#[test]
fn block_cursor_on_continuation_cell_spans_two_cells() {
    let Some(px) = cell1_corner("metal_cursor_on_continuation_cell", Some(1)) else {
        return;
    };
    assert!(
        !close(px, RED),
        "cell 1 must be covered when the cursor is on the continuation cell, got {px:?}"
    );
}
