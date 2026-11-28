#![cfg(target_os = "macos")]

//! v0.5.0-mac.5b — App-level partial-redraw guarantees (spec §5-2 G1 / G2).
//! `App::new_test_app` uses a headless `Window` (which records dirt) and a
//! `MetalBackend` on a detached `CAMetalLayer`; tests skip without Metal
//! unless `NORIBA_REQUIRE_METAL=1`.

use noriba_gui::app::App;
use noriba_gui::state::session_status::{RunBy, SessionStatus};
use noriba_terminal::ShellIntegrationEvent;
use std::time::{Duration, Instant};

fn app_with_session() -> Option<App> {
    let mut app = match App::new_test_app() {
        Ok(app) => app,
        Err(e) => {
            noriba_render::metal::test_support::report_missing_metal(
                "partial_redraw_macos",
                &format!("{e:?}"),
            );
            return None;
        }
    };
    app.test_seed_fake_session_with_pending_bytes(b"hello");
    // First frame: full, establishes `last_tree` and the retained texture.
    app.render().expect("first render");
    Some(app)
}

#[test]
fn blink_only_render_is_partial_with_the_cursor_rect() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    let rect = app
        .test_blink_dirty_rect()
        .expect("cursor rect known after a frame");
    assert!(
        rect.width > 0.0 && rect.width < 40.0,
        "one cell + margin: {rect:?}"
    );
    let before = app.test_partial_frame_count();
    app.toggle_blink();
    app.invalidate_for_blink();
    app.render().expect("blink render");
    assert_eq!(app.test_partial_frame_count(), before + 1);
}

#[test]
fn blink_then_full_request_renders_full_frame() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    let before = app.test_partial_frame_count();
    app.toggle_blink();
    app.invalidate_for_blink();
    app.window().invalidate(); // e.g. PTY output in the same coalesce window
    app.render().expect("render");
    assert_eq!(app.test_partial_frame_count(), before, "must be full");
}

#[test]
fn unrequested_render_is_full() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    let before = app.test_partial_frame_count();
    app.render()
        .expect("render_now-style render with no recorded dirt");
    assert_eq!(app.test_partial_frame_count(), before);
}

#[test]
fn modal_widens_blink_to_the_body_rect() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    app.test_push_dummy_modal();
    assert_eq!(app.test_blink_dirty_rect(), None);
    app.test_pop_modal();
    assert!(app.test_blink_dirty_rect().is_some());
}

#[test]
fn cursor_cell_rect_covers_wide_glyph_from_continuation_cell() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    // Clear, print a wide glyph, then move the cursor back onto its
    // continuation cell (column 2, 1-based CUP col 2 = 0-based col 1).
    let (_tid, fake) = app.test_seed_fake_session();
    // Let the first frame resize the seeded 80x24 session to the layout
    // first, so no later reflowing resize touches what this test pins
    // (before #9 a reflow moved a cursor parked on a continuation cell).
    app.render().expect("resize render");
    fake.lock()
        .unwrap()
        .push_incoming("\x1b[2J\x1b[H日\x1b[1;2H".as_bytes());
    app.render().expect("render");
    let rect = app.test_blink_dirty_rect().expect("rect");
    let single = {
        fake.lock().unwrap().push_incoming(b"\x1b[5;5H");
        app.render().expect("render");
        app.test_blink_dirty_rect().expect("rect")
    };
    // Both rects carry the 2-DIP margin on each side (BLINK_DIRTY_MARGIN_DIP).
    let cell_w = single.width - 4.0;
    assert!(
        (rect.width - (2.0 * cell_w + 4.0)).abs() < 0.01,
        "wide cursor rect {rect:?} should span two cells (single {single:?})"
    );
    assert!(
        rect.x < single.x,
        "rect snaps to the leader cell at column 0"
    );
}

