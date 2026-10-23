//! Pixel regressions for enclosed characters at real DirectWrite cell boundaries.
#![cfg(target_os = "windows")]

mod common;

use common::{offscreen, render};
use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::{GridPainter, RenderBackend};
use noriba_terminal::{CursorStyle, Terminal};

const WIDTH: u32 = 400;
const HEIGHT: u32 = 120;
const ORIGIN: (f32, f32) = (20.0, 10.0);

fn frame(text: &str, dpi: f32, cursor: Option<u16>) -> (Vec<u8>, (f32, f32)) {
    let mut backend = offscreen(WIDTH, HEIGHT, dpi);
    let mut painter = GridPainter::new(
        &*backend.font_loader(),
        &FontConfig::default(),
        &ThemeConfig::default(),
        dpi,
    )
    .expect("GridPainter::new");
    let mut term = Terminal::new(20, 2);
    term.feed(text.as_bytes());
    let rows: Vec<_> = (0..term.viewport_rows())
        .map(|r| term.visible_row(r).expect("visible_row"))
        .collect();
    let metrics = painter.cell_size();
    let bg = painter.background();
    let pixels = render(&mut backend, dpi, bg, |canvas| {
        painter.paint(
            canvas,
            ORIGIN,
            &rows,
            term.cols(),
            term.viewport_rows(),
            cursor.map(|col| (col, 0, CursorStyle::Block)),
            true,
            &[],
            None,
            &[],
        );
    });
    (pixels, metrics)
}

fn pixel(buf: &[u8], x: u32, y: u32) -> &[u8] {
    let start = ((y * WIDTH + x) * 4) as usize;
    &buf[start..start + 4]
}

#[test]
fn enclosed_character_fits_in_single_cell_without_bleeding() {
    // Removing the compression / clip must expose ink outside the first cell.
    for dpi in [1.0, 1.5, 2.0] {
        let (blank, (cw, ch)) = frame("", dpi, None);
        for glyph in ["①", "⑳", "Ⓐ", "❶", "➓"] {
            let (pixels, _) = frame(glyph, dpi, None);
            let mut ink = false;
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    if pixel(&pixels, x, y) == pixel(&blank, x, y) {
                        continue;
                    }
                    ink = true;
                    // Include the edge pixel intersecting the fractional cell bound.
                    assert!(
                        x >= (ORIGIN.0 * dpi).floor() as u32
                            && x < ((ORIGIN.0 + cw) * dpi).ceil() as u32
                            && y >= (ORIGIN.1 * dpi).floor() as u32
                            && y < ((ORIGIN.1 + ch) * dpi).ceil() as u32,
                        "{glyph} at {dpi} DPI bleeds into pixel ({x}, {y})",
                    );
                }
            }
            assert!(ink, "{glyph} at {dpi} DPI must have visible ink");
        }
    }
}

#[test]
fn enclosed_character_followed_by_letter_renders_both_cleanly() {
    // Failing to restore the transform shrinks / shifts the adjacent A or cursor.
    for dpi in [1.0, 1.5, 2.0] {
        let (reference, (cw, ch)) = frame(" A", dpi, Some(2));
        let (actual, _) = frame("①A", dpi, Some(2));
        let first_whole_neighbor_pixel = ((ORIGIN.0 + cw) * dpi).ceil() as u32;
        for y in 0..((ORIGIN.1 + ch) * dpi).ceil() as u32 {
            for x in first_whole_neighbor_pixel..WIDTH {
                assert_eq!(
                    pixel(&actual, x, y),
                    pixel(&reference, x, y),
                    "neighbor / cursor changed at {dpi} DPI pixel ({x}, {y})"
                );
            }
        }
    }
}

#[test]
fn cursor_after_enclosed_character_does_not_erase_it() {
    // The old bug: the full-width fallback glyph bled into the cursor's cell
    // and the block cursor painted over that half. The glyph must leave the
    // cursor's cell blank, and the cursor must not change the glyph's cell.
    for dpi in [1.0, 1.5, 2.0] {
        let (blank, _) = frame("", dpi, None);
        let (without_cursor, (cw, ch)) = frame("①", dpi, None);
        let (with_cursor, _) = frame("①", dpi, Some(1));
        for y in (ORIGIN.1 * dpi).ceil() as u32..((ORIGIN.1 + ch) * dpi).floor() as u32 {
            for x in
                ((ORIGIN.0 + cw) * dpi).ceil() as u32..((ORIGIN.0 + 2.0 * cw) * dpi).floor() as u32
            {
                assert_eq!(
                    pixel(&without_cursor, x, y),
                    pixel(&blank, x, y),
                    "glyph ink under the cursor cell at {dpi} DPI pixel ({x}, {y})"
                );
            }
        }
        for y in (ORIGIN.1 * dpi).ceil() as u32..((ORIGIN.1 + ch) * dpi).floor() as u32 {
            for x in (ORIGIN.0 * dpi).ceil() as u32..((ORIGIN.0 + cw) * dpi).floor() as u32 {
                assert_eq!(
                    pixel(&with_cursor, x, y),
                    pixel(&without_cursor, x, y),
                    "cursor erased glyph at {dpi} DPI pixel ({x}, {y})"
                );
            }
        }
    }
}
