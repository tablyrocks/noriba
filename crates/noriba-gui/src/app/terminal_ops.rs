//! Terminal (session) lifecycle: spawn, close, reconnect, crash reap,
//! scrollback navigation, and the project/terminal cycling used by
//! `Ctrl+Shift+←/→` and `Alt+1..9`.

use noriba_config::Profile;
use noriba_config::crash_report::ActionKind;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use noriba_pty::{NativePty, Pty, PtySpec};

use crate::session::Session;
use crate::state::app_state::ToastItem;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::modal::Modal;
use crate::state::project::{TerminalSpec, TerminalStatus};
use crate::state::shell_choice::{ShellChoice, ShellInit};
use crate::widget_id::NewTerminalShell;

use super::{App, AppError, FakeSpawn, spawn_session};

impl App {
    /// Test-only (v0.4.18 C2b): route every later spawn / Reconnect through FakePty.
    /// Turned on after `from_parts`, so it is safe only because the test
    /// boots seed a workspace with no terminals (nothing spawned before it).
    #[doc(hidden)]
    pub fn enable_fake_spawn_for_test(&mut self) {
        self.fake_spawns.get_or_insert_with(Vec::new);
    }

    /// Test-only: the launches the fake spawn seam intercepted.
    #[doc(hidden)]
    pub fn test_fake_spawns(&self) -> &[FakeSpawn] {
        self.fake_spawns.as_deref().unwrap_or(&[])
    }

    /// Record `pty_spec` as an intercepted launch and return its new
    /// `FakePty`; `None` when the seam is off.
    fn push_fake_spawn(
        &mut self,
        pty_spec: &PtySpec,
    ) -> Option<std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>> {
        let spawns = self.fake_spawns.as_mut()?;
        let fake = std::sync::Arc::new(std::sync::Mutex::new(noriba_pty::FakePty::new()));
        spawns.push(FakeSpawn {
            exe: pty_spec.exe.clone(),
            args: pty_spec.args.clone(),
            cwd: pty_spec.cwd.clone(),
            env: pty_spec.env.clone(),
            pty: fake.clone(),
        });
        Some(fake)
    }

    /// The fake session for `pty_spec`, when the seam is on.
    fn fake_session(&mut self, pty_spec: &PtySpec, cols: u16, rows: u16) -> Option<Session> {
        let fake = self.push_fake_spawn(pty_spec)?;
        Some(Session::with_defaults(
            crate::session::fake_pty_box(fake),
            cols,
            rows,
            self.terminal_defaults,
        ))
    }

    /// v0.5.0-mac.5a: the launch a running `App` builds for `shell`. Both
    /// `spawn_terminal` and `reconnect_terminal` go through here, so a
    /// reconnected session gets exactly the argv + env (`ZDOTDIR`,
    /// `NORIBA_USER_ZDOTDIR`, `NORIBA_BASH_LOGIN`, `TERM_PROGRAM`, `LANG`) its
    /// first spawn got: the same `App.hook_dir` and the same composed
    /// integration flag. `#[doc(hidden)] pub` for the reconnect test.
    #[doc(hidden)]
    pub fn launch_spec(
        &self,
        shell: &ShellChoice,
        cols: u16,
        rows: u16,
        restore_cwd: Option<&Path>,
    ) -> (PtySpec, ShellInit) {
        let integration_enabled = crate::cli::compose_integration_enabled(
            self.settings.shell_integration.enabled,
            self.cli.no_shell_integration,
        );
        shell.to_pty_spec(
            cols,
            rows,
            restore_cwd,
            integration_enabled,
            crate::shell_integration::hook_dir_if_complete(self.hook_dir.as_deref()),
            self.lang.as_deref(),
        )
    }

