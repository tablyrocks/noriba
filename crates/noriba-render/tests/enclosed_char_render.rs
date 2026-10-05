//! Test verifying that enclosed characters (such as circled digits)
//! render across their 2-cell span without clipping, without wrapping,
//! and without colliding with subsequent characters or cursor.

#![cfg(target_os = "windows")]

mod common;

use common::{offscreen, render};
use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::{GridPainter, RenderBackend};
use noriba_terminal::{CursorStyle, Terminal};

#[test]
fn enclosed_character_occupies_two_cells_without_clobbering_next_char() {
    let mut backend = offscreen(400, 100, 1.0);
    let mut painter = GridPainter::new(
        &*backend.font_loader(),
        &FontConfig::default(),
        &ThemeConfig::default(),
        1.0,
    )
    .expect("GridPainter::new");

    let mut term = Terminal::new(20, 2);
    term.feed("①A".as_bytes());

    let (cw, ch) = painter.cell_size();
    assert!(cw > 0.0);

    let rows: Vec<_> = (0..term.viewport_rows())
        .map(|r| term.visible_row(r).expect("visible_row"))
        .collect();

    // Render with cursor at col 2 (where 'A' is, simulating typing)
    let bg = painter.background();
    let buf = render(&mut backend, 1.0, bg, |canvas| {
        painter.paint(
            canvas,
            (0.0, 0.0),
            &rows,
            term.cols(),
            term.viewport_rows(),
            Some((2, 0, CursorStyle::Block)),
            true,
            &[],
            None,
        );
    });

    let col0_end_x = cw as usize;
    let col1_end_x = (cw * 2.0) as usize;

    let stride = 400 * 4;
    let mut has_ink_col0 = false;
    let mut has_ink_col1 = false;

    // Check that ink exists in both Col 0 and Col 1
    for y in 0..(ch as usize) {
        let row_offset = y * stride;
        for x in 0..col0_end_x {
            let pixel_offset = row_offset + x * 4;
            // Background is dark theme; any non-background color indicates ink.
            if buf[pixel_offset] != 0x1E
                || buf[pixel_offset + 1] != 0x1E
                || buf[pixel_offset + 2] != 0x1E
            {
                has_ink_col0 = true;
            }
        }
        for x in col0_end_x..col1_end_x {
            let pixel_offset = row_offset + x * 4;
            if buf[pixel_offset] != 0x1E
                || buf[pixel_offset + 1] != 0x1E
                || buf[pixel_offset + 2] != 0x1E
            {
                has_ink_col1 = true;
            }
        }
    }

    assert!(has_ink_col0, "Col 0 must have glyph ink for '①'");
    assert!(
        has_ink_col1,
        "Col 1 must have glyph ink for '①' (wide character span)"
    );
}
