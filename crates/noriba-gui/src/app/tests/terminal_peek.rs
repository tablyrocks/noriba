//! #383: `terminal peek` reads the live screen of a terminal in the caller's project.
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

use crate::app::App;
use crate::state::ids::TerminalId;

fn peek(app: &mut App, caller: TerminalId, target: &str, lines: Option<u16>) -> IpcResponse {
    app.handle_ipc_request(IpcRequest::TerminalPeek {
        terminal: caller.to_string(),
        target_id: target.into(),
        lines,
    })
}

/// A caller and a target with a fake session each, in the seeded project.
fn two_terminals() -> (App, TerminalId, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    let (caller, _) = app.test_seed_fake_session();
    let (target, _) = app.test_seed_fake_session();
    (app, caller, target)
}

#[test]
fn peek_prints_the_live_screen_of_another_terminal() {
    let (mut app, caller, target) = two_terminals();
    app.test_push_session_bytes(target, b"hello\r\nworld   \r\n");
    let r = peek(&mut app, caller, &target.to_string(), None);
    assert!(r.ok, "{r:?}");
    assert_eq!(r.data.as_deref(), Some("hello\nworld\n"));
}

#[test]
fn peek_takes_an_eight_char_prefix_and_counts_lines_from_the_last_text() {
    let (mut app, caller, target) = two_terminals();
    app.test_push_session_bytes(target, b"a\r\nb\r\nc\r\n");
    let prefix = &target.to_string()[..8];
    let r = peek(&mut app, caller, prefix, Some(2));
    assert_eq!(r.data.as_deref(), Some("b\nc\n"), "{r:?}");
}

#[test]
fn an_empty_screen_answers_ok_with_empty_data() {
    let (mut app, caller, target) = two_terminals();
    let r = peek(&mut app, caller, &target.to_string(), None);
    assert!(r.ok, "{r:?}");
    assert_eq!(r.data.as_deref(), Some(""));
}

#[test]
fn the_caller_may_peek_itself() {
    let (mut app, caller, _) = two_terminals();
    app.test_push_session_bytes(caller, b"me");
    let r = peek(&mut app, caller, &caller.to_string(), None);
    assert_eq!(r.data.as_deref(), Some("me\n"), "{r:?}");
}