#[test]
fn occluded_renders_present_nothing_but_phase_a_runs() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    app.set_window_occluded(true);
    assert!(app.is_window_hidden());
    assert!(!app.should_blink_tick(), "blink parks while occluded");
    let (tid, fake) = app.test_seed_fake_session();
    let presents = app.test_present_count();
    fake.lock().unwrap().push_incoming(b"while hidden");
    for _ in 0..3 {
        app.render().expect("hidden render");
    }
    assert_eq!(
        app.test_present_count(),
        presents,
        "no present while occluded"
    );
    assert!(
        app.test_session_visible_text(tid).contains("while hidden"),
        "Phase A still pumps PTY output"
    );
}

#[test]
fn unocclude_forces_full_frame_with_new_output() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    app.set_window_occluded(true);
    // A blink-only request recorded while hidden must not survive as a
    // partial frame after the window becomes visible.
    app.invalidate_for_blink();
    app.render().expect("hidden render");
    let partial = app.test_partial_frame_count();
    let presents = app.test_present_count();
    app.set_window_occluded(false);
    app.render().expect("visible render");
    assert_eq!(app.test_present_count(), presents + 1);
    assert_eq!(
        app.test_partial_frame_count(),
        partial,
        "first visible frame is full"
    );
}

// --- Final-review fix wave: frames that must be full (force_full) ---

fn blink_render(app: &mut App) {
    app.toggle_blink();
    app.invalidate_for_blink();
    app.render().expect("blink render");
}

/// C1(a): a burst larger than one frame's pump budget must reach the
/// screen even when only blink ticks follow.
#[test]
fn pump_backlog_drains_through_full_frames() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    let (tid, fake) = app.test_seed_fake_session();
    app.render().expect("resize render");
    let mut burst = b"y\r\n".repeat(116 * 1024 / 3);
    burst.extend_from_slice(b"PROMPT$ ");
    fake.lock().unwrap().push_incoming(&burst);
    app.window().invalidate();
    app.render().expect("full render");
    assert!(
        !app.test_session_visible_text(tid).contains("PROMPT$ "),
        "the budget leaves a backlog after one frame"
    );
    let partial = app.test_partial_frame_count();
    blink_render(&mut app);
    assert!(app.test_session_visible_text(tid).contains("PROMPT$ "));
    assert_eq!(
        app.test_partial_frame_count(),
        partial,
        "a frame that fed PTY bytes is full"
    );
    for _ in 0..2 {
        blink_render(&mut app);
    }
}

/// C1(b): bytes pumped by a frame whose only dirt is a blink Partial.
#[test]
fn bytes_pumped_under_a_blink_request_force_a_full_frame() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    let (_tid, fake) = app.test_seed_fake_session();
    app.render().expect("resize render");
    let partial = app.test_partial_frame_count();
    app.toggle_blink();
    app.invalidate_for_blink();
    fake.lock().unwrap().push_incoming(b"late chunk");
    app.render().expect("render");
    assert_eq!(app.test_partial_frame_count(), partial, "must be full");
}

/// I1: the residual "exit 0 in Ns" label fades by time alone, so the
/// frame after one that drew it must repaint the header too.
#[test]
fn frame_after_a_status_label_is_full() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    let (_tid, fake) = app.test_seed_fake_session();
    app.render().expect("resize render");
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]133;C\x1b\\\x1b]133;D;0\x1b\\");
    app.render().expect("render with the label");
    let partial = app.test_partial_frame_count();
    blink_render(&mut app);
    assert_eq!(app.test_partial_frame_count(), partial, "must be full");
}

/// I2: the frame that ends the bell flash must clear the whole overlay.
#[test]
fn frame_that_ends_the_bell_flash_is_full() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    app.bell_flash = Some(noriba_gui::app::BellFlashAnim {
        start_time: std::time::Instant::now(),
        duration_ms: 50,
    });
    app.render().expect("flash render");
    std::thread::sleep(std::time::Duration::from_millis(80));
    let partial = app.test_partial_frame_count();
    blink_render(&mut app);
    assert!(app.bell_flash.is_none(), "flash ended");
    assert_eq!(app.test_partial_frame_count(), partial, "must be full");
}

