#![cfg(target_os = "macos")]

//! v0.4.16 QA automation (RENDER-015, the macOS half of RENDER-007): the
//! window's focus state reaches the grid painter, so an unfocused window
//! shows the block cursor hollow and a focused one filled. Drives
//! `App::set_window_focus`, renders full frames through the real Metal
//! pipeline and reads the presented drawable back. Run with
//! `NORIBA_REQUIRE_METAL=1` so a missing Metal device fails instead of
//! skipping. The Windows twin is `cursor_focus_render.rs`.

use noriba_gui::app::App;

struct Frame {
    width: u32,
    bgra: Vec<u8>,
}

impl Frame {
    fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.bgra[i],
            self.bgra[i + 1],
            self.bgra[i + 2],
            self.bgra[i + 3],
        ]
    }
}

/// A full frame of the app's current state, read back from the drawable.
fn render(app: &mut App) -> Frame {
    app.window().invalidate();
    app.render().expect("render");
    let (bgra, width, _height) = app.test_read_last_frame_bgra().expect("a presented frame");
    Frame { width, bgra }
}

/// Bounding box `(x0, y0, x1, y1)` (inclusive) of the pixels where `a` and
/// `b` differ, or `None` when they are identical.
fn diff_bbox(a: &Frame, b: &Frame) -> Option<(u32, u32, u32, u32)> {
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for (i, (pa, pb)) in a
        .bgra
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.bgra.as_chunks::<4>().0)
        .enumerate()
    {
        if pa != pb {
            let (x, y) = (i as u32 % a.width, i as u32 / a.width);
            bbox = Some(match bbox {
                None => (x, y, x, y),
                Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
            });
        }
    }
    bbox
}

/// An app whose main terminal shows `abc` with the cursor on the blank cell
/// after it. `hide_cursor` adds DECTCEM off, giving the no-cursor reference.
fn app_with_cursor(hide_cursor: bool) -> Option<App> {
    let mut app = match App::new_test_app() {
        Ok(app) => app,
        Err(e) => {
            noriba_render::metal::test_support::report_missing_metal(
                "cursor_focus_render_macos",
                &format!("{e:?}"),
            );
            return None;
        }
    };
    let text: &[u8] = if hide_cursor { b"abc\x1b[?25l" } else { b"abc" };
    app.test_seed_fake_session_with_pending_bytes(text);
    // First frame: lays the grid out to the window and pumps the bytes.
    app.render().expect("first render");
    Some(app)
}

#[test]
fn the_app_draws_a_filled_block_cursor_when_focused_and_a_hollow_one_when_not() {
    let Some(mut hidden_app) = app_with_cursor(true) else {
        return;
    };
    let hidden = render(&mut hidden_app);

    let Some(mut focused_app) = app_with_cursor(false) else {
        return;
    };
    focused_app.set_window_focus(true);
    let focused = render(&mut focused_app);

    let Some(mut unfocused_app) = app_with_cursor(false) else {
        return;
    };
    // The test app starts focused; the change must flip, not no-op.
    unfocused_app.set_window_focus(true);
    unfocused_app.set_window_focus(false);
    assert!(
        !unfocused_app.should_blink_tick(),
        "an unfocused window parks the blink"
    );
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
    assert_ne!(focused.pixel(cx, cy), hidden.pixel(cx, cy));

    // Unfocused: the same cell gets a 1 px outline only, so its centre
    // shows the cell background again while its border is stroked.
    let (ux0, uy0, ux1, uy1) = diff_bbox(&hidden, &unfocused).expect("a hollow cursor is drawn");
    // Metal rasterises the filled block's fractional bottom edge into one
    // more pixel row than the inset 1 px stroke, so allow 1 px per edge.
    let near = |a: u32, b: u32| a.abs_diff(b) <= 1;
    assert!(
        ux0 >= x0
            && uy0 >= y0
            && ux1 <= x1
            && uy1 <= y1
            && near(ux0, x0)
            && near(uy0, y0)
            && near(ux1, x1)
            && near(uy1, y1),
        "the hollow cursor covers the same cell: {:?} vs {:?}",
        (ux0, uy0, ux1, uy1),
        (x0, y0, x1, y1)
    );
    assert_eq!(
        unfocused.pixel(cx, cy),
        hidden.pixel(cx, cy),
        "hollow cursor: centre shows the cell background"
    );
    // The left stroke is the bbox's first column (1 px wide at scale 1.0).
    assert_ne!(
        unfocused.pixel(ux0, cy),
        hidden.pixel(ux0, cy),
        "hollow cursor: the left border is stroked"
    );

    // Focus is live: regaining focus fills the cursor again.
    unfocused_app.set_window_focus(true);
    assert!(unfocused_app.should_blink_tick(), "focus resumes the blink");
    let refocused = render(&mut unfocused_app);
    assert_eq!(refocused.pixel(cx, cy), focused.pixel(cx, cy));
}
