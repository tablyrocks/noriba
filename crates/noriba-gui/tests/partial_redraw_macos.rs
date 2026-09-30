#![cfg(target_os = "macos")]

//! v0.5.0-mac.5b — App-level partial-redraw guarantees (spec §5-2 G1 / G2).
//! `App::new_test_app` uses a headless `Window` (which records dirt) and a
//! `MetalBackend` on a detached `CAMetalLayer`; tests skip without Metal
//! unless `NORIBA_REQUIRE_METAL=1`.

use noriba_gui::app::App;
use noriba_gui::state::session_status::SessionStatus;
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
    // first: a reflowing resize would move a cursor parked on a
    // continuation cell and blur what this test pins.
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

// --- NOTIF-006: a hidden window still raises the completion toast + one Dock bounce ---

/// Queues a successful `sleep 6; echo done` finish (OSC 133 D after 6 s)
/// on a fresh fake session and returns nothing until the caller renders.
fn queue_long_command_finish(app: &mut App) {
    let tid = app.test_seed_fake_session_with_pending_bytes(b"");
    app.set_session_status_for_test(
        tid,
        SessionStatus::Running {
            command: Some("sleep 6; echo done".into()),
            start: Instant::now() - Duration::from_secs(6),
        },
    );
    app.push_shell_event_for_test(
        tid,
        ShellIntegrationEvent::CommandFinish { exit_code: Some(0) },
    );
}

/// Cmd+M: the window is minimized and the OS reports it not active.
#[test]
fn notif_minimized_window_raises_the_completion_toast_and_one_dock_bounce() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    app.set_window_minimized(true);
    app.set_window_active_for_test(false);
    assert!(app.is_window_hidden());
    queue_long_command_finish(&mut app);
    let presents = app.test_present_count();
    let flashes = app.flash_taskbar_call_count();
    for _ in 0..3 {
        app.render().expect("minimized render");
    }
    assert_eq!(app.test_present_count(), presents, "Phase B stays skipped");
    assert_eq!(app.state().completion_toasts.len(), 1, "one toast");
    assert_eq!(
        app.flash_taskbar_call_count(),
        flashes + 1,
        "exactly one Dock bounce request, not one per frame"
    );
}

/// Fully covered by another app: occluded, not the active window.
#[test]
fn notif_occluded_window_raises_the_completion_toast_and_one_dock_bounce() {
    let Some(mut app) = app_with_session() else {
        return;
    };
    app.set_window_occluded(true);
    app.set_window_active_for_test(false);
    assert!(app.is_window_hidden());
    queue_long_command_finish(&mut app);
    let presents = app.test_present_count();
    let flashes = app.flash_taskbar_call_count();
    for _ in 0..3 {
        app.render().expect("occluded render");
    }
    assert_eq!(app.test_present_count(), presents, "Phase B stays skipped");
    assert_eq!(app.state().completion_toasts.len(), 1, "one toast");
    assert_eq!(
        app.flash_taskbar_call_count(),
        flashes + 1,
        "exactly one Dock bounce request, not one per frame"
    );
}