    /// The launch `reconnect_terminal(tid)` uses: `tid`'s own shell and cwd
    /// at its session's current grid size (80x24 without a session).
    /// `None` when `tid` is unknown.
    #[doc(hidden)]
    pub fn reconnect_launch_spec(&self, tid: TerminalId) -> Option<(PtySpec, ShellInit)> {
        let spec = self.state.find_terminal(tid)?;
        let (cols, rows) = self
            .sessions
            .get(&tid)
            .map(|s| (s.cols(), s.rows()))
            .unwrap_or((80, 24));
        let (mut pty_spec, init) = self.launch_spec(&spec.shell, cols, rows, spec.cwd.as_deref());
        // Same id, same env as the first spawn.
        self.session_env(&mut pty_spec, tid, &spec.shell);
        Some((pty_spec, init))
    }

    /// Add the viewer environment (spec §6.2) for terminal `tid` running
    /// `shell`. A no-op without an IPC server.
    pub(crate) fn session_env(&self, spec: &mut PtySpec, tid: TerminalId, shell: &ShellChoice) {
        crate::viewer::session_env::apply_for_shell(spec, tid, shell, self.viewer_env.as_ref());
    }

    /// Spawn a new terminal running `shell`: build its `ShellChoice` +
    /// `PtySpec`, launch the ConPTY, register a `Session`, attach its
    /// `TerminalSpec` to the active project, and make it the active
    /// terminal (spec §5.5) — mirrors what `App::new` does for the
    /// startup terminal, just triggered from a `[+ PS7]`-style sidebar
    /// button instead of process start. Falls back to an 80x24 grid when
    /// there is no active session to inherit dimensions from (e.g. every
    /// terminal has been closed).
    pub fn spawn_terminal(&mut self, shell: NewTerminalShell) -> Result<TerminalId, AppError> {
        let shell_choice = ShellChoice::from_new_shell(shell);
        let (cols, rows) = self
            .active_session()
            .map(|s| (s.cols(), s.rows()))
            .unwrap_or((80, 24));

        // Task 5: reuses the free-function wake-closure + spawn helper that
        // `restore_from_workspace` / `first_run` also call, instead of
        // duplicating it here. v0.5.0-mac.5a: the launch itself comes from
        // `launch_spec`, shared with `reconnect_terminal`.
        let tid = TerminalId::new();
        let (mut pty_spec, init) = self.launch_spec(&shell_choice, cols, rows, None);
        self.session_env(&mut pty_spec, tid, &shell_choice);
        let spec = TerminalSpec::plant_with_id(tid, shell_choice.clone(), pty_spec.cwd.clone());
        debug_assert!(
            !self.sessions.contains_key(&tid),
            "fresh TerminalId collided with an existing session"
        );

        // Same wake-fallback rule as `reconnect_terminal`: prefer the
        // startup `WakeFn` (always `Some` outside of headless test
        // constructors), else build a fresh one from the current window.
        let wake = self
            .wake_fn
            .clone()
            .unwrap_or_else(|| self.window().make_wake_fn());
        let session = match self.fake_session(&pty_spec, cols, rows) {
            Some(session) => session,
            None => spawn_session(
                pty_spec,
                init,
                Some(wake),
                cols,
                rows,
                self.terminal_defaults,
                self.settings.crash_diagnostics.include_pty_output,
            )?,
        };

        let active_pid = self.state.active_project;
        if let Some(project) = self
            .state
            .projects
            .iter_mut()
            .find(|p| Some(p.id) == active_pid)
        {
            project.terminals.push(spec);
        }

        self.sessions.insert(tid, session);
        self.note_wsl_distro(tid, &shell_choice);
        let prev_active = self.state.active_terminal;
        self.state.set_active_terminal(tid);
        self.start_gradient_transition(prev_active, self.state.active_terminal);
        self.mark_dirty();
        // Task 10: record the shell choice. Task 19's integration test verifies
        // this recording end-to-end. mark_dirty() already queued workspace
        // persistence; mark_settings_dirty() below persists it into
        // settings.toml too, so a fresh launch's Ctrl+Shift+T preselects the
        // same shell.
        self.state.last_spawned_shell = Some(shell);
        self.mark_settings_dirty();
        self.refresh_blink_tick_awake(); // NEW (v0.4.7)
        Ok(tid)
    }

