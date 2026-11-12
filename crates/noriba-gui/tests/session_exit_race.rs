#![cfg(any(target_os = "windows", target_os = "macos"))]

//! Shell-exit reaping when the PTY reader sees EOF before the child-waiter
//! thread has recorded the exit status (v0.5.0-mac.5b QA finding): a clean
//! `exit` must close the terminal without ever showing a crash toast, and
//! closing a terminal must drop every toast that points at it.

use std::time::Duration;

use noriba_gui::app::App;
use noriba_gui::state::app_state::ToastItem;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::TerminalStatus;
use noriba_gui::state::session_status::{CommandRecord, CompletionToast};
use noriba_pty::ProcessExitStatus;

fn test_app() -> Option<App> {
    match App::new_test_app() {
        Ok(app) => Some(app),
        Err(e) => {
            #[cfg(target_os = "macos")]
            noriba_render::metal::test_support::report_missing_metal(
                "session_exit_race",
                &format!("{e:?}"),
            );
            #[cfg(target_os = "windows")]
            panic!("new_test_app failed: {e:?}");
            #[cfg(target_os = "macos")]
            None
        }
    }
}

fn clean() -> ProcessExitStatus {
    ProcessExitStatus {
        code: Some(0),
        success: true,
        signal: None,
    }
}

fn completion_toast(tid: TerminalId) -> CompletionToast {
    CompletionToast {
        tid,
        record: CommandRecord {
            command: Some("sleep 7".into()),
            start: std::time::Instant::now(),
            duration: Duration::from_secs(7),
            exit_code: Some(0),
            finished_at: std::time::SystemTime::now(),
        },
    }
}

#[test]
fn eof_before_exit_status_waits_instead_of_reporting_a_crash() {
    let Some(mut app) = test_app() else {
        return;
    };
    let (tid, fake) = app.test_seed_fake_session();

    // Reader thread hit EOF; the waiter has not recorded the status yet.
    fake.lock().unwrap().kill();
    app.reap_exited_sessions();

    assert!(
        app.toasts().is_empty(),
        "no crash toast while the status is pending"
    );
    assert_eq!(app.terminal_status(tid), Some(TerminalStatus::Alive));

    // The waiter reports a clean exit: the terminal closes, still no toast.
    fake.lock().unwrap().set_exit_status(Some(clean()));
    app.reap_exited_sessions();

    assert!(!app.has_terminal(tid));
    assert!(app.toasts().is_empty());
}

#[test]
fn closing_a_terminal_drops_its_crash_and_completion_toasts() {
    let Some(mut app) = test_app() else {
        return;
    };
    let (tid, _fake) = app.test_seed_fake_session();
    let (other, _other_fake) = app.test_seed_fake_session();
    app.simulate_session_exit(tid, Some(1), false);
    app.state_mut().toasts.push(ToastItem::SessionCrash {
        terminal_id: tid,
        terminal_name: "t".into(),
        exit_code: Some(1),
        signal: None,
    });
    app.state_mut()
        .completion_toasts
        .push(completion_toast(tid));
    app.state_mut()
        .completion_toasts
        .push(completion_toast(other));
    assert!(matches!(
        app.toasts(),
        [ToastItem::SessionCrash { terminal_id, .. }] if *terminal_id == tid
    ));

    app.close_terminal(tid);

    assert!(
        app.toasts().is_empty(),
        "crash toast of the closed terminal"
    );
    let left: Vec<TerminalId> = app
        .state()
        .completion_toasts
        .iter()
        .map(|t| t.tid)
        .collect();
    assert_eq!(
        left,
        vec![other],
        "only the closed terminal's completion toast goes"
    );
}

#[test]
fn closing_a_terminal_keeps_startup_crash_toasts() {
    let Some(mut app) = test_app() else {
        return;
    };
    let (tid, _fake) = app.test_seed_fake_session();
    let startup = ToastItem::StartupCrash {
        report_filename: "crash-x.json".into(),
        summary: "panic".into(),
        reports_dir: std::path::PathBuf::from("/tmp"),
    };
    app.state_mut().push_toast(startup.clone());

    app.close_terminal(tid);

    assert_eq!(app.toasts(), &[startup]);
}

#[test]
fn deleting_a_project_drops_its_terminals_toasts_and_badges() {
    let Some(mut app) = test_app() else {
        return;
    };
    let (tid, _fake) = app.test_seed_fake_session();
    app.simulate_session_exit(tid, Some(1), false);
    app.state_mut().toasts.push(ToastItem::SessionCrash {
        terminal_id: tid,
        terminal_name: "t".into(),
        exit_code: Some(1),
        signal: None,
    });
    app.state_mut()
        .completion_toasts
        .push(completion_toast(tid));
    app.state_mut().unread_bells.insert(tid);
    let pid = app.state().active_project.expect("seeded project");
    assert_eq!(app.toasts().len(), 1);

    app.state_mut().delete_project_cascade(pid);

    assert!(app.toasts().is_empty());
    assert!(app.state().completion_toasts.is_empty());
    assert!(!app.state().unread_bells.contains(&tid));
    assert!(!app.state().unread_failures.contains_key(&tid));
}

#[test]
fn reconnect_forgets_the_previous_exit_grace_start() {
    let Some(mut app) = test_app() else {
        return;
    };
    let (tid, fake) = app.test_seed_fake_session();
    fake.lock().unwrap().kill();
    app.reap_exited_sessions();
    assert!(app.test_exit_pending(tid), "status pending after EOF");

    // Reconnect to a shell that is already gone again: the new death must
    // start its own grace period, not reuse the previous one.
    let mut dying = noriba_pty::FakePty::new();
    dying.kill();
    app.reconnect_terminal_with_pty(tid, Box::new(dying));

    assert!(!app.test_exit_pending(tid));
}

/// QA SESS-004 (macOS twin of the `state_semantics` tests, which are
/// Windows-only): `exit 3` leaves a DEAD terminal with a crash toast, a
/// Reconnect revives it and clears the toast, and a plain `exit` closes the
/// terminal with no toast. Uses `FakePty` only (no real shell).
#[test]
fn exit_code_gives_a_dead_header_reconnect_revives_and_clean_exit_closes() {
    let Some(mut app) = test_app() else {
        return;
    };
    let (tid, _fake) = app.test_seed_fake_session();
    app.simulate_session_exit(tid, Some(3), false);
    assert_eq!(
        app.terminal_status(tid),
        Some(TerminalStatus::Dead {
            exit_code: Some(3),
            signal: None,
        })
    );
    // #213: a dead terminal is shown in the header, not as a crash toast.
    assert!(app.toasts().is_empty());

    app.reconnect_terminal_with_pty(tid, Box::new(noriba_pty::FakePty::new()));
    assert_eq!(app.terminal_status(tid), Some(TerminalStatus::Alive));

    app.simulate_session_exit(tid, Some(0), true);
    assert!(!app.has_terminal(tid));
    assert!(app.toasts().is_empty(), "a plain exit shows no toast");
}
