//! v0.4.22 (RENDER-021): the Metal twin of `enclosed_char_render.rs` - on a
//! real Metal device with CoreText font fallback, an ambiguous enclosed
//! character (①, ⑳, Ⓐ, ❶, ➓) stays inside its single cell, leaves the next
//! cell and the cursor untouched, and is not erased by a cursor after it.
//! Run with `NORIBA_REQUIRE_METAL=1` on a Mac so a missing device fails
//! instead of skipping.
#![cfg(target_os = "macos")]

use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::GridPainter;
use noriba_render::metal::test_support::Offscreen;
use noriba_terminal::{CursorStyle, Terminal};

const WIDTH: usize = 400;
const HEIGHT: usize = 120;
const ORIGIN: (f32, f32) = (20.0, 10.0);
/// Logical scales: a non-Retina display and the usual Retina one.
const SCALES: [f32; 2] = [1.0, 2.0];

/// Renders `text` (and an optional block cursor) at `scale`; returns the
/// BGRA read-back and the cell size in DIPs, or `None` without a device.
fn frame(test: &str, text: &str, scale: f32, cursor: Option<u16>) -> Option<(Vec<u8>, (f32, f32))> {
    let off = Offscreen::new(test, WIDTH, HEIGHT)?;
    let mut painter = GridPainter::new(
        off.font_loader.as_ref(),
        &FontConfig::default(),
        &ThemeConfig::default(),
        scale,
    )
    .expect("GridPainter::new");
    let mut term = Terminal::new(20, 2);
    term.feed(text.as_bytes());
    let rows: Vec<_> = (0..term.viewport_rows())
        .map(|r| term.visible_row(r).expect("visible_row"))
        .collect();
    let metrics = painter.cell_size();
    let pixels = off.render(scale, |canvas| {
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
    Some((pixels, metrics))
}

fn pixel(buf: &[u8], x: usize, y: usize) -> &[u8] {
    let start = (y * WIDTH + x) * 4;
    &buf[start..start + 4]
}

#[test]
fn enclosed_character_fits_in_single_cell_without_bleeding() {
    // Removing the compression must expose ink outside the first cell.
    let test = "metal_enclosed_fits_in_single_cell";
    for scale in SCALES {
        let Some((blank, (cw, ch))) = frame(test, "", scale, None) else {
            return;
        };
        for glyph in ["①", "⑳", "Ⓐ", "❶", "➓"] {
            let (pixels, _) = frame(test, glyph, scale, None).expect("device");
            let mut ink = false;
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    if pixel(&pixels, x, y) == pixel(&blank, x, y) {
                        continue;
                    }
                    ink = true;
                    // Include the edge pixel intersecting the fractional cell bound.
                    assert!(
                        x >= (ORIGIN.0 * scale).floor() as usize
                            && x < ((ORIGIN.0 + cw) * scale).ceil() as usize
                            && y >= (ORIGIN.1 * scale).floor() as usize
                            && y < ((ORIGIN.1 + ch) * scale).ceil() as usize,
                        "{glyph} at scale {scale} bleeds into pixel ({x}, {y})",
                    );
                }
            }
            assert!(ink, "{glyph} at scale {scale} must have visible ink");
        }
    }
}

#[test]
fn enclosed_character_followed_by_letter_renders_both_cleanly() {
    // Failing to restore the transform shrinks / shifts the adjacent A or cursor.
    let test = "metal_enclosed_followed_by_letter";
    for scale in SCALES {
        let Some((reference, (cw, ch))) = frame(test, " A", scale, Some(2)) else {
            return;
        };
        let (actual, _) = frame(test, "①A", scale, Some(2)).expect("device");
        let first_whole_neighbor_pixel = ((ORIGIN.0 + cw) * scale).ceil() as usize;
        for y in 0..((ORIGIN.1 + ch) * scale).ceil() as usize {
            for x in first_whole_neighbor_pixel..WIDTH {
                assert_eq!(
                    pixel(&actual, x, y),
                    pixel(&reference, x, y),
                    "neighbor / cursor changed at scale {scale} pixel ({x}, {y})"
                );
            }
        }
    }
}