    /// The launch for `profile` (spec §7.1). A plain-shell profile
    /// (`command == None`) is exactly the legacy launch, `launch_spec`: UTF-8
    /// console, `-NoExit`, the shell integration hook (OSC 7 / 133), the
    /// profile's WSL distro. An agent profile runs its command inside the
    /// shell instead and exits with it (`agent_pty_spec`).
    #[doc(hidden)]
    pub fn profile_launch_spec(
        &self,
        profile: &Profile,
        cols: u16,
        rows: u16,
    ) -> (ShellChoice, PtySpec, ShellInit) {
        let shell = crate::state::persist::shell_from_persisted(&profile.shell);
        let (spec, init) = match profile.command.as_deref() {
            None => self.launch_spec(&shell, cols, rows, None),
            Some(command) => (
                agent_pty_spec(&shell, command, cols, rows, None),
                ShellInit::None,
            ),
        };
        (shell, spec, init)
    }

    /// Spawn a new terminal session configured from a launch profile (spec §4).
    ///
    /// Allocates a new `TerminalSpec` with `profile.name`, `profile.id`, and
    /// `profile.command`, launches the shell via `profile_launch_spec`, and
    /// attaches the session to `project_id`. Records the shell kind as
    /// `last_spawned_shell` like `spawn_terminal` does.
    pub fn spawn_terminal_with_profile(
        &mut self,
        project_id: ProjectId,
        profile: &Profile,
    ) -> Result<TerminalId, AppError> {
        let (cols, rows) = self
            .active_session()
            .map(|s| (s.cols(), s.rows()))
            .unwrap_or((80, 24));

        let tid = TerminalId::new();
        let (shell_choice, mut pty_spec, init) = self.profile_launch_spec(profile, cols, rows);
        self.session_env(&mut pty_spec, tid, &shell_choice);

        let spec = TerminalSpec {
            id: tid,
            shell: shell_choice.clone(),
            name: profile.name.clone(),
            cwd: pty_spec.cwd.clone(),
            status: TerminalStatus::Alive,
            profile_id: Some(profile.id),
            command: profile.command.clone(),
        };
        debug_assert!(
            !self.sessions.contains_key(&tid),
            "fresh TerminalId collided with an existing session"
        );

        let wake = self
            .wake_fn
            .clone()
            .unwrap_or_else(|| self.window().make_wake_fn());
        let session = match self.fake_session(&pty_spec, cols, rows) {
            Some(session) => session,
            None => spawn_session(
                pty_spec,
                init,
                Some(wake),
                cols,
                rows,
                self.terminal_defaults,
                self.settings.crash_diagnostics.include_pty_output,
            )?,
        };

        if let Some(project) = self.state.projects.iter_mut().find(|p| p.id == project_id) {
            project.terminals.push(spec);
        } else if let Some(project) = self.state.projects.first_mut() {
            project.terminals.push(spec);
        }

        self.sessions.insert(tid, session);
        self.note_wsl_distro(tid, &shell_choice);
        let prev_active = self.state.active_terminal;
        self.state.set_active_terminal(tid);
        self.start_gradient_transition(prev_active, self.state.active_terminal);
        self.mark_dirty();
        self.state.last_spawned_shell = Some(shell_choice.to_new_shell());
        self.mark_settings_dirty();
        self.refresh_blink_tick_awake();
        Ok(tid)
    }

    /// Reconnect terminal `tid` by spawning a new shell process and attaching
    /// it to the existing session (v0.4.2).
    pub fn reconnect_terminal(&mut self, tid: TerminalId) -> Result<(), AppError> {
        let Some((pty_spec, init)) = self.reconnect_launch_spec(tid) else {
            return Ok(());
        };
        if let Some(fake) = self.push_fake_spawn(&pty_spec) {
            self.reconnect_terminal_with_pty(tid, crate::session::fake_pty_box(fake));
            return Ok(());
        }
        let wake = self
            .wake_fn
            .clone()
            .unwrap_or_else(|| self.window().make_wake_fn());
        let mut pty = NativePty::spawn_with_wake(pty_spec, Some(wake))?;
        if let ShellInit::SendBytes(bytes) = init
            && let Err(e) = pty.write(&bytes)
        {
            tracing::warn!(target: "noriba", "cwd hook install failed: {e:?}");
        }
        self.reconnect_terminal_with_pty(tid, Box::new(pty));
        Ok(())
    }

