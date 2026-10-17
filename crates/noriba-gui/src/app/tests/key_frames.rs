//! v0.5.10 (spec §4 C): a key that only went to the shell does not paint
//! at once; the frame comes from the echo's wake or the `ECHO_FALLBACK`
//! deadline. Keys that change noriba's own view still paint at once.
//!
//! The "no invalidate" half is observable only on Windows test windows
//! (`test_invalidation_counts`); a macOS headless window records every
//! deadline request as dirt at once. The armed deadline is checked on
//! every OS.

use std::time::Instant;

use crate::app::{App, CursorShape, ECHO_FALLBACK, InputHost, InputRouter};
use crate::shortcut::ShortcutScheme;
use crate::state::ids::TerminalId;
use crate::window::{MOD_CTRL, MOD_SHIFT};

struct QuietHost;

impl InputHost for QuietHost {
    fn set_cursor(&mut self, _shape: CursorShape) {}
    fn double_click_interval(&self) -> std::time::Duration {
        std::time::Duration::from_millis(500)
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

type FakeHandle = std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>;

fn typing_app() -> (App, InputRouter, TerminalId, FakeHandle) {
    let mut app = App::new_test_app().unwrap();
    let (tid, fake) = app.test_seed_fake_session();
    let r = InputRouter::with_scheme(ShortcutScheme::Windows);
    (app, r, tid, fake)
}

/// Full-window invalidations so far (Windows test windows count them).
#[cfg(target_os = "windows")]
fn invalidations(app: &App) -> Option<u32> {
    Some(app.window().test_invalidation_counts().0)
}

#[cfg(not(target_os = "windows"))]
fn invalidations(_app: &App) -> Option<u32> {
    None
}

/// Assert that `act` invalidated the window (Windows) and armed no echo
/// deadline (every OS).
fn assert_paints_now(app: &mut App, what: &str, act: impl FnOnce(&mut App)) {
    let before = invalidations(app);
    act(app);
    if let (Some(b), Some(a)) = (before, invalidations(app)) {
        assert!(a > b, "{what}: paints at once");
    }
    assert_eq!(
        app.frame_deadlines.earliest(),
        None,
        "{what}: no echo deadline"
    );
}

/// Scrollback long enough to scroll back into.
fn fill_scrollback(app: &mut App, fake: &FakeHandle) {
    let mut lines = Vec::new();
    for i in 0..60 {
        lines.extend_from_slice(format!("line {i}\r\n").as_bytes());
    }
    fake.lock().unwrap().push_incoming(&lines);
    app.test_pump_all_sessions();
}

#[test]
fn a_pty_only_key_arms_the_echo_deadline_and_does_not_invalidate() {
    let (mut app, mut r, _tid, fake) = typing_app();
    let before = invalidations(&app);
    let t0 = Instant::now();
    r.on_scalar(&mut app, 'a');
    assert_eq!(fake.lock().unwrap().outgoing(), b"a");
    if let (Some(b), Some(a)) = (before, invalidations(&app)) {
        assert_eq!(a, b, "the key waits for the echo instead of painting");
    }
    let at = app
        .frame_deadlines
        .earliest()
        .expect("an echo fallback deadline is armed");
    assert!(at >= t0 + ECHO_FALLBACK && at <= Instant::now() + ECHO_FALLBACK);
}

#[test]
fn every_pty_key_path_waits_for_the_echo() {
    let (mut app, mut r, _tid, fake) = typing_app();
    let mut host = QuietHost;
    let before = invalidations(&app);
    // Enter (WM_KEYDOWN path), Alt+Backspace (syskey path), Alt+x (Meta
    // scalar) and Option+Left (word motion).
    let _ = r.route_key(&mut app, &mut host, 0x0D, 0, false, 1);
    let _ = r.route_key(&mut app, &mut host, 0x08, crate::window::MOD_ALT, true, 1);
    r.on_meta_scalar(&mut app, 'x');
    let _ = r.route_word_motion(&mut app, &mut host, 0x25, crate::window::MOD_ALT);
    assert_eq!(fake.lock().unwrap().outgoing(), b"\r\x1b\x7f\x1bx\x1bb");
    if let (Some(b), Some(a)) = (before, invalidations(&app)) {
        assert_eq!(a, b, "no PTY-only key paints at once");
    }
    assert!(app.frame_deadlines.earliest().is_some());
}

#[test]
fn typing_while_scrolled_back_paints_now() {
    let (mut app, mut r, tid, fake) = typing_app();
    fill_scrollback(&mut app, &fake);
    assert!(app.sessions.get_mut(&tid).unwrap().scroll_by(3));
    assert_paints_now(&mut app, "snap to live", |app| r.on_scalar(app, 'a'));
    assert!(!app.sessions[&tid].is_scrolled());
}

#[test]
fn typing_over_a_selection_paints_now() {
    let (mut app, mut r, tid, fake) = typing_app();
    fill_scrollback(&mut app, &fake);
    let s = app.sessions.get_mut(&tid).unwrap();
    s.begin_selection(0, 0, noriba_terminal::SelectionMode::Character);
    s.update_selection(0, 3);
    assert_paints_now(&mut app, "selection dropped", |app| r.on_scalar(app, 'a'));
    assert!(app.sessions[&tid].selected_text().is_none());
}

#[test]
fn a_key_with_no_terminal_still_paints_now() {
    let mut app = App::new_test_app().unwrap();
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    assert_paints_now(&mut app, "nothing sent", |app| r.on_scalar(app, 'a'));
}

#[test]
fn shortcuts_still_paint_immediately() {
    let (mut app, mut r, tid, fake) = typing_app();
    let mut host = QuietHost;
    fill_scrollback(&mut app, &fake);
    // Shift+PgUp scrolls locally.
    assert_paints_now(&mut app, "Shift+PgUp", |app| {
        let _ = r.route_key(app, &mut host, 0x21, MOD_SHIFT, false, 1);
    });
    assert!(app.sessions[&tid].is_scrolled());
    // Ctrl+Shift+B toggles the sidebar.
    assert_paints_now(&mut app, "Ctrl+Shift+B", |app| {
        let _ = r.route_key(app, &mut host, 0x42, MOD_CTRL | MOD_SHIFT, false, 1);
    });
    // Ctrl+Shift+N opens a modal; a character then goes to the modal.
    assert_paints_now(&mut app, "Ctrl+Shift+N", |app| {
        let _ = r.route_key(app, &mut host, 0x4E, MOD_CTRL | MOD_SHIFT, false, 1);
    });
    assert!(!app.modal_stack().is_empty());
    assert_paints_now(&mut app, "modal character", |app| r.on_scalar(app, 'p'));
    assert!(
        !fake.lock().unwrap().outgoing().contains(&b'p'),
        "the modal took the character"
    );
}

#[test]
fn a_blink_tick_inside_the_key_hold_paints_nothing() {
    let (mut app, mut r, _tid, _fake) = typing_app();
    r.on_blink_tick(&mut app);
    assert!(
        !app.blink_visible(),
        "a tick before the key hides the cursor"
    );
    r.on_scalar(&mut app, 'a');
    assert!(app.blink_visible(), "the key shows it");
    let before = invalidations(&app);
    r.on_blink_tick(&mut app);
    assert!(app.blink_visible(), "the tick inside the hold is ignored");
    if let (Some(b), Some(a)) = (before, invalidations(&app)) {
        assert_eq!(a, b, "and asks for no frame");
    }
}
