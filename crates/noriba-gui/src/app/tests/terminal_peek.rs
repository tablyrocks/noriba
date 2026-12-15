//! #383: `terminal peek` reads the live screen of a terminal in the caller's project.
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

use noriba_config::workspace::PersistedMessagingJoin;

use crate::app::App;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::{ProjectPasscode, TerminalSpec};
use crate::state::shell_choice::ShellChoice;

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

fn set_passcode(app: &mut App, pid: ProjectId) {
    let p = app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("project");
    p.passcode = ProjectPasscode::set_in_store("peek-project-pass");
}

fn join(app: &mut App, tid: TerminalId, share_screen: bool) -> IpcResponse {
    app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: format!("r{}", &tid.to_string()[..4]),
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen,
    })
}

fn saved_join(share_screen: bool) -> Option<PersistedMessagingJoin> {
    Some(PersistedMessagingJoin {
        role: "dev".into(),
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen,
    })
}

#[test]
fn another_projects_terminal_and_an_unknown_id_get_the_same_answer() {
    let (mut app, caller, _) = two_terminals();
    let other = app.state_mut().add_project("Other".into());
    app.state_mut().set_active_project(other);
    let (foreign, _) = app.test_seed_fake_session();
    let unknown = TerminalId::new();
    let a = peek(&mut app, caller, &foreign.to_string(), None);
    let b = peek(&mut app, caller, &unknown.to_string(), None);
    assert!(!a.ok && !b.ok);
    assert_eq!(a.error, Some(format!("terminal not found: {foreign}")));
    assert_eq!(b.error, Some(format!("terminal not found: {unknown}")));
}

#[test]
fn a_short_prefix_and_an_unknown_caller_are_refused() {
    let (mut app, caller, target) = two_terminals();
    let r = peek(&mut app, caller, "abc", None);
    assert!(!r.ok);
    assert_eq!(r.error.as_deref(), Some("terminal not found: abc"));
    let r = peek(&mut app, TerminalId::new(), &target.to_string(), None);
    assert!(!r.ok);
    assert_eq!(r.error.as_deref(), Some("unknown terminal"));
}

#[test]
fn an_ambiguous_prefix_is_refused() {
    let (mut app, caller, _) = two_terminals();
    let pid = app.state().active_project.unwrap();
    let tid1: TerminalId = "aaaaaaaa-1111-4000-8000-000000000001".parse().unwrap();
    let tid2: TerminalId = "aaaaaaaa-2222-4000-8000-000000000002".parse().unwrap();
    let project = app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap();
    for tid in [tid1, tid2] {
        project.terminals.push(TerminalSpec::plant_with_id(
            tid,
            ShellChoice::PowerShell7,
            None,
        ));
    }
    let r = peek(&mut app, caller, "aaaaaaaa", None);
    assert!(!r.ok);
    assert!(
        r.error
            .unwrap()
            .contains("ambiguous terminal prefix 'aaaaaaaa'")
    );
}

#[test]
fn a_terminal_without_a_session_has_no_screen() {
    let (mut app, caller, _) = two_terminals();
    let pid = app.state().active_project.unwrap();
    let tid: TerminalId = "bbbbbbbb-1111-4000-8000-000000000001".parse().unwrap();
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .terminals
        .push(TerminalSpec::plant_with_id(
            tid,
            ShellChoice::PowerShell7,
            None,
        ));
    let r = peek(&mut app, caller, &tid.to_string(), None);
    assert!(!r.ok);
    assert_eq!(
        r.error.as_deref(),
        Some(format!("terminal has no screen: {tid}").as_str())
    );
}

#[test]
fn a_no_screen_join_is_refused_and_a_shared_join_is_read() {
    let (mut app, caller, private) = two_terminals();
    let (shared, _) = app.test_seed_fake_session();
    let pid = app.state().active_project.unwrap();
    set_passcode(&mut app, pid);
    let j = join(&mut app, private, false);
    assert!(j.ok, "{j:?}");
    let j = join(&mut app, shared, true);
    assert!(j.ok, "{j:?}");
    // MsgJoin also saved the join; clear it so only the live join table says no-screen.
    app.state_mut()
        .find_terminal_mut(private)
        .unwrap()
        .messaging = None;
    app.test_push_session_bytes(private, b"secret");
    app.test_push_session_bytes(shared, b"open");
    let r = peek(&mut app, caller, &private.to_string(), None);
    assert!(!r.ok);
    assert_eq!(
        r.error,
        Some(format!("terminal does not share its screen: {private}"))
    );
    let r = peek(&mut app, caller, &shared.to_string(), None);
    assert_eq!(r.data.as_deref(), Some("open\n"), "{r:?}");
}

