//! Free functions that seed the very first frame's sessions (restore a
//! persisted workspace or seed a fresh "General" project) and spawn a
//! session, split out of `lifecycle.rs` in v0.5.0-mac.5b.

use std::collections::HashMap;
use std::path::Path;

use noriba_config::Config;
use noriba_config::workspace::WorkspaceState;
use noriba_pty::{NativePty, Pty, PtySpec};
use noriba_terminal::TerminalDefaults;

use crate::session::Session;
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::state::project::TerminalSpec;
use crate::state::shell_choice::{ShellChoice, ShellInit};
use crate::viewer::session_env::{SessionEnvBase, apply_for_shell};

use super::super::AppError;

/// Build the `PtySpec` for a persisted or first-run `TerminalSpec` at
/// `cols` x `rows` — the same `ShellChoice::to_pty_spec` call `App::new`
/// (pre-Task-5) and `App::spawn_terminal` already used, extracted so
/// `restore_from_workspace` and `first_run` share it too. v0.5.0: the
/// terminal's own id and the viewer environment are added here
/// (`env_base` is `None` without an IPC server). v0.5.22: a terminal that
/// was running an agent profile (`command`) is restored by relaunching
/// that command in its shell and cwd (spec §4.3), the same launch the
/// picker makes (`agent_pty_spec`).
pub(super) fn pty_spec_for(
    spec: &TerminalSpec,
    cols: u16,
    rows: u16,
    integration_enabled: bool,
    hook_dir: Option<&Path>,
    lang: Option<&str>,
    env_base: Option<&SessionEnvBase>,
) -> (PtySpec, ShellInit) {
    let (mut pty_spec, init) = match spec.command.as_deref() {
        Some(command) => (
            crate::app::terminal_ops::agent_pty_spec(
                &spec.shell,
                command,
                cols,
                rows,
                spec.cwd.clone(),
            ),
            ShellInit::None,
        ),
        None => spec.shell.to_pty_spec(
            cols,
            rows,
            spec.cwd.as_deref(),
            integration_enabled,
            hook_dir,
            lang,
        ),
    };
    apply_for_shell(&mut pty_spec, spec.id, &spec.shell, env_base);
    (pty_spec, init)
}

/// The launch of a first-run terminal: its id is created first so the
/// shell's environment can carry it, then the spec is planted with it.
#[allow(clippy::too_many_arguments)]
pub(super) fn first_run_launch(
    shell: ShellChoice,
    cols: u16,
    rows: u16,
    integration_enabled: bool,
    hook_dir: Option<&Path>,
    lang: Option<&str>,
    env_base: Option<&SessionEnvBase>,
) -> (TerminalSpec, PtySpec, ShellInit) {
    let tid = TerminalId::new();
    let (mut pty_spec, init) =
        shell.to_pty_spec(cols, rows, None, integration_enabled, hook_dir, lang);
    apply_for_shell(&mut pty_spec, tid, &shell, env_base);
    let spec = TerminalSpec::plant_with_id(tid, shell, pty_spec.cwd.clone());
    (spec, pty_spec, init)
}

/// Test seam: the `PtySpec`s a first run would launch, without spawning.
#[doc(hidden)]
pub(in crate::app) fn first_run_specs_for_test(
    env_base: Option<&SessionEnvBase>,
) -> (AppState, Vec<PtySpec>) {
    let (mut state, pid) = AppState::seeded();
    let shell = ShellChoice::from_config(&Config::default());
    let (spec, pty_spec, _) = first_run_launch(shell, 80, 24, false, None, None, env_base);
    let tid = spec.id;
    state
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("seeded() always returns the id of its own project")
        .terminals
        .push(spec);
    state.active_terminal = Some(tid);
    (state, vec![pty_spec])
}

/// Test seam: the `PtySpec`s a restore would launch (project / terminal
/// order), without spawning.
#[doc(hidden)]
pub(in crate::app) fn restore_specs_for_test(
    ws: &WorkspaceState,
    env_base: Option<&SessionEnvBase>,
) -> (AppState, Vec<PtySpec>) {
    let state = AppState::from_workspace(ws);
    let specs = state
        .projects
        .iter()
        .flat_map(|p| &p.terminals)
        .map(|t| pty_spec_for(t, 80, 24, false, None, None, env_base).0)
        .collect();
    (state, specs)
}

