#![cfg(target_os = "windows")]

//! v0.4.16 QA automation (RENDER-014): Windows keeps the full-area redraw
//! model on blink. `Window::supports_partial_redraw()` is false, so a blink
//! invalidate is a whole-client `InvalidateRect`; `App::render` then brackets
//! the scene with the OS update rect as a D2D clip. These tests check the two
//! halves that are observable on a hidden test window: the model flag, and
//! that a frame drawn through an update-rect clip is pixel-identical to the
//! full frame inside that rect, for the blinking cursor and for a hovered
//! sidebar row (no gaps, no stale pieces).
//!
//! What a hidden test window cannot show is the invalidated region itself
//! (an invisible window keeps no update region), so "the blink invalidate
//! covers the whole client area" rests on `invalidate_for_blink`'s
//! early-return for `!supports_partial_redraw()` plus the flag assertion.

use std::time::{Duration, Instant};

use noriba_gallery::primitives::Rect;
use noriba_gui::app::App;
use noriba_gui::widget_id::WidgetId;
use noriba_render::snapshot::Image;

const W: u32 = 1280;
const H: u32 = 800;
const SAMPLE: &[u8] = b"\x1b[32m$ cargo test\x1b[0m\r\nok\r\nsecond line";

fn render(app: &mut App, now: Instant, clip: Option<Rect>) -> Image {
    let (bgra, _) = app
        .test_render_offscreen(W, H, 1.0, now, clip)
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

/// Number of pixels of `rect` where the two images differ.
fn differing_inside(a: &Image, b: &Image, rect: Rect) -> usize {
    let (x0, y0) = (rect.x as u32, rect.y as u32);
    let (x1, y1) = ((rect.x + rect.width) as u32, (rect.y + rect.height) as u32);
    let mut n = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            if pixel(a, x, y) != pixel(b, x, y) {
                n += 1;
            }
        }
    }
    n
}

/// Number of distinct colours inside `rect` (a blank rect would make the
/// comparison vacuous).
fn distinct_colours(img: &Image, rect: Rect) -> usize {
    let mut seen = std::collections::HashSet::new();
    for y in rect.y as u32..(rect.y + rect.height) as u32 {
        for x in rect.x as u32..(rect.x + rect.width) as u32 {
            seen.insert(pixel(img, x, y));
        }
    }
    seen.len()
}

fn app_with_output() -> App {
    let mut app = App::new_test_app().expect("test app");
    app.test_seed_fake_session_with_pending_bytes(b"second\r\n");
    app.test_seed_fake_session_with_pending_bytes(SAMPLE);
    app.test_pump_all_sessions();
    app
}

/// The body region of the 1280x800 layout holding the terminal text and the
/// cursor (right of the sidebar, below the header).
const BODY_CLIP: Rect = Rect {
    x: 330.0,
    y: 150.0,
    width: 500.0,
    height: 200.0,
};
/// The sidebar's project list at the top left.
const SIDEBAR_CLIP: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 300.0,
    height: 240.0,
};

#[test]
fn windows_does_not_use_the_partial_redraw_model() {
    let app = App::new_test_app().expect("test app");
    assert!(!app.window().supports_partial_redraw());
}

#[test]
fn a_windows_blink_tick_invalidates_the_whole_client_never_a_sub_rect() {
    let mut app = app_with_output();
    let _ = app.render(); // lays out a tree so a blink rect would exist
    let before = app.window().test_invalidation_counts();
    app.invalidate_for_blink();
    app.invalidate_for_blink();
    let after = app.window().test_invalidation_counts();
    assert_eq!(
        after.0 - before.0,
        2,
        "each blink tick is a full invalidate"
    );
    assert_eq!(after.1, before.1, "no body-rect invalidate on Windows");
}

#[test]
fn a_clipped_blink_frame_matches_the_full_frame_inside_the_clip() {
    let mut app = app_with_output();
    let now = Instant::now();
    let full = render(&mut app, now, None);
    let clipped = render(&mut app, now, Some(BODY_CLIP));
    assert!(
        distinct_colours(&full, BODY_CLIP) > 2,
        "the clip holds terminal content"
    );
    assert_eq!(
        differing_inside(&full, &clipped, BODY_CLIP),
        0,
        "the clipped frame has no gap inside the clip"
    );
}

#[test]
fn a_clipped_frame_with_a_hovered_sidebar_row_matches_the_full_frame() {
    let mut app = app_with_output();
    let project = app.state().active_project.expect("active project");
    app.on_hover_change(None, Some(WidgetId::SidebarProject(project)));
    // Well after the fade-in started, so the wash is fully in; one `now`
    // shared by both renders keeps them deterministic.
    let now = Instant::now() + Duration::from_secs(2);
    let full = render(&mut app, now, None);
    let clipped = render(&mut app, now, Some(SIDEBAR_CLIP));

    // The hover wash really is on screen: it differs from the un-hovered
    // sidebar.
    let mut plain = app_with_output();
    let unhovered = render(&mut plain, now, None);
    assert!(
        differing_inside(&full, &unhovered, SIDEBAR_CLIP) > 0,
        "the hovered row is drawn differently"
    );
    assert_eq!(
        differing_inside(&full, &clipped, SIDEBAR_CLIP),
        0,
        "the clipped frame has no gap around the hovered row"
    );
}
