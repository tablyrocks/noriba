//! QA SHELL-004 / NOTIF-003 / NOTIF-004: OSC 133 marks from a shell turn into
//! the session status, the Failed badge and the completion toast, and the
//! taskbar / Dock request only fires when the window is in the background.
//! OS-neutral twins of the long-command tests in `state_semantics.rs`, which
//! is compiled on Windows only; these run on the macOS headless `App` too.

use noriba_gui::app::App;
use noriba_gui::session::session_with_fake;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::{TerminalSpec, TerminalStatus};
use noriba_gui::state::session_status::{RunBy, SessionStatus};
use noriba_gui::state::shell_choice::ShellChoice;
use noriba_terminal::ShellIntegrationEvent;
use std::time::{Duration, Instant};

const THRESHOLD_SECS: u32 = 5;

/// An app with `n` fake-pty terminals; the first is active.
fn app_with_terminals(n: usize) -> (App, Vec<TerminalId>) {
    let mut app = App::new_test_app().expect("test app");
    app.settings.notification.long_command_threshold_secs = THRESHOLD_SECS;
    let mut tids = Vec::new();
    for _ in 0..n {
        let tid = TerminalId::new();
        let (session, _fake) = session_with_fake(80, 24);
        app.insert_test_session(tid, session);
        app.state_mut().projects[0].terminals.push(TerminalSpec {
            home: None,
            id: tid,
            shell: ShellChoice::PowerShell5,
            name: String::new(),
            cwd: None,
            status: TerminalStatus::Alive,
            messaging: None,
        });
        tids.push(tid);
    }
    app.set_active_terminal(tids[0]);
    (app, tids)
}

/// Make `tid` look like it has been running `command` for `elapsed_ms`, then
/// deliver its `CommandFinish` and let the App process it.
fn finish_command(app: &mut App, tid: TerminalId, elapsed_ms: u64, exit_code: i32) {
    app.set_session_status_for_test(
        tid,
        SessionStatus::Running {
            command: Some("sleep 10".to_string()),
            start: Instant::now() - Duration::from_millis(elapsed_ms),
            by: RunBy::Process,
        },
    );
    app.push_shell_event_for_test(
        tid,
        ShellIntegrationEvent::CommandFinish {
            exit_code: Some(exit_code),
        },
    );
    app.sync_shell_integration_events();
}

#[test]
fn osc_133_bytes_from_the_shell_take_a_session_from_running_to_finished() {
    let mut app = App::new_test_app().expect("test app");
    let tid = TerminalId::new();
    let (session, fake) = session_with_fake(80, 24);
    app.insert_test_session(tid, session);
    app.state_mut().projects[0].terminals.push(TerminalSpec {
        home: None,
        id: tid,
        shell: ShellChoice::PowerShell5,
        name: String::new(),
        cwd: None,
        status: TerminalStatus::Alive,
        messaging: None,
    });
    app.set_active_terminal(tid);

    // What a hooked prompt prints: A (prompt), B (input), E + C (command),
    // D;0 (finished). Delivered as raw bytes through the PTY.
    let push = |app: &mut App, bytes: &[u8]| {
        fake.lock().unwrap().push_incoming(bytes);
        app.test_pump_all_sessions();
        app.sync_shell_integration_events();
    };
    push(&mut app, b"\x1b]133;A\x1b\\$ \x1b]133;B\x1b\\");
    assert!(matches!(app.session_status(tid), Some(SessionStatus::Idle)));
    push(&mut app, b"\x1b]133;E;cmd=sleep 1\x1b\\\x1b]133;C\x1b\\");
    assert!(matches!(
        app.session_status(tid),
        Some(SessionStatus::Running { .. })
    ));
    push(&mut app, b"\x1b]133;D;0\x1b\\");
    assert!(matches!(
        app.session_status(tid),
        Some(SessionStatus::Finished {
            exit_code: Some(0),
            ..
        })
    ));
    assert_eq!(app.session_history_len(tid), 1);
}

#[test]
fn a_failed_command_leaves_a_failed_badge_with_its_exit_code() {
    let (mut app, tids) = app_with_terminals(2);
    // Switched away: the failing command belongs to the inactive terminal.
    finish_command(&mut app, tids[1], 6_000, 3);
    let failure = app
        .state()
        .unread_failures
        .get(&tids[1])
        .expect("unread failure recorded");
    assert_eq!(failure.exit_code, 3);
    assert_eq!(failure.command.as_deref(), Some("sleep 10"));
}

#[test]
fn long_command_in_a_switched_away_terminal_leaves_a_toast_and_no_flash() {
    let (mut app, tids) = app_with_terminals(2);
    app.set_window_active_for_test(true);
    finish_command(&mut app, tids[1], 20_000, 0);
    assert_eq!(app.state().completion_toasts.len(), 1);
    assert_eq!(
        app.flash_taskbar_call_count(),
        0,
        "no flash in the foreground"
    );
}

#[test]
fn long_command_with_the_window_in_the_background_leaves_a_toast_and_one_flash() {
    let (mut app, tids) = app_with_terminals(1);
    app.set_window_active_for_test(false);
    finish_command(&mut app, tids[0], 10_000, 0);
    assert_eq!(app.state().completion_toasts.len(), 1);
    assert_eq!(app.flash_taskbar_call_count(), 1);
}