    /// Reconnect terminal `tid` with a provided PTY implementation,
    /// transitioning status back to `Alive` and focusing the terminal (v0.4.2).
    pub fn reconnect_terminal_with_pty(&mut self, tid: TerminalId, new_pty: Box<dyn Pty>) {
        if let Some(shell) = self.state.find_terminal(tid).map(|t| t.shell.clone()) {
            self.note_wsl_distro(tid, &shell);
        }
        if let Some(session) = self.sessions.get_mut(&tid) {
            session.reconnect(new_pty);
        }
        self.state.attention.remove(&tid);
        // The new shell's exit, if any, starts its own grace period.
        self.exit_pending_since.remove(&tid);
        if let Some(spec) = self.state.find_terminal_mut(tid) {
            spec.status = TerminalStatus::Alive;
        }
        let prev_active = self.state.active_terminal;
        self.state.set_active_terminal(tid);
        self.start_gradient_transition(prev_active, self.state.active_terminal);
        self.mark_dirty();
    }

    /// Push a `Modal::close_terminal` confirmation for `tid` instead of
    /// tearing it down directly — `commit_destructive_action` calls
    /// `close_terminal` once the user confirms.
    pub(super) fn request_close_terminal(&mut self, tid: TerminalId) {
        if self.state.is_remote(tid) {
            tracing::debug!("close requested for a remote terminal: ignored");
            return;
        }
        let name = self.close_terminal_display_name(tid);
        self.push_modal(Modal::close_terminal(tid, name));
    }

    /// Resolve the name shown in the CloseTerminal modal for `tid` via
    /// `TerminalSpec::display_name` (spec §5.4) so the prompt reads
    /// `Close "PowerShell 7"?` rather than the generic `Close "shell"?`
    /// we used to emit.
    fn close_terminal_display_name(&self, tid: TerminalId) -> String {
        self.state
            .projects
            .iter()
            .flat_map(|p| &p.terminals)
            .find(|t| t.id == tid)
            .map(|t| t.display_name())
            .unwrap_or_else(|| "shell".to_string())
    }

    /// Make `tid` the active terminal, updating AppState, starting the
    /// gradient transition for the active terminal bar, and marking dirty.
    pub fn set_active_terminal(&mut self, tid: TerminalId) {
        let prev_active = self.state.active_terminal;
        self.state.set_active_terminal(tid);
        self.action_history.push(ActionKind::TerminalSwitch {
            tid: format!("{tid:?}"),
        });
        self.start_gradient_transition(prev_active, self.state.active_terminal);
        self.mark_dirty();
    }

    /// Close terminal `tid`: drop its `Session` (which drops the PTY —
    /// killing the reader thread and, via ConPTY teardown, the shell
    /// process) and let `AppState::close_terminal` pick the next active
    /// terminal (right neighbour, then left, then `None`; spec §5.5).
    /// `AppState::close_terminal` already updates `active_terminal`
    /// itself, so there is nothing else to reconcile here.
    pub fn close_terminal(&mut self, tid: TerminalId) {
        // A remote terminal belongs to its host; the peer's own list drops it.
        if self.state.is_remote(tid) {
            tracing::debug!("close_terminal called for a remote terminal: ignored");
            return;
        }
        let was_active = self.state.active_terminal == Some(tid);
        self.sessions.remove(&tid);
        self.wsl_distros.remove(&tid);
        self.mirror_terminal_left(tid);
        for host in self.messaging.values_mut() {
            let _ = host.leave(tid);
        }
        let watched = self.viewer_watched_generations();
        self.state.close_terminal(tid);
        self.viewer_unwatch_gone(&watched);
        // Only the active terminal's bar needs a hand-off — closing a
        // background card (spec §5.5) never touches `active_terminal`,
        // so its (nonexistent) bar has nothing to fade.
        if was_active {
            self.start_gradient_transition(Some(tid), self.state.active_terminal);
        }
        self.mark_dirty();
        self.refresh_blink_tick_awake(); // NEW (v0.4.7)
    }