#[test]
fn a_saved_no_screen_join_is_refused_without_a_host() {
    let (mut app, caller, private) = two_terminals();
    let (shared, _) = app.test_seed_fake_session();
    assert!(app.messaging.is_empty(), "precondition: no host");
    app.state_mut()
        .find_terminal_mut(private)
        .unwrap()
        .messaging = saved_join(false);
    app.state_mut().find_terminal_mut(shared).unwrap().messaging = saved_join(true);
    app.test_push_session_bytes(shared, b"open");
    let r = peek(&mut app, caller, &private.to_string(), None);
    assert!(!r.ok);
    assert_eq!(
        r.error,
        Some(format!("terminal does not share its screen: {private}"))
    );
    let r = peek(&mut app, caller, &shared.to_string(), None);
    assert_eq!(r.data.as_deref(), Some("open\n"), "{r:?}");
}

#[test]
fn a_dead_terminal_shows_its_last_screen() {
    let (mut app, caller, target) = two_terminals();
    app.test_push_session_bytes(target, b"boom");
    app.simulate_session_exit(target, Some(1), false);
    app.render().unwrap();
    assert!(app.state().find_terminal(target).is_some());
    let r = peek(&mut app, caller, &target.to_string(), None);
    assert_eq!(r.data.as_deref(), Some("boom\n"), "{r:?}");
}

#[test]
fn control_and_hidden_format_characters_are_not_printed() {
    let (mut app, caller, target) = two_terminals();
    // C1 CSI as UTF-8 (U+009B), a bidi override and a zero-width space.
    app.test_push_session_bytes(target, "a\u{9b}b\u{202e}c\u{200b}d".as_bytes());
    let r = peek(&mut app, caller, &target.to_string(), None);
    assert_eq!(r.data.as_deref(), Some("abcd\n"), "{r:?}");
}

#[test]
fn clean_row_trims_what_stripping_left_at_the_end() {
    assert_eq!(super::super::terminal_peek::clean_row("ab \u{200b} "), "ab");
}

#[test]
fn zero_lines_is_refused() {
    let (mut app, caller, target) = two_terminals();
    let r = peek(&mut app, caller, &target.to_string(), Some(0));
    assert!(!r.ok);
    assert_eq!(r.error.as_deref(), Some("invalid line count"));
}

fn push_numbered_lines(app: &mut App, target: TerminalId, n: u32) {
    for i in 1..=n {
        app.test_push_session_bytes(target, format!("line {i}\r\n").as_bytes());
    }
}

#[test]
fn peek_reads_the_live_rows_while_the_user_is_scrolled_back() {
    let (mut app, caller, target) = two_terminals();
    push_numbered_lines(&mut app, target, 60);
    app.sessions
        .get_mut(&target)
        .unwrap()
        .terminal_mut()
        .scroll_by(10);
    assert!(app.sessions[&target].is_scrolled());
    let r = peek(&mut app, caller, &target.to_string(), Some(1));
    assert_eq!(r.data.as_deref(), Some("line 60\n"), "{r:?}");
}

#[test]
fn peek_leaves_no_trace() {
    let (mut app, caller, target) = two_terminals();
    push_numbered_lines(&mut app, target, 60);
    app.test_set_waiting(target, Some("Allow?"));
    app.sessions
        .get_mut(&target)
        .unwrap()
        .terminal_mut()
        .scroll_by(10);
    let active = app.state().active_terminal;
    let attention = app.state().attention.get(&target).cloned();
    assert!(attention.is_some(), "precondition: the wait is recorded");
    let scrolled = app.sessions[&target].is_scrolled();
    assert!(scrolled, "precondition: scrolled back");
    // No dirty accessor reaches from here, so compare the state a save would write.
    let saved = crate::state::persist::snapshot(app.state());
    let r = peek(&mut app, caller, &target.to_string(), None);
    assert!(r.ok, "{r:?}");
    assert_eq!(app.state().active_terminal, active);
    assert_eq!(app.state().attention.get(&target).cloned(), attention);
    assert_eq!(app.sessions[&target].is_scrolled(), scrolled);
    assert_eq!(crate::state::persist::snapshot(app.state()), saved);
}