/// I3: a frame that fails after taking a Full request must not let the
/// next blink frame go partial over the stale screen.
#[test]
fn failed_frame_forces_the_next_frame_full() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    let layer = app.test_metal_layer();
    let device = layer.device().expect("layer device");
    layer.setDevice(None);
    app.window().invalidate();
    assert!(app.render().is_err(), "no drawable without a device");
    layer.setDevice(Some(&device));
    let partial = app.test_partial_frame_count();
    blink_render(&mut app);
    assert_eq!(app.test_partial_frame_count(), partial, "must be full");
    // The successful full frame clears the sticky flag.
    blink_render(&mut app);
    assert_eq!(app.test_partial_frame_count(), partial + 1);
}

// --- NOTIF-006: a hidden window still posts the completion notification + one Dock bounce ---

/// Queues a successful `sleep 6; echo done` finish (OSC 133 D after 6 s)
/// on a fresh fake session and returns nothing until the caller renders.
fn queue_long_command_finish(app: &mut App) {
    let tid = app.test_seed_fake_session_with_pending_bytes(b"");
    app.set_session_status_for_test(
        tid,
        SessionStatus::Running {
            command: Some("sleep 6; echo done".into()),
            start: Instant::now() - Duration::from_secs(6),
            by: RunBy::Process,
        },
    );
    app.push_shell_event_for_test(
        tid,
        ShellIntegrationEvent::CommandFinish { exit_code: Some(0) },
    );
}

/// Cmd+M: the window is minimized and the OS reports it not active.
#[test]
fn notif_minimized_window_posts_the_completion_notification_and_one_dock_bounce() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    app.set_window_minimized(true);
    app.set_window_active_for_test(false);
    assert!(app.is_window_hidden());
    queue_long_command_finish(&mut app);
    let presents = app.test_present_count();
    let flashes = app.flash_taskbar_call_count();
    let _ = app.window().test_os_notify_commands();
    for _ in 0..3 {
        app.render().expect("minimized render");
    }
    assert_eq!(app.test_present_count(), presents, "Phase B stays skipped");
    let posts = app
        .window()
        .test_os_notify_commands()
        .into_iter()
        .filter(|c| matches!(c, noriba_gui::os_notify::OsNotifyCommand::Post { .. }))
        .count();
    assert_eq!(posts, 1, "one OS notification");
    assert_eq!(
        app.flash_taskbar_call_count(),
        flashes + 1,
        "exactly one Dock bounce request, not one per frame"
    );
}

/// Fully covered by another app: occluded, not the active window.
#[test]
fn notif_occluded_window_posts_the_completion_notification_and_one_dock_bounce() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    app.set_window_occluded(true);
    app.set_window_active_for_test(false);
    assert!(app.is_window_hidden());
    queue_long_command_finish(&mut app);
    let presents = app.test_present_count();
    let flashes = app.flash_taskbar_call_count();
    let _ = app.window().test_os_notify_commands();
    for _ in 0..3 {
        app.render().expect("occluded render");
    }
    assert_eq!(app.test_present_count(), presents, "Phase B stays skipped");
    let posts = app
        .window()
        .test_os_notify_commands()
        .into_iter()
        .filter(|c| matches!(c, noriba_gui::os_notify::OsNotifyCommand::Post { .. }))
        .count();
    assert_eq!(posts, 1, "one OS notification");
    assert_eq!(
        app.flash_taskbar_call_count(),
        flashes + 1,
        "exactly one Dock bounce request, not one per frame"
    );
}

// --- v0.4.16 QA automation: RENDER-002 / RENDER-003 / RENDER-006 ---

/// A router host that answers with fixed values and ignores cursor shapes.
#[derive(Default)]
struct QuietHost;

impl noriba_gui::app::InputHost for QuietHost {
    fn set_cursor(&mut self, _shape: noriba_gui::app::CursorShape) {}
    fn double_click_interval(&self) -> Duration {
        Duration::from_millis(500)
    }
    fn double_click_slop(&self) -> (i32, i32) {
        (4, 4)
    }
    fn live_modifiers(&self) -> u32 {
        0
    }
    fn arm_sync_watchdog(&mut self) {}
    fn cancel_sync_watchdog(&mut self) {}
}

