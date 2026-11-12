#![cfg(any(target_os = "windows", target_os = "macos"))]

//! Shell-exit reaping when the PTY reader sees EOF before the child-waiter
//! thread has recorded the exit status (v0.5.0-mac.5b QA finding): a clean
//! `exit` must close the terminal without ever marking it dead, and
//! closing a terminal must drop every badge that points at it.

use noriba_gui::app::App;
use noriba_gui::state::project::TerminalStatus;
use noriba_gui::state::session_status::ExitInfo;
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

#[test]
fn eof_before_exit_status_waits_instead_of_reporting_a_crash() {
    let Some(mut app) = test_app() else {
        return;
    };
    let (tid, fake) = app.test_seed_fake_session();

    // Reader thread hit EOF; the waiter has not recorded the status yet.
    fake.lock().unwrap().kill();
    app.reap_exited_sessions();

    assert_eq!(
        app.terminal_status(tid),
        Some(TerminalStatus::Alive),
        "still alive while the status is pending"
    );

    // The waiter reports a clean exit: the terminal closes.
    fake.lock().unwrap().set_exit_status(Some(clean()));
    app.reap_exited_sessions();

    assert!(!app.has_terminal(tid));
}

#[test]
fn closing_a_terminal_drops_its_badges() {
    let Some(mut app) = test_app() else {
        return;
    };
    let (tid, _fake) = app.test_seed_fake_session();
    let (other, _other_fake) = app.test_seed_fake_session();
    app.simulate_session_exit(tid, Some(1), false);
    for t in [tid, other] {
        app.state_mut().unread_bells.insert(t);
        app.state_mut().unread_failures.insert(
            t,
            ExitInfo {
                exit_code: 1,
                command: None,
                duration: std::time::Duration::from_secs(1),
                finished_at: std::time::SystemTime::now(),
            },
        );
    }

    app.close_terminal(tid);

    assert!(!app.state().unread_bells.contains(&tid));
    assert!(!app.state().unread_failures.contains_key(&tid));
    assert!(app.state().unread_bells.contains(&other));
    assert!(app.state().unread_failures.contains_key(&other));
}

#[test]
fn deleting_a_project_drops_its_terminals_badges() {
    let Some(mut app) = test_app() else {
        return;
    };
    let (tid, _fake) = app.test_seed_fake_session();
    app.simulate_session_exit(tid, Some(1), false);
    app.state_mut().unread_bells.insert(tid);
    let pid = app.state().active_project.expect("seeded project");

    app.state_mut().delete_project_cascade(pid);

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
/// Windows-only): `exit 3` leaves a DEAD terminal, a Reconnect revives it,
/// and a plain `exit` closes the terminal. Uses `FakePty` only (no real shell).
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

    app.reconnect_terminal_with_pty(tid, Box::new(noriba_pty::FakePty::new()));
    assert_eq!(app.terminal_status(tid), Some(TerminalStatus::Alive));

    app.simulate_session_exit(tid, Some(0), true);
    assert!(!app.has_terminal(tid));
}
