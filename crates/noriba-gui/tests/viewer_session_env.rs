//! v0.5.0: every launch path gives the shell its own terminal id and the IPC
//! endpoint (spec §6.2). Nothing here starts a real shell.

#![cfg(any(target_os = "windows", target_os = "macos"))]

use noriba_gui::app::App;
use noriba_gui::viewer::session_env::SessionEnvBase;

fn env_of<'a>(spec: &'a noriba_pty::PtySpec, key: &str) -> Option<&'a str> {
    spec.env
        .iter()
        .rev()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

#[test]
fn spawned_terminals_get_their_own_id_in_the_env() {
    let mut app = App::new_test_app_with_viewer_env("EP").unwrap();
    let shell = noriba_gui::state::shell_choice::available_picker_shells()[0].shell;
    let tid = app.spawn_terminal(shell).expect("spawned");
    let spec = app.test_last_fake_spawn().expect("recorded");
    assert_eq!(
        env_of(&spec, "NORIBA_TERMINAL_ID"),
        Some(tid.into_uuid().to_string().as_str())
    );
    assert_eq!(env_of(&spec, "NORIBA_IPC"), Some("EP"));
    assert_eq!(env_of(&spec, "AGY_CLI_OSC7501"), Some("on"));
}

#[test]
fn reconnect_keeps_the_same_terminal_id() {
    let mut app = App::new_test_app_with_viewer_env("EP").unwrap();
    let tid = app.test_seed_active_terminal();
    let (spec, _) = app.reconnect_launch_spec(tid).expect("terminal exists");
    assert_eq!(
        env_of(&spec, "NORIBA_TERMINAL_ID"),
        Some(tid.into_uuid().to_string().as_str())
    );
    assert_eq!(env_of(&spec, "NORIBA_IPC"), Some("EP"));
    assert_eq!(env_of(&spec, "AGY_CLI_OSC7501"), Some("on"));
}

#[test]
fn restored_and_first_run_terminals_get_env() {
    let base = SessionEnvBase {
        ipc_endpoint: "EP".into(),
        exe_dir: None,
    };
    // First run: one seeded terminal.
    let (state, specs) = App::test_first_run_specs(Some(&base));
    let tid = state.active_terminal.unwrap();
    assert_eq!(
        env_of(&specs[0], "NORIBA_TERMINAL_ID"),
        Some(tid.into_uuid().to_string().as_str())
    );
    assert_eq!(env_of(&specs[0], "AGY_CLI_OSC7501"), Some("on"));
    // Restore: every persisted terminal keeps its own id.
    let ws = noriba_gui::state::persist::snapshot(&state);
    let (restored, specs) = App::test_restore_specs(&ws, Some(&base));
    let terminals: Vec<_> = restored
        .projects
        .iter()
        .flat_map(|p| &p.terminals)
        .collect();
    assert_eq!(specs.len(), terminals.len());
    assert!(!specs.is_empty());
    for (spec, t) in specs.iter().zip(terminals) {
        assert_eq!(
            env_of(spec, "NORIBA_TERMINAL_ID"),
            Some(t.id.into_uuid().to_string().as_str())
        );
        assert_eq!(env_of(spec, "NORIBA_IPC"), Some("EP"));
        assert_eq!(env_of(spec, "AGY_CLI_OSC7501"), Some("on"));
    }
}

#[test]
fn without_a_viewer_env_nothing_is_added() {
    let (_, specs) = App::test_first_run_specs(None);
    assert!(env_of(&specs[0], "NORIBA_TERMINAL_ID").is_none());
    assert!(env_of(&specs[0], "AGY_CLI_OSC7501").is_none());
}