/// The first physical pixel (scale 1.0, so DIP = px) whose hit test is a
/// sidebar row: a project header or a terminal list item.
fn sidebar_row_px(app: &App) -> (i32, i32) {
    use noriba_gui::widget_id::WidgetId;
    (0..600)
        .step_by(2)
        .flat_map(|y| (0..800).step_by(2).map(move |x| (x, y)))
        .find(|&(x, y)| {
            matches!(
                app.hit_test_at(x as f32, y as f32),
                Some(WidgetId::SidebarProject(_) | WidgetId::TerminalListItem(_))
            )
        })
        .expect("a sidebar row in the first frame")
}

/// Renders blink-only frames for as long as the hover fade runs and
/// asserts each is full; returns how many ran. A frame that starts while
/// the fade is active follows a frame that drew it, so it is full whether
/// or not its own `now` still falls inside the fade.
fn blink_frames_while_hover_fades_are_full(app: &mut App) -> u32 {
    let partial = app.test_partial_frame_count();
    let mut frames = 0;
    while app.animations_mut().is_active() {
        blink_render(app);
        frames += 1;
        assert_eq!(
            app.test_partial_frame_count(),
            partial,
            "blink frame {frames} during the hover fade must be full"
        );
    }
    frames
}

/// Once the fade has ended, at most one more full frame (the one after the
/// last frame that drew the fade) and then blink frames are partial again.
fn blink_goes_partial_again_after_the_fade(app: &mut App) {
    std::thread::sleep(Duration::from_millis(20));
    blink_render(app);
    let partial = app.test_partial_frame_count();
    blink_render(app);
    assert_eq!(
        app.test_partial_frame_count(),
        partial + 1,
        "blink frames go partial again once the hover fade is over"
    );
}

/// RENDER-002: hovering a sidebar row (through the router, as a real
/// mouse move) while the cursor blinks makes every frame full until the
/// hover fade ends, both fading in and fading out, so the wash never
/// leaves a half-drawn row behind a cursor-cell-only frame.
///
/// Real-time assumption: `App::render` reads `Instant::now()` and there is
/// no injected clock, so the 100 ms hover fade runs in wall-clock time.
/// The test needs at least one blink frame to start while the fade is
/// still active (the `> 0` asserts); that holds because a blink render
/// takes a few milliseconds, but a host stalled for over 100 ms between
/// the mouse move and the first blink frame would make it fail.
#[test]
fn hovering_a_sidebar_row_during_blink_keeps_frames_full_until_the_fade_ends() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    let mut router = noriba_gui::app::InputRouter::new();
    let mut host = QuietHost;
    // Baseline: with nothing animating, a blink frame is partial.
    let partial = app.test_partial_frame_count();
    blink_render(&mut app);
    assert_eq!(app.test_partial_frame_count(), partial + 1);

    let (x, y) = sidebar_row_px(&app);
    router.on_mouse_move(&mut app, &mut host, x, y, 0, 0);
    assert!(app.hover_widget().is_some(), "the row is hovered");
    assert!(app.animations_mut().is_active(), "the hover fade-in runs");
    let partial = app.test_partial_frame_count();
    app.render().expect("the move's full request");
    assert_eq!(app.test_partial_frame_count(), partial, "must be full");
    assert!(
        blink_frames_while_hover_fades_are_full(&mut app) > 0,
        "at least one blink frame ran inside the 100 ms fade-in"
    );
    blink_goes_partial_again_after_the_fade(&mut app);

    // Moving off the sidebar fades the wash out: the same rule applies.
    let (tx, ty) = app.test_cell_center_px(2, 2).expect("grid laid out");
    router.on_mouse_move(&mut app, &mut host, tx, ty, 0, 0);
    assert!(app.animations_mut().is_active(), "the hover fade-out runs");
    app.render().expect("the move's full request");
    assert!(
        blink_frames_while_hover_fades_are_full(&mut app) > 0,
        "at least one blink frame ran inside the 100 ms fade-out"
    );
    blink_goes_partial_again_after_the_fade(&mut app);
}

