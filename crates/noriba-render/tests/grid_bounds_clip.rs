//! Pixel regression proving that drawing glyphs at the grid boundary (such
//! as box-drawing `─` or characters at column `cols - 1`) does not bleed
//! any pixels past the grid boundary.
#![cfg(target_os = "windows")]

mod common;

use common::{offscreen, pixel_at, render};
use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::{GridPainter, RenderBackend};
use noriba_terminal::Terminal;

const WIDTH: u32 = 300;
const HEIGHT: u32 = 150;
const DPI: f32 = 1.0;
const ORIGIN: (f32, f32) = (20.0, 20.0);

#[test]
fn box_drawing_at_grid_boundary_does_not_bleed_past_bounds() {
    let mut backend = offscreen(WIDTH, HEIGHT, DPI);
    let mut painter = GridPainter::new(
        &*backend.font_loader(),
        &FontConfig::default(),
        &ThemeConfig::default(),
        DPI,
    )
    .expect("GridPainter::new");

    let cols = 4;
    let lines = 2;
    let mut term = Terminal::new(cols, lines);
    term.feed("────\r\n────".as_bytes());

    let rows: Vec<_> = (0..term.viewport_rows())
        .map(|r| term.visible_row(r).expect("visible_row"))
        .collect();

    let (cw, ch) = painter.cell_size();
    let bg_color = painter.background();
    let expected_bg = (
        (bg_color.r * 255.0).round() as u8,
        (bg_color.g * 255.0).round() as u8,
        (bg_color.b * 255.0).round() as u8,
    );

    let pixels = render(&mut backend, DPI, bg_color, |canvas| {
        painter.paint(
            canvas,
            ORIGIN,
            &rows,
            cols,
            lines,
            None,
            true,
            &[],
            None,
            &[],
        );
    });

    let grid_left = (ORIGIN.0 * DPI).floor() as u32;
    let grid_top = (ORIGIN.1 * DPI).floor() as u32;
    let grid_right = (ORIGIN.0 + cols as f32 * cw) * DPI;
    let grid_bottom = (ORIGIN.1 + lines as f32 * ch) * DPI;

    let right_boundary = grid_right.ceil() as u32;
    let bottom_boundary = grid_bottom.ceil() as u32;

    // 1. Verify ink is present inside the grid (different from blank background).
    let mut found_ink = false;
    for y in grid_top..bottom_boundary.min(HEIGHT) {
        for x in grid_left..right_boundary.min(WIDTH) {
            let p = pixel_at(&pixels, WIDTH, x, y);
            if p != expected_bg {
                found_ink = true;
                break;
            }
        }
        if found_ink {
            break;
        }
    }
    assert!(found_ink, "expected ink inside the grid bounds");

    // 2. Verify that for every pixel outside the grid boundary, it matches expected_bg exactly.
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let is_outside =
                x < grid_left || x >= right_boundary || y < grid_top || y >= bottom_boundary;
            if is_outside {
                let p = pixel_at(&pixels, WIDTH, x, y);
                assert_eq!(
                    p, expected_bg,
                    "bleed detected outside grid bounds at ({x}, {y}): got {p:?}, expected {expected_bg:?}"
                );
            }
        }
    }
}