    /// Reap any session whose shell has exited since the last frame (v0.4.2).
    /// Clean exits (exit_status.success == true) immediately close the terminal.
    /// Abnormal exits transition the terminal to `TerminalStatus::Dead` and push
    /// a crash recovery toast notification.
    ///
    /// A session that closed or turned Dead this call forces the next
    /// frame full (`FramePolicy`, v0.5.0-mac.5b). A Dead session stays in
    /// `sessions` (not alive) but is skipped on later calls, so it does
    /// not force every later frame. Returns whether any session closed or
    /// turned Dead (v0.5.10: such a frame is never left undrawn).
    pub fn reap_exited_sessions(&mut self) -> bool {
        let mut changed = false;
        let exited: Vec<(TerminalId, Option<noriba_pty::ProcessExitStatus>)> = self
            .sessions
            .iter()
            .filter(|(_, session)| !session.is_alive())
            .map(|(tid, session)| (*tid, session.exit_status()))
            .collect();

        let now = std::time::Instant::now();
        // Forget sessions that are alive again (Reconnect) or gone, so a
        // later exit starts its own grace period.
        self.exit_pending_since
            .retain(|tid, _| exited.iter().any(|(t, _)| t == tid));
        for (tid, exit_status) in exited {
            // v0.5.0-mac.5b QA: the reader can report EOF before the child
            // waiter has recorded the status; wait for it (see `exit_reap`).
            let dead_since = *self.exit_pending_since.entry(tid).or_insert(now);
            let exit_status = match super::exit_reap::exit_decision(exit_status, dead_since, now) {
                super::exit_reap::ExitDecision::Wait => continue,
                super::exit_reap::ExitDecision::Close => {
                    self.close_terminal(tid);
                    changed = true;
                    continue;
                }
                super::exit_reap::ExitDecision::Dead(status) => status,
            };
            if let Some(spec) = self.state.find_terminal_mut(tid)
                && spec.status == TerminalStatus::Alive
            {
                let (exit_code, signal) = match exit_status {
                    Some(st) => (st.code, st.signal),
                    None => (None, None),
                };
                spec.status = TerminalStatus::Dead {
                    exit_code,
                    signal: signal.clone(),
                };
                let terminal_name = spec.display_name();
                self.state.attention.remove(&tid);
                self.state.push_toast(ToastItem::SessionCrash {
                    terminal_id: tid,
                    terminal_name,
                    exit_code,
                    signal,
                });
                self.mark_dirty();
                changed = true;
            }
        }
        self.frame_policy.note_changes(false, changed);
        changed
    }

    /// Routed from `App::render`'s per-frame reap of exited sessions.
    /// Identical to `close_terminal` — shell EOF takes exactly the same
    /// path as clicking a PreviewCard's ✕ — and idempotent when `tid`
    /// was already removed (e.g. the user closed it manually the same
    /// frame the shell happened to exit).
    pub fn terminal_exited(&mut self, tid: TerminalId) {
        self.close_terminal(tid);
    }

    /// Whether terminal `tid` exists in `AppState`.
    pub fn has_terminal(&self, tid: TerminalId) -> bool {
        self.state.find_terminal(tid).is_some()
    }

    /// Status of terminal `tid` in `AppState`, if present.
    pub fn terminal_status(&self, tid: TerminalId) -> Option<TerminalStatus> {
        self.state.find_terminal(tid).map(|t| t.status.clone())
    }

    /// Active crash recovery toast notifications.
    pub fn toasts(&self) -> &[ToastItem] {
        &self.state.toasts
    }

    /// The currently active terminal id, if any.
    pub fn active_terminal(&self) -> Option<TerminalId> {
        self.state.active_terminal
    }