/// Bounding box `(x0, y0, x1, y1)` (inclusive, px) of the pixels where two
/// same-sized BGRA frames differ, or `None` when they are identical.
fn diff_bbox(a: &[u8], b: &[u8], width: u32) -> Option<(u32, u32, u32, u32)> {
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for (i, (pa, pb)) in a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .enumerate()
    {
        if pa != pb {
            let (x, y) = (i as u32 % width, i as u32 / width);
            bbox = Some(match bbox {
                None => (x, y, x, y),
                Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
            });
        }
    }
    bbox
}

fn last_frame(app: &App) -> (Vec<u8>, u32) {
    let (bgra, w, _h) = app.test_read_last_frame_bgra().expect("a presented frame");
    (bgra, w)
}

/// Renders a full frame of the current state and reads it back.
fn full_frame(app: &mut App) -> (Vec<u8>, u32) {
    app.window().invalidate();
    let partial = app.test_partial_frame_count();
    app.render().expect("full render");
    assert_eq!(app.test_partial_frame_count(), partial, "reference is full");
    last_frame(app)
}

/// Toggles the blink twice (the cursor disappears once and reappears once,
/// in whichever order the phase starts) and asserts for each toggle: the
/// blink frame is partial, it is pixel-identical to a full frame of the
/// same state (no trail / ghost), and every pixel the painter changed for
/// the cursor lies inside the blink dirty rect. Scale 1.0, so DIP = px.
/// Returns the drawn cursor bbox and the blink dirty rect.
fn blink_toggles_match_full_frames(
    app: &mut App,
    label: &str,
) -> ((u32, u32, u32, u32), noriba_gallery::primitives::Rect) {
    let mut previous = full_frame(app);
    let rect = app.test_blink_dirty_rect().expect("cursor rect");
    let mut cursor_bbox = None;
    for toggle in 0..2 {
        let partial = app.test_partial_frame_count();
        blink_render(app);
        assert_eq!(
            app.test_partial_frame_count(),
            partial + 1,
            "{label} toggle {toggle}: the blink frame is partial"
        );
        let partial_frame = last_frame(app);
        let full = full_frame(app);
        assert!(
            partial_frame.0 == full.0,
            "{label} toggle {toggle}: the partial frame differs from a full frame \
             (trail) at {:?}",
            diff_bbox(&partial_frame.0, &full.0, full.1)
        );
        let bbox = diff_bbox(&previous.0, &full.0, full.1).expect("the cursor blinked");
        let (x0, y0, x1, y1) = bbox;
        assert!(
            x0 as f32 >= rect.x
                && y0 as f32 >= rect.y
                && (x1 + 1) as f32 <= rect.x + rect.width
                && (y1 + 1) as f32 <= rect.y + rect.height,
            "{label}: the drawn cursor {bbox:?} lies inside the blink rect {rect:?}"
        );
        if let Some(first) = cursor_bbox {
            assert_eq!(first, bbox, "{label}: both phases touch the same pixels");
        }
        cursor_bbox = Some(bbox);
        previous = full;
    }
    (cursor_bbox.expect("two toggles ran"), rect)
}

/// RENDER-003: a live resize while the cursor blinks keeps the blink
/// alive and leaves no ghost. The blink thread predicate stays true, the
/// first blink frame after the resize is full (nothing to start from at
/// the new size), and later blink frames are partial again at the cursor
/// cell of the new layout: they match full frames pixel for pixel.
#[test]
fn blink_continues_after_a_resize_with_the_new_cursor_rect() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    assert!(app.should_blink_tick(), "blinking before the resize");
    let before = app.test_blink_dirty_rect().expect("rect before");

    app.resize(1111, 777);
    assert!(app.should_blink_tick(), "a resize never parks the blink");
    let presents = app.test_present_count();
    let partial = app.test_partial_frame_count();
    blink_render(&mut app);
    assert_eq!(app.test_present_count(), presents + 1, "the blink renders");
    assert_eq!(
        app.test_partial_frame_count(),
        partial,
        "the first frame after a resize is full"
    );
    assert_ne!(
        app.test_blink_dirty_rect(),
        Some(before),
        "the cursor cell moved with the new layout"
    );
    blink_toggles_match_full_frames(&mut app, "after resize");
    assert!(app.should_blink_tick(), "still blinking after the resize");
}