/// Spawn a PTY-backed `Session` for `pty_spec`, wired to post wake notifications
/// to the caller-supplied `wake` function on every output chunk / exit.
pub(in crate::app) fn spawn_session(
    pty_spec: PtySpec,
    init: ShellInit,
    wake: Option<noriba_pty::WakeFn>,
    cols: u16,
    rows: u16,
    defaults: TerminalDefaults,
    include_pty_output: bool,
) -> Result<Session, AppError> {
    let mut pty = NativePty::spawn_with_wake(pty_spec, wake)?;
    if let ShellInit::SendBytes(bytes) = init {
        // Best-effort: shell may not be ready to read for a few ms after
        // spawn; portable-pty buffers writes so the bytes reach stdin once
        // the master pipe drains. A write failure here isn't fatal — the
        // shell still works, cwd tracking just doesn't fire for it.
        if let Err(e) = pty.write(&bytes) {
            tracing::warn!(target: "noriba", "cwd hook install failed: {e:?}");
        }
    }
    let mut session = Session::with_defaults(Box::new(pty), cols, rows, defaults);
    // v0.4.8: checked once at spawn time — settings.crash_diagnostics
    // .include_pty_output toggled at runtime does NOT retroactively enable
    // the tail for sessions already spawned (documented limitation).
    if include_pty_output {
        session.enable_output_tail();
    }
    Ok(session)
}

/// Rebuild every persisted project/terminal from a loaded workspace,
/// spawning a PTY session for each `TerminalSpec` in
/// `project.terminals[]` order (spec §6.2). A terminal whose shell fails
/// to spawn (e.g. a WSL distro that was uninstalled since last run) is
/// logged and dropped from `AppState` rather than aborting the whole
/// restore — `initial_dirty` (the returned `bool`) tells `App::new`
/// whether to persist that pruned state right away.
#[allow(clippy::too_many_arguments)]
pub(super) fn restore_from_workspace(
    ws: WorkspaceState,
    wake: Option<noriba_pty::WakeFn>,
    cols: u16,
    rows: u16,
    defaults: TerminalDefaults,
    integration_enabled: bool,
    hook_dir: Option<&Path>,
    lang: Option<&str>,
    include_pty_output: bool,
    env_base: Option<&SessionEnvBase>,
) -> Result<(AppState, HashMap<TerminalId, Session>, bool), AppError> {
    let mut state = AppState::from_workspace(&ws);
    let mut sessions = HashMap::new();

    // Collect failed spec ids and remove them after the walk — mutating
    // `state.projects` while iterating it above is awkward.
    let mut failed: Vec<TerminalId> = Vec::new();
    for project in &state.projects {
        for spec in &project.terminals {
            let (pty_spec, init) = pty_spec_for(
                spec,
                cols,
                rows,
                integration_enabled,
                hook_dir,
                lang,
                env_base,
            );
            match spawn_session(
                pty_spec,
                init,
                wake.clone(),
                cols,
                rows,
                defaults,
                include_pty_output,
            ) {
                Ok(session) => {
                    sessions.insert(spec.id, session);
                }
                Err(e) => {
                    // v0.5.23 (#124): name the console host so a machine that
                    // refuses to run the bundled OpenConsole.exe can be told
                    // apart (NORIBA_INBOX_CONPTY=1 is the way out).
                    #[cfg(windows)]
                    let console_host = format!("{:?}", noriba_pty::conpty::active_host());
                    #[cfg(not(windows))]
                    let console_host = String::from("openpty");
                    tracing::warn!(
                        terminal_id = %spec.id.into_uuid(),
                        shell = ?spec.shell,
                        error = %e,
                        console_host = %console_host,
                        "restore: failed to spawn shell for persisted terminal; skipping"
                    );
                    failed.push(spec.id);
                }
            }
        }
    }
    let partial_failure = !failed.is_empty();
    for tid in failed {
        state.close_terminal(tid);
    }

    if let Some(tid) = state.active_terminal {
        state.ensure_preview_visible(tid);
    }

    let session_count: usize = state.projects.iter().map(|p| p.terminals.len()).sum();
    tracing::info!(
        projects = state.projects.len(),
        sessions = session_count,
        "workspace restored"
    );

    Ok((state, sessions, partial_failure))
}

