//! QA SESS-007 (the macOS half of SESS-001): on macOS Cmd+T, the
//! ProjectHeaderBar "+" button and `request_new_terminal_from(&LOGIN_ONLY)`
//! each spawn a login-shell terminal at once, with no picker modal.
//!
//! `App::spawn_terminal` always starts a real `NativePty` running the
//! user's login shell (there is no `FakePty` seam on that path), so the
//! App part runs in a child process: the parent re-executes this test
//! binary with a cleared environment whose `HOME` / `ZDOTDIR` /
//! `HISTFILE` all point into a temp dir, so the spawned shells can never
//! read the developer's dotfiles or write to their shell history. The test
//! app itself uses `Persistence::Disabled` and no hook dir, so nothing is
//! written under `~/Library/Application Support/noriba` either.
#![cfg(target_os = "macos")]

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use noriba_gui::app::{App, MenuCommand};
use noriba_gui::dispatch::WidgetAction;
use noriba_gui::shortcut::ShortcutAction;
use noriba_gui::state::shell_choice::{NewTerminalPlan, PickerShellEntry, ShellChoice};
use noriba_gui::widget_id::NewTerminalShell;

const CHILD_ENV: &str = "NORIBA_NEW_TERMINAL_SPAWN_CHILD";

const LOGIN_ONLY: [PickerShellEntry; 1] = [PickerShellEntry {
    shell: NewTerminalShell::LoginShell,
    label: "Shell",
    mnemonic_digit: 0x31,
}];

/// The active terminal is a login shell, and there is one more live
/// terminal than `before`, and no modal is open.
fn assert_spawned_one_at_once(app: &App, before: usize, what: &str) {
    assert!(app.modal_stack().is_empty(), "{what}: a modal opened");
    assert_eq!(
        app.state().live_terminal_count(),
        before + 1,
        "{what}: no terminal spawned"
    );
    let tid = app.state().active_terminal.expect("new terminal is active");
    let spec = app.state().find_terminal(tid).expect("active terminal");
    assert!(
        matches!(spec.shell, ShellChoice::LoginShell),
        "{what}: {:?}",
        spec.shell
    );
    assert_eq!(
        app.state().last_spawned_shell,
        Some(NewTerminalShell::LoginShell)
    );
}

/// Runs only in the child started by the test below (a no-op otherwise).
#[test]
fn new_terminal_spawn_child_entry() {
    let Ok(home) = std::env::var(CHILD_ENV) else {
        return;
    };
    // Refuse to spawn a shell unless the hermetic environment is in place.
    assert_eq!(std::env::var("HOME").as_deref(), Ok(home.as_str()));
    assert!(std::env::var("ZDOTDIR").is_ok_and(|z| z.starts_with(&home)));
    assert!(std::env::var("HISTFILE").is_ok_and(|h| h.starts_with(&home)));

    let mut app = App::new_test_app().expect("test app");
    assert!(app.hook_dir().is_none(), "test app writes no hook files");

    let before = app.state().live_terminal_count();
    let plan = app.request_new_terminal_from(&LOGIN_ONLY);
    assert_eq!(
        plan,
        Some(NewTerminalPlan::SpawnNow(NewTerminalShell::LoginShell))
    );
    assert_spawned_one_at_once(&app, before, "request_new_terminal_from");

    // Cmd+T.
    let before = app.state().live_terminal_count();
    assert!(app.dispatch_shortcut(ShortcutAction::OpenShellPicker));
    assert_spawned_one_at_once(&app, before, "Cmd+T");

    // The ProjectHeaderBar "+" button.
    let before = app.state().live_terminal_count();
    app.dispatch(WidgetAction::OpenShellPicker);
    assert_spawned_one_at_once(&app, before, "+ button");

    // The Shell > New Terminal menu item (QA MENU-002).
    let before = app.state().live_terminal_count();
    app.dispatch_menu(MenuCommand::Shortcut(ShortcutAction::OpenShellPicker));
    assert_spawned_one_at_once(&app, before, "New Terminal menu item");

    // Close every spawned shell (dropping the PTY hangs it up).
    let tids: Vec<_> = app
        .state()
        .projects
        .iter()
        .flat_map(|p| p.terminals.iter().map(|t| t.id))
        .collect();
    for tid in tids {
        app.close_terminal(tid);
    }
    assert_eq!(app.state().live_terminal_count(), 0);
}

#[test]
fn cmd_t_plus_button_and_single_candidate_request_spawn_the_login_shell_at_once() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let exe = std::env::current_exe().expect("test binary path");
    let mut cmd = Command::new(exe);
    cmd.args([
        "--exact",
        "new_terminal_spawn_child_entry",
        "--nocapture",
        "--test-threads=1",
    ])
    .env_clear()
    .env(CHILD_ENV, &home)
    .env("HOME", &home)
    .env("ZDOTDIR", &home)
    .env("HISTFILE", home.join(".zsh_history"))
    .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
    .env("LANG", "en_US.UTF-8")
    .env("TMPDIR", tmp.path());
    for key in ["USER", "LOGNAME", "NORIBA_REQUIRE_METAL"] {
        if let Some(v) = std::env::var_os(key) {
            cmd.env(key, v);
        }
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn child");
    // Drain both pipes on threads so a full pipe can never stall the child.
    let mut child_out = child.stdout.take().unwrap();
    let mut child_err = child.stderr.take().unwrap();
    let t_out = std::thread::spawn(move || {
        let mut v = Vec::new();
        child_out.read_to_end(&mut v).ok();
        v
    });
    let t_err = std::thread::spawn(move || {
        let mut v = Vec::new();
        child_err.read_to_end(&mut v).ok();
        v
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().expect("try_wait") {
            break status;
        }
        if Instant::now() > deadline {
            child.kill().ok();
            child.wait().ok();
            panic!("the new-terminal spawn child did not finish within 60s (killed)");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let stdout = String::from_utf8_lossy(&t_out.join().unwrap()).into_owned();
    let stderr = String::from_utf8_lossy(&t_err.join().unwrap()).into_owned();
    assert!(
        status.success(),
        "child failed: {status:?}\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    // The child really ran the App part (not the no-op early return).
    assert!(
        stdout.contains("test new_terminal_spawn_child_entry ... ok"),
        "{stdout}"
    );
    // Nothing was written under the (temp) ~/Library/Application Support.
    assert!(!home.join("Library").exists());
}
