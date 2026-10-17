//! v0.5.10 (Task 13, spec §4 C): while a key's echo is awaited, a chunk
//! that only hides or shows the cursor (PSReadLine's `ESC[m ESC[?25l`
//! ~2 ms after the key, ~15 ms before the echo) is taken in but not drawn;
//! the echo's chunk or the `ECHO_FALLBACK` deadline paints.

use std::time::{Duration, Instant};

use crate::app::{App, ECHO_FALLBACK, InputRouter};
use crate::shortcut::ShortcutScheme;
use crate::state::ids::TerminalId;

type FakeHandle = std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>;

/// An app whose first frame (which resizes the session) is presented.
fn shown_app() -> (App, InputRouter, TerminalId, FakeHandle) {
    let mut app = App::new_test_app().unwrap();
    let (tid, fake) = app.test_seed_fake_session();
    app.render().unwrap();
    let r = InputRouter::with_scheme(ShortcutScheme::Windows);
    (app, r, tid, fake)
}

fn push(fake: &FakeHandle, bytes: &[u8]) {
    fake.lock().unwrap().push_incoming(bytes);
}

fn cursor_visible(app: &App, tid: TerminalId) -> bool {
    app.sessions[&tid].terminal().cursor_visible()
}

#[test]
fn cursor_hide_only_output_does_not_paint_while_waiting_for_echo() {
    let (mut app, mut r, tid, fake) = shown_app();
    let typed = Instant::now();
    r.on_scalar(&mut app, 'a');
    let before = app.test_presented_frames();

    push(&fake, b"\x1b[m\x1b[?25l");
    app.render().unwrap();
    assert!(!cursor_visible(&app, tid), "Phase A took the chunk in");
    let elapsed = typed.elapsed();
    if elapsed < ECHO_FALLBACK {
        assert_eq!(
            app.test_presented_frames(),
            before,
            "the hide-only chunk draws nothing ({elapsed:?} after the key)"
        );
        assert!(
            app.frame_deadlines.awaits_echo(),
            "the echo deadline stays armed"
        );
    } else {
        eprintln!("skipped the no-frame check: {elapsed:?} after the key");
    }

    // The echo (with the cursor shown again) paints and ends the wait.
    push(&fake, b"a\x1b[?25h");
    app.render().unwrap();
    assert!(app.test_presented_frames() > before, "the echo paints");
    assert!(app.test_session_visible_text(tid).contains('a'));
    assert!(!app.frame_deadlines.awaits_echo());
}

#[test]
fn the_deadline_still_paints_after_a_hide_only_chunk() {
    let (mut app, mut r, tid, fake) = shown_app();
    let typed = Instant::now();
    r.on_scalar(&mut app, 'a');
    push(&fake, b"\x1b[?25l");
    app.render().unwrap();
    let after_hide = app.test_presented_frames();

    // No echo comes: the frame at the deadline is drawn, even though its
    // own chunk is hide-only again.
    let wait = ECHO_FALLBACK.saturating_sub(typed.elapsed()) + Duration::from_millis(5);
    std::thread::sleep(wait);
    push(&fake, b"\x1b[?25l");
    app.render().unwrap();
    assert!(!cursor_visible(&app, tid));
    assert_eq!(
        app.test_presented_frames(),
        after_hide + 1,
        "the due deadline paints"
    );
    assert!(!app.frame_deadlines.awaits_echo(), "and is satisfied");
}

#[test]
fn a_hide_only_chunk_paints_when_no_echo_is_awaited() {
    let (mut app, _r, tid, fake) = shown_app();
    let before = app.test_presented_frames();
    push(&fake, b"\x1b[?25l");
    app.render().unwrap();
    assert!(!cursor_visible(&app, tid));
    assert_eq!(app.test_presented_frames(), before + 1);
}

#[test]
fn a_hide_chunk_that_also_prints_paints_at_once() {
    let (mut app, mut r, _tid, fake) = shown_app();
    r.on_scalar(&mut app, 'a');
    let before = app.test_presented_frames();
    push(&fake, b"\x1b[?25la");
    app.render().unwrap();
    assert_eq!(app.test_presented_frames(), before + 1);
    assert!(!app.frame_deadlines.awaits_echo());
}

#[test]
fn a_frame_that_fed_nothing_paints_while_waiting_for_echo() {
    // A repaint for another reason (hover, resize) in the wait is drawn.
    let (mut app, mut r, _tid, _fake) = shown_app();
    r.on_scalar(&mut app, 'a');
    let before = app.test_presented_frames();
    app.render().unwrap();
    assert_eq!(app.test_presented_frames(), before + 1);
}
