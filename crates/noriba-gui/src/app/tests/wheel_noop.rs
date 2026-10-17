//! v0.5.10 (spec §4): a wheel notch that did not move the scrollback
//! viewport must not ask for a repaint (`WheelOutcome::NoOp`).

use crate::app::{App, WheelOutcome};
use crate::state::ids::TerminalId;

type FakeHandle = std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>;

/// One wheel notch up (towards history) is a positive raw delta.
const NOTCH_UP: i32 = 120;
const NOTCH_DOWN: i32 = -120;

fn scrolling_app() -> (App, TerminalId, FakeHandle) {
    let mut app = App::new_test_app().unwrap();
    let (tid, fake) = app.test_seed_fake_session();
    let mut lines = Vec::new();
    for i in 0..60 {
        lines.extend_from_slice(format!("line {i}\r\n").as_bytes());
    }
    fake.lock().unwrap().push_incoming(&lines);
    app.test_pump_all_sessions();
    (app, tid, fake)
}

#[test]
fn wheel_that_moves_is_local_scrolled() {
    let (mut app, tid, _fake) = scrolling_app();
    assert_eq!(
        app.handle_wheel(NOTCH_UP, 10, 10, 0),
        WheelOutcome::LocalScrolled
    );
    assert!(app.sessions[&tid].is_scrolled());
}

#[test]
fn wheel_at_live_going_down_is_a_noop() {
    let (mut app, tid, _fake) = scrolling_app();
    assert_eq!(app.handle_wheel(NOTCH_DOWN, 10, 10, 0), WheelOutcome::NoOp);
    assert!(!app.sessions[&tid].is_scrolled());
}

#[test]
fn wheel_at_the_top_of_history_is_a_noop() {
    let (mut app, _tid, _fake) = scrolling_app();
    // Walk to the very top, then one more notch up cannot move.
    assert!(app.scroll_by(10_000));
    assert_eq!(app.handle_wheel(NOTCH_UP, 10, 10, 0), WheelOutcome::NoOp);
}
