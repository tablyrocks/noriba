//! QA PERSIST-004 / PERSIST-005 (macOS): shells written by the other OS
//! (`power_shell5` in workspace.toml, `power_shell7` as `last_spawned_shell`)
//! degrade gracefully and log the warning instead of crashing. The log line
//! is captured with a test-local `tracing` subscriber; nothing touches the
//! real Application Support directory or spawns a shell.
#![cfg(target_os = "macos")]

use std::io;
use std::sync::{Arc, Mutex};

use noriba_config::settings::SettingsState;
use noriba_config::workspace::{
    CURRENT_WORKSPACE_SCHEMA_VERSION, PersistedProject, PersistedShellChoice,
    PersistedTerminalSpec, WorkspaceState,
};
use noriba_gui::app::App;
use noriba_gui::state::app_state::AppState;
use noriba_gui::state::shell_choice::ShellChoice;

#[derive(Clone, Default)]
struct LogBuf(Arc<Mutex<Vec<u8>>>);

impl io::Write for LogBuf {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Runs `f` under a thread-local subscriber and returns its result plus the
/// captured log text.
fn with_captured_log<T>(f: impl FnOnce() -> T) -> (T, String) {
    let buf = LogBuf::default();
    let sink = buf.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || sink.clone())
        .with_ansi(false)
        .finish();
    let out = tracing::subscriber::with_default(subscriber, f);
    let text = String::from_utf8_lossy(&buf.0.lock().unwrap()).into_owned();
    (out, text)
}

#[test]
fn a_restored_power_shell5_terminal_opens_the_login_shell_and_logs_the_warning() {
    let project_id = uuid::Uuid::new_v4();
    let terminal_id = uuid::Uuid::new_v4();
    let ws = WorkspaceState {
        schema_version: CURRENT_WORKSPACE_SCHEMA_VERSION,
        sidebar_width: 288.0,
        sidebar_collapsed: false,
        active_project: Some(project_id),
        active_terminal: Some(terminal_id),
        projects: vec![PersistedProject {
            id: project_id,
            name: "General".into(),
            is_default: true,
            passcode: None,
            passcode_in_store: false,
            previews_hidden: false,
            terminals: vec![PersistedTerminalSpec {
                id: terminal_id,
                name: "shell".into(),
                cwd: None,
                shell: PersistedShellChoice::PowerShell5,
                viewer: None,
                messaging: None,
                browser: None,
                front: noriba_config::workspace::PersistedFront::File,
            }],
        }],
    };

    let (state, log) = with_captured_log(|| AppState::from_workspace(&ws));

    let restored = &state.projects[0].terminals[0].shell;
    assert!(
        matches!(restored, ShellChoice::LoginShell),
        "restored as {restored:?}"
    );
    assert!(
        log.contains("shell is not available on this platform"),
        "log was: {log}"
    );
}

#[test]
fn a_last_spawned_power_shell7_restores_as_none_and_logs_the_warning() {
    let settings = SettingsState {
        last_spawned_shell: Some(PersistedShellChoice::PowerShell7),
        ..Default::default()
    };

    let (app, log) = with_captured_log(|| App::new_test_app_with_settings(settings));
    let app = match app {
        Ok(app) => app,
        Err(e) => {
            noriba_render::metal::test_support::report_missing_metal(
                "restore_unavailable_shell",
                &format!("App::new_test_app_with_settings failed: {e:?}"),
            );
            return;
        }
    };

    assert_eq!(app.state().last_spawned_shell, None);
    assert!(
        log.contains("last_spawned_shell is not available on this platform; ignoring"),
        "log was: {log}"
    );
}