    /// Insert a test session directly into `self.sessions`.
    #[doc(hidden)]
    pub fn insert_test_session(&mut self, tid: TerminalId, session: Session) {
        self.sessions.insert(tid, session);
    }

    /// Simulate a shell exit for `tid` and immediately invoke `reap_exited_sessions`.
    #[doc(hidden)]
    pub fn simulate_session_exit(&mut self, tid: TerminalId, code: Option<u32>, success: bool) {
        self.simulate_session_exit_status(
            tid,
            noriba_pty::ProcessExitStatus {
                code,
                success,
                signal: None,
            },
        );
    }

    /// Like `simulate_session_exit`, with a full `ProcessExitStatus`
    /// (v0.5.0-mac.5a: lets tests inject a signal death).
    #[doc(hidden)]
    pub fn simulate_session_exit_status(
        &mut self,
        tid: TerminalId,
        status: noriba_pty::ProcessExitStatus,
    ) {
        let mut fake_pty = noriba_pty::FakePty::new();
        fake_pty.kill();
        fake_pty.set_exit_status(Some(status));
        if let Some(session) = self.sessions.get_mut(&tid) {
            session.replace_pty(Box::new(fake_pty));
        } else {
            let session =
                Session::with_defaults(Box::new(fake_pty), 80, 24, self.terminal_defaults);
            self.sessions.insert(tid, session);
        }
        self.reap_exited_sessions();
    }

    /// The order `Ctrl+Shift+Up/Down` (and Previous / Next Project) step
    /// through: the display order, so Down always lands on the row below.
    pub fn project_cycle_order(&self) -> Vec<ProjectId> {
        self.state.projects.iter().map(|p| p.id).collect()
    }

    /// The projects in most-recently-used order (newest first). Projects missing from
    /// `AppState::project_mru` are appended in display order, and ids of
    /// deleted projects are skipped.
    pub fn project_mru(&self) -> Vec<ProjectId> {
        let mut order: Vec<ProjectId> = self
            .state
            .project_mru
            .iter()
            .copied()
            .filter(|pid| self.state.projects.iter().any(|p| p.id == *pid))
            .collect();
        for p in &self.state.projects {
            if !order.contains(&p.id) {
                order.push(p.id);
            }
        }
        order
    }

    /// Delegates to `AppState::cycle_step`. Task 16 calls this on each
    /// Ctrl+Shift+←/→ press while cycling. Does NOT mark the workspace
    /// dirty — the MRU write is deferred to `commit_cycle_mru`.
    ///
    /// When cycling switches to a project whose first terminal differs
    /// from the pre-cycle active terminal, kick off the gradient
    /// transition on the PreviewCard's active-indicator bar so the
    /// keyboard cycle stays 3-way-synced (mirrors the mouse-click path
    /// in `dispatch(WidgetAction::SelectTerminal)`).
    pub fn cycle_step(&mut self, pid: ProjectId) {
        let prev_active_terminal = self.state.active_terminal;
        self.state.cycle_step(pid);
        if prev_active_terminal != self.state.active_terminal {
            self.start_gradient_transition(prev_active_terminal, self.state.active_terminal);
        }
    }

    /// Task 17 calls this on WM_KEYUP (Ctrl release) to flush the cycle:
    /// promotes the current `active_project` to MRU front and marks the
    /// workspace dirty (the MRU itself is not saved; the extra save is
    /// harmless). Guarded no-op when
    /// no active project (unreachable in practice — the default seed
    /// guarantees at least one).
    // Not unit-tested at App level (matches existing App-mutator
    // convention); Task 19's integration test verifies the end-to-end
    // MRU commit through the Runner path.
    pub fn commit_cycle_mru(&mut self) {
        if let Some(pid) = self.state.active_project {
            self.state.touch_project_mru(pid);
            self.mark_dirty();
        }
    }

    /// Shift the viewport `rows` rows in the scrollback direction (positive)
    /// or back toward live (negative). Called from the mouse-wheel path in
    /// `Runner::on_wheel`. Returns whether the viewport actually moved.
    pub fn scroll_by(&mut self, rows: i32) -> bool {
        self.active_session_mut()
            .is_some_and(|session| session.scroll_by(rows))
    }