#[test]
fn cursor_after_enclosed_character_does_not_erase_it() {
    // The glyph must leave the cursor's cell blank, and the cursor must not
    // change the glyph's cell.
    let test = "metal_enclosed_cursor_after";
    for scale in SCALES {
        let Some((blank, _)) = frame(test, "", scale, None) else {
            return;
        };
        let (without_cursor, (cw, ch)) = frame(test, "①", scale, None).expect("device");
        let (with_cursor, _) = frame(test, "①", scale, Some(1)).expect("device");
        let rows = (ORIGIN.1 * scale).ceil() as usize..((ORIGIN.1 + ch) * scale).floor() as usize;
        for y in rows.clone() {
            for x in ((ORIGIN.0 + cw) * scale).ceil() as usize
                ..((ORIGIN.0 + 2.0 * cw) * scale).floor() as usize
            {
                assert_eq!(
                    pixel(&without_cursor, x, y),
                    pixel(&blank, x, y),
                    "glyph ink under the cursor cell at scale {scale} pixel ({x}, {y})"
                );
            }
        }
        for y in rows {
            for x in (ORIGIN.0 * scale).ceil() as usize..((ORIGIN.0 + cw) * scale).floor() as usize
            {
                assert_eq!(
                    pixel(&with_cursor, x, y),
                    pixel(&without_cursor, x, y),
                    "cursor erased glyph at scale {scale} pixel ({x}, {y})"
                );
            }
        }
    }
}

/// Per ink row of `glyph`'s cell: the midpoint of the leftmost and rightmost
/// ink pixel, relative to the cell's left edge, in physical pixels.
fn row_midpoints(test: &str, glyph: &str, scale: f32) -> Option<Vec<f32>> {
    let (blank, (cw, ch)) = frame(test, "", scale, None)?;
    let (pixels, _) = frame(test, glyph, scale, None).expect("device");
    let x0 = (ORIGIN.0 * scale).floor() as usize;
    let x1 = ((ORIGIN.0 + cw) * scale).ceil() as usize;
    let y0 = (ORIGIN.1 * scale).floor() as usize;
    let y1 = ((ORIGIN.1 + ch) * scale).ceil() as usize;
    let inked = |x: usize, y: usize| {
        let (a, b) = (pixel(&pixels, x, y), pixel(&blank, x, y));
        (0..3)
            .map(|i| (a[i] as i32 - b[i] as i32).abs())
            .sum::<i32>()
            > 96
    };
    let mids = (y0..y1)
        .filter_map(|y| {
            let xs: Vec<usize> = (x0..x1).filter(|&x| inked(x, y)).collect();
            Some((xs.first()? + xs.last()?) as f32 / 2.0 - x0 as f32)
        })
        .collect();
    Some(mids)
}

/// Metal rasterizes a run into a texture of its bounds, so without the
/// compression a full-width fallback glyph does not bleed: it is cut at the
/// cell edge, which the bleed test above cannot see. The outer ring of these
/// glyphs is symmetric, so a whole glyph has the same left / right midpoint
/// on every ink row, while a cut one has its right side pinned to the cell
/// edge (measured on M1 Pro / Menlo: whole <= 0.5 px, cut 4.0..8.5 px for
/// ① ⑳ Ⓐ and 1.0..3.0 px for ❶ ➓).
#[test]
fn enclosed_character_is_drawn_whole_not_cut_at_the_cell_edge() {
    let test = "metal_enclosed_drawn_whole";
    for scale in SCALES {
        let max_spread = if scale >= 2.0 { 1.5 } else { 1.0 };
        for glyph in ["①", "⑳", "Ⓐ", "❶", "➓"] {
            let Some(mids) = row_midpoints(test, glyph, scale) else {
                return;
            };
            assert!(!mids.is_empty(), "{glyph} at scale {scale} has no ink");
            let min = mids.iter().copied().fold(f32::MAX, f32::min);
            let max = mids.iter().copied().fold(f32::MIN, f32::max);
            assert!(
                max - min <= max_spread,
                "{glyph} at scale {scale}: row midpoints spread {min}..{max} px, \
                 so the glyph is cut or distorted"
            );
        }
    }
}