/// No persisted workspace: seed the single default ("General") project
/// and spawn one terminal for it, using `cli_shell` (the `--shell` flag)
/// when given, else the config file's `[shell]` default. Always reports
/// `initial_dirty = true` so `App::new` persists this freshly-seeded
/// state on the very first save tick rather than waiting for the user to
/// mutate something.
#[allow(clippy::too_many_arguments)]
pub(super) fn first_run(
    cli_shell: Option<ShellChoice>,
    config: &Config,
    wake: Option<noriba_pty::WakeFn>,
    cols: u16,
    rows: u16,
    defaults: TerminalDefaults,
    integration_enabled: bool,
    hook_dir: Option<&Path>,
    lang: Option<&str>,
    include_pty_output: bool,
    env_base: Option<&SessionEnvBase>,
) -> Result<(AppState, HashMap<TerminalId, Session>, bool), AppError> {
    let (mut state, pid) = AppState::seeded();
    let shell = cli_shell.unwrap_or_else(|| ShellChoice::from_config(config));
    let (spec, pty_spec, init) = first_run_launch(
        shell,
        cols,
        rows,
        integration_enabled,
        hook_dir,
        lang,
        env_base,
    );
    let session = spawn_session(
        pty_spec,
        init,
        wake,
        cols,
        rows,
        defaults,
        include_pty_output,
    )?;
    let tid = spec.id;
    state
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("seeded() always returns the id of its own project")
        .terminals
        .push(spec);
    state.active_terminal = Some(tid);
    let mut sessions = HashMap::new();
    sessions.insert(tid, session);
    Ok((state, sessions, true))
}

/// A workspace shaped exactly like `AppState::seeded()` (one default
/// "General" project, zero terminals, no active terminal) but expressed
/// as a `WorkspaceState` so headless test constructors can drive
/// `from_parts` through the `restore_from_workspace` path instead of
/// `first_run`, which would spawn a real shell process. Built via the
/// real `AppState -> WorkspaceState` snapshot conversion rather than a
/// hand-rolled literal, so it can never drift from what `seeded()`
/// actually produces.
pub(super) fn seeded_test_workspace() -> WorkspaceState {
    let (state, _pid) = AppState::seeded();
    crate::state::persist::snapshot(&state)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::path::{Path, PathBuf};

    use noriba_config::workspace_io::{self, WorkspacePath};

    use super::pty_spec_for;
    use crate::state::app_state::AppState;
    use crate::state::ids::TerminalId;
    use crate::state::persist::snapshot;
    use crate::state::project::{TerminalSpec, TerminalStatus};
    use crate::state::shell_choice::ShellChoice;

    /// QA SHELL-009 (restart half): a login-shell cwd with a space, '%'
    /// and Japanese survives the workspace file and is the cwd of the
    /// launch `restore_from_workspace` builds for it — decoded, as a plain
    /// path (never `%20` / `%E6...`), with and without integration.
    #[test]
    fn restored_login_shell_launch_starts_in_the_persisted_cwd() {
        let cwd = PathBuf::from("/Users/me/qa dir/日本語/100%");
        let (mut state, pid) = AppState::seeded();
        let tid = TerminalId::new();
        state
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap()
            .terminals
            .push(TerminalSpec {
                id: tid,
                shell: ShellChoice::LoginShell,
                name: "100%".into(),
                cwd: Some(cwd.clone()),
                status: TerminalStatus::Alive,
                profile_id: None,
                command: None,
            });
        state.active_terminal = Some(tid);

        let dir = tempfile::TempDir::new().unwrap();
        let path = WorkspacePath {
            file: dir.path().join("workspace.toml"),
        };
        workspace_io::save_atomic(&path, &snapshot(&state)).unwrap();
        let restored = AppState::from_workspace(&workspace_io::load(&path).expect("loads"));
        let spec = restored.find_terminal(tid).expect("terminal restored");
        assert!(matches!(spec.shell, ShellChoice::LoginShell));

        for (integration, hook) in [(true, Some(Path::new("/hook"))), (false, None)] {
            let (pty, _) = pty_spec_for(spec, 80, 24, integration, hook, None, None);
            assert_eq!(pty.cwd.as_deref(), Some(cwd.as_path()), "{integration}");
        }
    }
}