    /// Update the cached "lines per wheel notch" — called by the
    /// Runner at startup and whenever `WM_SETTINGCHANGE` reports the
    /// mouse setting has changed. The `App` itself is OS-agnostic; the
    /// actual `SPI_GETWHEELSCROLLLINES` read lives in `window.rs`.
    /// Clamps to `>= 1` so a bogus 0 never disables scrolling silently.
    pub fn set_scroll_lines(&mut self, lines: u32) {
        self.cached_scroll_lines = lines.max(1);
    }

    /// Scroll one visible screen upward into history. Bound to
    /// Shift+PageUp in the GUI.
    pub fn scroll_page_up(&mut self) {
        if let Some(session) = self.active_session_mut() {
            let rows = session.rows() as i32;
            session.scroll_by(rows);
        }
    }

    /// Scroll one visible screen back toward live. Bound to Shift+PageDown
    /// in the GUI.
    pub fn scroll_page_down(&mut self) {
        if let Some(session) = self.active_session_mut() {
            let rows = session.rows() as i32;
            session.scroll_by(-rows);
        }
    }

    /// Snap directly back to the live tail, ignoring any current offset.
    #[allow(dead_code)] // reserved for a future explicit "jump to end" shortcut
    pub fn scroll_to_live(&mut self) {
        if let Some(session) = self.active_session_mut() {
            session.scroll_to_live();
        }
    }

    /// Whether the viewport is currently showing history. `App::render`
    /// consults this to hide the cursor while scrolled — matching Windows
    /// Terminal / iTerm behaviour.
    #[allow(dead_code)] // App::render currently reaches through session directly; kept for future callers
    pub fn is_scrolled(&self) -> bool {
        self.active_session()
            .map(|s| s.is_scrolled())
            .unwrap_or(false)
    }
}

/// Build the `PtySpec` for an AI agent profile: run `command` inside
/// `shell` and exit with it (spec §7.1), so a clean exit closes the tab via
/// `exit_reap` and a failure leaves the dead tab with its output. No shell
/// integration hook is installed: the agent owns the screen, there is no
/// prompt to mark, and Claude Code reports its status over OSC 7501 by
/// itself. `cwd` is where the command starts (`--cd` for WSL, whose
/// `PtySpec.cwd` must stay `None` like the legacy launch).
pub fn agent_pty_spec(
    shell: &ShellChoice,
    command: &str,
    cols: u16,
    rows: u16,
    cwd: Option<PathBuf>,
) -> PtySpec {
    match shell {
        ShellChoice::PowerShell7 => PtySpec {
            exe: PathBuf::from("pwsh.exe"),
            args: crate::state::shell_choice::powershell_agent_args(command),
            cols,
            rows,
            cwd,
            env: Vec::new(),
        },
        ShellChoice::PowerShell5 => PtySpec {
            exe: PathBuf::from("powershell.exe"),
            args: crate::state::shell_choice::powershell_agent_args(command),
            cols,
            rows,
            cwd,
            env: Vec::new(),
        },
        ShellChoice::Wsl { distribution } => {
            let mut args: Vec<OsString> = Vec::new();
            // `--cd` first, `-d` second: same ordering rule as `to_pty_spec`.
            if let Some(p) = &cwd {
                args.push("--cd".into());
                args.push(p.as_os_str().to_os_string());
            }
            if let Some(d) = distribution {
                args.push("-d".into());
                args.push(d.into());
            }
            args.push("--".into());
            args.push(command.into());
            PtySpec {
                exe: PathBuf::from("wsl.exe"),
                args,
                cols,
                rows,
                cwd: None,
                env: Vec::new(),
            }
        }
        ShellChoice::LoginShell => PtySpec {
            exe: crate::state::login_shell::current_login_shell(),
            args: vec!["-l".into(), "-c".into(), command.into()],
            cols,
            rows,
            cwd,
            env: Vec::new(),
        },
    }
}