#[test]
fn long_command_in_the_frontmost_active_terminal_leaves_no_toast_and_no_flash() {
    let (mut app, tids) = app_with_terminals(1);
    app.set_window_active_for_test(true);
    finish_command(&mut app, tids[0], 30_000, 0);
    assert!(app.state().completion_toasts.is_empty());
    assert_eq!(app.flash_taskbar_call_count(), 0);
}

#[test]
fn a_short_command_in_the_background_leaves_neither_toast_nor_flash() {
    let (mut app, tids) = app_with_terminals(1);
    app.set_window_active_for_test(false);
    finish_command(&mut app, tids[0], 1_000, 0);
    assert!(app.state().completion_toasts.is_empty());
    assert_eq!(app.flash_taskbar_call_count(), 0);
}

/// #213: run a finish through the full notification sync and return the OS
/// notification commands it produced.
fn finish_and_collect(
    app: &mut App,
    tid: TerminalId,
    elapsed_ms: u64,
) -> Vec<noriba_gui::os_notify::OsNotifyCommand> {
    let _ = app.window().test_os_notify_commands();
    app.set_session_status_for_test(
        tid,
        SessionStatus::Running {
            command: Some("sleep 10".to_string()),
            start: Instant::now() - Duration::from_millis(elapsed_ms),
            by: RunBy::Process,
        },
    );
    app.push_shell_event_for_test(
        tid,
        ShellIntegrationEvent::CommandFinish { exit_code: Some(0) },
    );
    app.test_run_notification_syncs();
    app.window().test_os_notify_commands()
}

#[test]
fn a_long_command_in_the_background_posts_an_os_notification() {
    use noriba_gui::os_notify::OsNotifyCommand as C;
    let (mut app, tids) = app_with_terminals(2);
    app.set_window_active_for_test(true);
    let cmds = finish_and_collect(&mut app, tids[1], 20_000);
    match cmds.as_slice() {
        [C::Post { tid, body, .. }] => {
            assert_eq!(*tid, tids[1]);
            assert_eq!(body, "sleep 10 finished (0) in 20s");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_short_or_frontmost_command_posts_no_os_notification() {
    let (mut app, tids) = app_with_terminals(2);
    app.set_window_active_for_test(true);
    assert!(finish_and_collect(&mut app, tids[1], 1_000).is_empty());
    assert!(finish_and_collect(&mut app, tids[0], 30_000).is_empty());
}

#[test]
fn activating_the_terminal_removes_its_completion_notification() {
    use noriba_gui::os_notify::OsNotifyCommand as C;
    let (mut app, tids) = app_with_terminals(2);
    app.set_window_active_for_test(true);
    assert_eq!(finish_and_collect(&mut app, tids[1], 20_000).len(), 1);
    app.set_active_terminal(tids[1]);
    app.test_run_notification_syncs();
    assert_eq!(
        app.window().test_os_notify_commands(),
        vec![C::Remove { tid: tids[1] }]
    );
}

#[test]
fn clicking_the_notification_activates_the_terminal_and_removes_it() {
    use noriba_gui::os_notify::OsNotifyCommand as C;
    let (mut app, tids) = app_with_terminals(2);
    app.set_window_active_for_test(true);
    assert_eq!(finish_and_collect(&mut app, tids[1], 20_000).len(), 1);
    app.on_os_notification_clicked(tids[1]);
    assert_eq!(app.state().active_terminal, Some(tids[1]));
    app.test_run_notification_syncs();
    assert_eq!(
        app.window().test_os_notify_commands(),
        vec![C::Remove { tid: tids[1] }]
    );
}

#[test]
fn a_new_command_in_the_terminal_removes_its_completion_notification() {
    use noriba_gui::os_notify::OsNotifyCommand as C;
    let (mut app, tids) = app_with_terminals(2);
    app.set_window_active_for_test(true);
    assert_eq!(finish_and_collect(&mut app, tids[1], 20_000).len(), 1);
    app.push_shell_event_for_test(
        tids[1],
        ShellIntegrationEvent::CommandExec {
            command: Some("next".to_string()),
        },
    );
    app.test_run_notification_syncs();
    assert_eq!(
        app.window().test_os_notify_commands(),
        vec![C::Remove { tid: tids[1] }]
    );
}

#[test]
fn finish_then_start_in_one_frame_posts_no_stale_completion() {
    let (mut app, tids) = app_with_terminals(2);
    app.set_window_active_for_test(true);
    let _ = app.window().test_os_notify_commands();
    app.set_session_status_for_test(
        tids[1],
        SessionStatus::Running {
            command: Some("sleep 10".to_string()),
            start: Instant::now() - Duration::from_millis(20_000),
            by: RunBy::Process,
        },
    );
    app.push_shell_event_for_test(
        tids[1],
        ShellIntegrationEvent::CommandFinish { exit_code: Some(0) },
    );
    app.push_shell_event_for_test(
        tids[1],
        ShellIntegrationEvent::CommandExec {
            command: Some("next".to_string()),
        },
    );
    app.test_run_notification_syncs();
    assert!(app.window().test_os_notify_commands().is_empty());
}
