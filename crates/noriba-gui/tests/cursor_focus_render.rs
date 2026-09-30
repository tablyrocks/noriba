#![cfg(target_os = "windows")]

//! v0.4.16 QA automation (RENDER-007, Windows half): the window's focus
//! state reaches the grid painter, so an unfocused window shows the block
//! cursor hollow and a focused one filled. Drives `App::set_window_focus`
//! and renders offscreen through the real scene pipeline; the painter-level
//! geometry is covered in `noriba-render` (`recording_tests`).

use std::time::Instant;

use noriba_gui::app::App;
use noriba_render::snapshot::Image;

const W: u32 = 1280;
const H: u32 = 800;

fn render(app: &mut App) -> Image {
    let (bgra, _) = app
        .test_render_offscreen(W, H, 1.0, Instant::now(), None)
        .expect("offscreen render");
    Image {
        width: W,
        height: H,
        bgra,
    }
}

fn pixel(img: &Image, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.bgra[i],
        img.bgra[i + 1],
        img.bgra[i + 2],
        img.bgra[i + 3],
    ]
}

/// Bounding box `(x0, y0, x1, y1)` (inclusive) of the pixels where `a` and
/// `b` differ, or `None` when they are identical.
fn diff_bbox(a: &Image, b: &Image) -> Option<(u32, u32, u32, u32)> {
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for y in 0..a.height {
        for x in 0..a.width {
            if pixel(a, x, y) != pixel(b, x, y) {
                bbox = Some(match bbox {
                    None => (x, y, x, y),
                    Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                });
            }
        }
    }
    bbox
}

/// An app whose main terminal shows `abc` with the cursor on the blank cell
/// after it. `hide_cursor` adds DECTCEM off, giving the no-cursor reference.
fn app_with_cursor(hide_cursor: bool) -> App {
    let mut app = App::new_test_app().expect("test app");
    let text: &[u8] = if hide_cursor { b"abc\x1b[?25l" } else { b"abc" };
    app.test_seed_fake_session_with_pending_bytes(text);
    app.test_pump_all_sessions();
    app
}

#[test]
fn the_app_draws_a_filled_block_cursor_when_focused_and_a_hollow_one_when_not() {
    let hidden = render(&mut app_with_cursor(true));

    let mut focused_app = app_with_cursor(false);
    focused_app.set_window_focus(true);
    let focused = render(&mut focused_app);

    let mut unfocused_app = app_with_cursor(false);
    unfocused_app.set_window_focus(false);
    let unfocused = render(&mut unfocused_app);

    // The filled cursor is exactly the region that differs from the
    // no-cursor render.
    let (x0, y0, x1, y1) = diff_bbox(&hidden, &focused).expect("a focused cursor is drawn");
    assert!(
        x1 - x0 < 40 && y1 - y0 < 60,
        "the cursor is one cell, not a larger region: {:?}",
        (x0, y0, x1, y1)
    );
    let (cx, cy) = ((x0 + x1) / 2, (y0 + y1) / 2);
    assert_ne!(pixel(&focused, cx, cy), pixel(&hidden, cx, cy));

    // Unfocused: the same cell gets a 1 px outline only, so its centre
    // shows the cell background again while its border is stroked.
    let (ux0, uy0, ux1, uy1) = diff_bbox(&hidden, &unfocused).expect("a hollow cursor is drawn");
    assert_eq!(
        (ux0, uy0, ux1, uy1),
        (x0, y0, x1, y1),
        "the hollow cursor covers the same cell"
    );
    assert_eq!(
        pixel(&unfocused, cx, cy),
        pixel(&hidden, cx, cy),
        "hollow cursor: centre shows the cell background"
    );
    assert_ne!(pixel(&unfocused, ux0 + 1, cy), pixel(&hidden, ux0 + 1, cy));

    // Focus is live: regaining focus fills the cursor again.
    unfocused_app.set_window_focus(true);
    let refocused = render(&mut unfocused_app);
    assert_eq!(pixel(&refocused, cx, cy), pixel(&focused, cx, cy));
}