/// `BLINK_DIRTY_MARGIN_DIP` of `app/blink_rect.rs`, used to recover the
/// cursor cell from the blink dirty rect.
const BLINK_MARGIN: f32 = 2.0;

/// RENDER-006: with the Bar / Underscore cursor chosen in Terminal
/// Settings, each blink frame is partial, the dirty rect contains every
/// pixel the painter drew for the cursor, and the partial frame is
/// pixel-identical to a full frame of the same state (no trail).
fn edge_cursor_blinks_without_trails(style: noriba_config::SerdeCursorStyle) {
    let Some(mut app) = app_with_session() else {
        return;
    };
    let mut terminal = app.settings.terminal.clone();
    terminal.cursor.style = style;
    terminal.cursor.blinking = true;
    app.confirm_terminal_settings(terminal, false);
    app.render().expect("settings render");
    let (bbox, rect) = blink_toggles_match_full_frames(&mut app, &format!("{style:?}"));
    let (w, h) = (bbox.2 - bbox.0 + 1, bbox.3 - bbox.1 + 1);
    // The dirty rect is the cursor cell plus a 2 DIP margin on each side.
    let cell_w = rect.width - 2.0 * BLINK_MARGIN;
    let cell_h = rect.height - 2.0 * BLINK_MARGIN;
    match style {
        // A Bar is a thin vertical line: far narrower than the cell, as tall as it.
        noriba_config::SerdeCursorStyle::Bar => assert!(
            (w as f32) <= 2.0 && (w as f32) * 3.0 <= cell_w && (h as f32) >= cell_h * 0.5,
            "Bar cursor must be a narrow vertical line, got {w}x{h} px in a {cell_w}x{cell_h} cell"
        ),
        // An Underscore is a thin horizontal line: far shorter than the cell, as wide as it.
        noriba_config::SerdeCursorStyle::Underscore => assert!(
            (h as f32) <= 3.0 && (h as f32) * 3.0 <= cell_h && (w as f32) >= cell_w * 0.5,
            "Underscore cursor must be a short horizontal line, got {w}x{h} px in a {cell_w}x{cell_h} cell"
        ),
        other => panic!("unexpected style {other:?}"),
    }
}

#[test]
fn bar_cursor_blink_frames_are_partial_and_leave_no_trail() {
    edge_cursor_blinks_without_trails(noriba_config::SerdeCursorStyle::Bar);
}

#[test]
fn underscore_cursor_blink_frames_are_partial_and_leave_no_trail() {
    edge_cursor_blinks_without_trails(noriba_config::SerdeCursorStyle::Underscore);
}

/// v0.5.17: the reply panel's field lives outside the terminal's cursor
/// cell and body rect, so neither a field edit nor the caret's blink tick may
/// be drawn as a partial frame. NOT executed on the Windows host that wrote it.
#[test]
fn a_remote_input_field_change_is_never_a_partial_frame() {
    use noriba_gui::app::InputRouter;
    use noriba_gui::shortcut::ShortcutScheme;

    let mut app = match App::new_test_app() {
        Ok(app) => app,
        Err(e) => {
            noriba_render::metal::test_support::report_missing_metal(
                "partial_redraw_macos",
                &format!("{e:?}"),
            );
            return;
        }
    };
    let pid = app.state().active_project.expect("seeded project");
    let rid = app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    app.render().expect("first render");
    app.test_open_remote_input(rid);
    assert!(app.state().remote_input.is_some(), "panel opened");
    app.render().expect("render with the panel");

    // A typed character.
    let before = app.test_partial_frame_count();
    app.test_type_into_remote_input("a");
    app.render().expect("render after typing");
    assert_eq!(app.test_partial_frame_count(), before, "typing: full frame");

    // The caret's blink tick (after the typing hold ran out).
    std::thread::sleep(Duration::from_millis(450));
    let mut router = InputRouter::with_scheme(ShortcutScheme::Mac);
    let phase = app.blink_visible();
    router.on_blink_tick(&mut app);
    assert_ne!(app.blink_visible(), phase, "the tick flipped the phase");
    app.render().expect("render after the tick");
    assert_eq!(app.test_partial_frame_count(), before, "blink: full frame");
}
