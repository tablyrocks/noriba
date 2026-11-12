//! Per-frame reconciliation between live PTY/session state and
//! `AppState`: OSC 0/2 titles, OSC 7 cwd, and the bell-notification
//! dispatch matrix. Also hosts the small `Window`-delegating
//! convenience methods (`window`, `play_bell_sound`, `flash_taskbar`,
//! `is_window_active`) that `sync_bell_events` leans on heavily.

use std::time::{Duration, Instant, SystemTime};

use noriba_terminal::{SYNC_OUTPUT_TIMEOUT_MS, ShellIntegrationEvent};

use crate::platform::Window;
use crate::session::Session;
use crate::state::ids::TerminalId;
use crate::state::session_status::{CommandRecord, ExitInfo, RunBy, SessionStatus};

use super::{App, BellFlashAnim, BellStyle, evaluate_bell_dispatch};

/// Whether the terminal is inside an active `?2026` synchronized update
/// block whose watchdog has not yet expired at `now`. Extracted as a free
/// function (rather than an `App` method) so `App::render` can call it
/// while still holding a direct field borrow of the active `Session` —
/// see the comment at the top of `App::render`.
pub(super) fn should_skip_paint(session: &Session, now: Instant) -> bool {
    let so = session.terminal().sync_output();
    so.started_at().is_some()
        && !so.watchdog_expired_at(now, Duration::from_millis(SYNC_OUTPUT_TIMEOUT_MS))
}

impl App {
    /// Copy each session's live OSC 0/2 title into its owning
    /// `TerminalSpec.name`. Runs once per frame, right after the pump loop,
    /// so the sidebar list, `PreviewCard` label, and
    /// `MainTerminalContainer` name pill — which all read `TerminalSpec.name`
    /// rather than reaching into `sessions` themselves — reflect a shell's
    /// `title myshell` (or WSL `printf '\e]0;...\a'`) within one frame.
    /// Snapshots `(TerminalId, title)` pairs first because `sessions` and
    /// `state.projects` need to be borrowed independently: the lookup walks
    /// `&self.sessions` while the write walks `&mut self.state.projects`.
    pub(super) fn sync_terminal_names(&mut self) {
        // Collect newly-emitted titles from sessions. Using `take_title_update`
        // ensures that title changes are event-driven: emitting the same title
        // after a cwd change (e.g. user running `$Host.UI.RawUI.WindowTitle = "foo"`
        // again) successfully updates `spec.name`, while idle frames do not
        // clobber cwd-derived names. Path-like executable titles (e.g. `pwsh.exe`)
        // are suppressed via `is_pathlike_title`.
        let updates: Vec<(TerminalId, String)> = self
            .sessions
            .iter_mut()
            .filter_map(|(tid, session)| {
                let title = session.take_title_update()?;
                if title.is_empty() || crate::cwd_sync::is_pathlike_title(&title) {
                    return None;
                }
                if crate::cwd_sync::is_fixed_prompt_title(&title)
                    && session.last_synced_title() == Some(&title)
                {
                    return None;
                }
                Some((*tid, title))
            })
            .collect();

        let mut changed = false;
        for (tid, title) in &updates {
            if let Some(session) = self.sessions.get_mut(tid) {
                session.set_last_synced_title(Some(title.clone()));
            }
            for project in &mut self.state.projects {
                if let Some(spec) = project.terminals.iter_mut().find(|s| s.id == *tid) {
                    if spec.name != *title {
                        spec.name = title.clone();
                        changed = true;
                    }
                    break;
                }
            }
        }
        if changed {
            self.mark_dirty();
        }
    }

    /// Mirror `Session::observed_cwd` into `TerminalSpec.cwd` once per
    /// frame. Same shape as `sync_terminal_names` but for OSC 7 payloads.
    /// A cwd update marks the workspace dirty so P4's debounced save
    /// picks it up. WSL emits OSC 7 twice per prompt (bracketed-paste
    /// redraw side effect — see spike §6), so the `spec.cwd != new_cwd`
    /// guard short-circuits the redundant write.
    ///
    /// The actual comparison/update logic lives in
    /// `crate::cwd_sync::sync_terminal_cwds` so it can be exercised
    /// from an integration test without constructing a full `App`.
    pub(super) fn sync_terminal_cwds(&mut self) {
        if crate::cwd_sync::sync_terminal_cwds(&self.sessions, &mut self.state.projects) {
            self.mark_dirty();
        }
    }

    /// Window handle wrapper for notification and window state APIs.
    /// Returns an owned clone rather than a reference — some callers
    /// (e.g. `modal_ops.rs`) mutably borrow `self.state` right after
    /// getting this back. `.clone()` (not a plain copy) is deliberate:
    /// Windows' `Window` is `Copy`, but macOS's wraps a `RedrawScheduler`
    /// `Arc` and is `Clone`-only, so this one call must work for both.
    #[allow(clippy::clone_on_copy)]
    pub fn window(&self) -> Window {
        self.window.clone()
    }

    /// Play the system default beep sound asynchronously.
    pub fn play_bell_sound(&self) {
        self.window().play_bell_sound();
    }

    /// Flash the window taskbar entry until the window becomes active.
    pub fn flash_taskbar(&self) {
        self.window().flash_taskbar();
    }

    /// Whether this window is currently active (in foreground and not minimized).
    pub fn is_window_active(&self) -> bool {
        self.window().is_window_active()
    }

    /// Drain every session's BELs once per frame (v0.4.23: shared by the
    /// attention tracker and the bell dispatch).
    pub(super) fn take_session_bells(&mut self) -> Vec<(TerminalId, u64)> {
        let mut session_bells = Vec::with_capacity(self.sessions.len());
        for (tid, session) in &mut self.sessions {
            let bells = session.take_bell_events();
            if bells > 0 {
                tracing::debug!(tid = ?tid, count = bells, "BEL received");
                session_bells.push((*tid, bells));
            }
        }
        session_bells
    }

    /// Drain bell events from all sessions and dispatch feedback according to the 2x2 matrix.
    pub fn sync_bell_events(&mut self) {
        let session_bells = self.take_session_bells();
        self.dispatch_bells(&session_bells);
    }

    /// Dispatch already-drained bells (sound / screen flash / taskbar /
    /// unread badge) according to `BellStyle` and the 2x2 matrix.
    pub(super) fn dispatch_bells(&mut self, session_bells: &[(TerminalId, u64)]) {
        let bell_style = self.settings.terminal.bell;
        if bell_style == BellStyle::Off {
            return;
        }

        let actions = evaluate_bell_dispatch(
            bell_style,
            self.window_active_for_notify(),
            self.state.active_terminal,
            session_bells,
        );

        // #148: a badge on a background terminal waits for the ambient tick.
        let mut invalidated = false;
        let mut badge_background = false;
        for tid in actions.unread_terminals {
            // v0.4.23: a waiting terminal shows ✋, not 🔊.
            if self.state.attention.contains_key(&tid) {
                continue;
            }
            if self.state.unread_bells.insert(tid) {
                if Some(tid) == self.state.active_terminal {
                    invalidated = true;
                } else {
                    badge_background = true;
                }
            }
        }

        if actions.play_sound {
            self.bell_sound_count.set(self.bell_sound_count.get() + 1);
            self.window().play_bell_sound();
        }

        if actions.flash_screen {
            self.bell_flash = Some(BellFlashAnim {
                start_time: Instant::now(),
                duration_ms: 120,
            });
            self.refresh_anim_tick_awake();
            invalidated = true;
        }

        if actions.flash_taskbar {
            self.flash_taskbar_for_notify();
        }

        if invalidated {
            self.invalidate();
        } else if badge_background {
            self.request_ambient_frame();
        }
    }

    /// v0.4.6: drain every session's OSC 133 event queue and update
    /// `SessionStatus`, `command_history`, `unread_failures`, and
    /// queued completion notifications + taskbar flash accordingly (spec §6.1 / §6.4).
    ///
    /// Called once per `App::render()` after `sync_terminal_cwds` — status
    /// changes may drive UI redraws that need the freshest names/cwds
    /// already in place.
    ///
    /// `pub` (not `pub(crate)`) and `#[doc(hidden)]` because
    /// `crates/noriba-gui/tests/*.rs` integration tests link against this
    /// crate as an external consumer — `#[cfg(test)]` wouldn't be visible
    /// there, so cross-crate test hooks in this codebase use this pattern
    /// instead (see `App::insert_test_session`, `App::simulate_session_exit`).
    #[doc(hidden)]
    pub fn sync_shell_integration_events(&mut self) {
        let _ = self.sync_shell_integration_events_inner();
    }

    /// The body of `sync_shell_integration_events`; also returns the
    /// terminals that reported an OSC 133 D this frame (v0.4.23: fed to
    /// the attention tracker).
    pub(super) fn sync_shell_integration_events_inner(&mut self) -> Vec<TerminalId> {
        let mut finished = Vec::new();
        let threshold_secs = self.settings.notification.long_command_threshold_secs;
        // Snapshot foreground state ONCE per pump to avoid a
        // GetForegroundWindow race across multiple sessions in the same frame.
        let window_active = self.window_active_for_notify();
        let active_tid = self.state.active_terminal;

        // Collect TIDs first to avoid double-borrow.
        let tids: Vec<TerminalId> = self.sessions.keys().copied().collect();
        for tid in tids {
            let dead = self.terminal_is_dead(tid);
            let events = {
                let Some(session) = self.sessions.get_mut(&tid) else {
                    continue;
                };
                if dead {
                    // #213: the shell's last OSC 133 / 7501 reports, read after
                    // the reap, must not make a dead terminal run again.
                    let terminal = session.terminal_mut();
                    let _ = terminal.take_program_status_events();
                    let _ = terminal.take_shell_events();
                    continue;
                }
                session.sync_program_status();
                session.terminal_mut().take_shell_events()
            };
            for event in events {
                if matches!(event, ShellIntegrationEvent::CommandFinish { .. }) {
                    finished.push(tid);
                }
                self.apply_shell_event(tid, event, threshold_secs, window_active, active_tid);
            }
        }
        finished
    }

    fn apply_shell_event(
        &mut self,
        tid: TerminalId,
        event: ShellIntegrationEvent,
        threshold_secs: u32,
        window_active: bool,
        active_tid: Option<TerminalId>,
    ) {
        let Some(session) = self.sessions.get_mut(&tid) else {
            return;
        };
        match event {
            ShellIntegrationEvent::PromptStart => {
                session.clear_osc7501();
                // UI hint only, no state transition.
            }
            ShellIntegrationEvent::PromptEnd => {
                session.set_status(SessionStatus::Idle);
            }
            ShellIntegrationEvent::CommandExec { command } => {
                self.pending_command_starts.push(tid);
                // A finish queued earlier this frame is already stale: the
                // next command is running (the lists are order-less).
                self.pending_completions.retain(|(t, _)| *t != tid);
                session.clear_osc7501();
                session.set_status(SessionStatus::Running {
                    command,
                    start: Instant::now(),
                    by: RunBy::Process,
                });
            }
            ShellIntegrationEvent::CommandFinish { exit_code } => {
                // Extract fields from Running; anything else (D without a
                // prior C) is an abnormal transition — reset to Idle
                // without recording history or notifying.
                let (start, command) = match session.shell_status() {
                    SessionStatus::Running { start, command, .. } => (*start, command.clone()),
                    _ => {
                        session.set_status(SessionStatus::Idle);
                        return;
                    }
                };
                let duration = start.elapsed();
                let finished_at_wall = SystemTime::now();
                let record = CommandRecord {
                    command: command.clone(),
                    start,
                    duration,
                    exit_code,
                    finished_at: finished_at_wall,
                };
                session.push_command_record(record.clone());

                let suppress_notify_and_failures =
                    session.is_osc7501_active() || session.osc7501_seen_in_command();
                session.clear_osc7501();

                session.set_status(SessionStatus::Finished {
                    exit_code,
                    duration,
                    command: command.clone(),
                    finished_at: Instant::now(),
                });

                if suppress_notify_and_failures {
                    if exit_code == Some(0) {
                        self.state.unread_failures.remove(&tid);
                    }
                } else {
                    // Failure badge (unread) — independent of the notification trigger.
                    if let Some(code) = exit_code
                        && code != 0
                    {
                        self.state.unread_failures.insert(
                            tid,
                            ExitInfo {
                                exit_code: code,
                                command: command.clone(),
                                duration,
                                finished_at: finished_at_wall,
                            },
                        );
                    } else if exit_code == Some(0) {
                        // v0.4.6: a subsequent successful command resolves any
                        // prior unread failure for this terminal (iTerm2
                        // pattern). `None` (no exit code reported) is
                        // ambiguous — preserve prior state.
                        self.state.unread_failures.remove(&tid);
                    }

                    // Notification trigger (spec §6.1 / §6.4 matrix).
                    let over_threshold = duration.as_secs() as u32 >= threshold_secs;
                    let notify_context = active_tid != Some(tid) || !window_active;
                    if over_threshold && notify_context {
                        self.pending_completions.push((
                            tid,
                            crate::os_notify::CommandCompletion {
                                command: record.command.clone(),
                                exit_code: record.exit_code,
                                duration_secs: record.duration.as_secs(),
                            },
                        ));
                        if !window_active {
                            self.flash_taskbar_for_notify();
                        }
                    }
                }
            }
        }
    }

    /// Whether the window is active for the shell-integration notification
    /// pipeline. Checks the test-only override first so integration tests
    /// don't depend on the real OS foreground-window state.
    pub(super) fn window_active_for_notify(&self) -> bool {
        self.shell_integration_window_override
            .get()
            .unwrap_or_else(|| self.is_window_active())
    }

    /// Flash the taskbar and record the call for
    /// `flash_taskbar_call_count` (test-only observation).
    pub(super) fn flash_taskbar_for_notify(&self) {
        self.shell_integration_flash_count
            .set(self.shell_integration_flash_count.get() + 1);
        self.flash_taskbar();
    }

    /// Test-only: force `window_active_for_notify`'s result, bypassing
    /// `GetForegroundWindow`.
    #[doc(hidden)]
    pub fn set_window_active_for_test(&mut self, active: bool) {
        self.shell_integration_window_override.set(Some(active));
    }

    /// Test-only: how many times `play_bell_sound` was invoked by
    /// `sync_bell_events`.
    #[doc(hidden)]
    pub fn bell_sound_call_count(&self) -> u32 {
        self.bell_sound_count.get()
    }

    /// Test-only: how many times `flash_taskbar` was invoked by the
    /// shell-integration and bell notification pipelines.
    #[doc(hidden)]
    pub fn flash_taskbar_call_count(&self) -> u32 {
        self.shell_integration_flash_count.get()
    }

    /// Test-only: current `SessionStatus` of terminal `tid`, if it has a session.
    #[doc(hidden)]
    pub fn session_status(&self, tid: TerminalId) -> Option<SessionStatus> {
        self.sessions.get(&tid).map(|s| s.status().clone())
    }

    /// Test-only: length of terminal `tid`'s completed-command history ring buffer.
    #[doc(hidden)]
    pub fn session_history_len(&self, tid: TerminalId) -> usize {
        self.sessions
            .get(&tid)
            .map(|s| s.command_history().len())
            .unwrap_or(0)
    }

    /// Test-only: fabricate a shell integration event directly on `tid`'s
    /// terminal, bypassing the OSC 133 parser.
    #[doc(hidden)]
    pub fn push_shell_event_for_test(&mut self, tid: TerminalId, event: ShellIntegrationEvent) {
        if let Some(session) = self.sessions.get_mut(&tid) {
            session.terminal_mut().push_shell_event_for_test(event);
        }
    }

    /// Test-only: force-set `tid`'s `SessionStatus` directly.
    #[doc(hidden)]
    pub fn set_session_status_for_test(&mut self, tid: TerminalId, status: SessionStatus) {
        if let Some(session) = self.sessions.get_mut(&tid) {
            session.set_status(status);
        }
    }

    /// Test-only: push a `CommandRecord` directly onto `tid`'s session
    /// history, bypassing the OSC 133 event / notification pipeline.
    #[doc(hidden)]
    pub fn push_command_record_for_test(&mut self, tid: TerminalId, record: CommandRecord) {
        if let Some(session) = self.sessions.get_mut(&tid) {
            session.push_command_record(record);
        }
    }

    /// Test-only: borrow session `tid` mutably.
    #[doc(hidden)]
    pub fn session_mut(&mut self, tid: TerminalId) -> Option<&mut Session> {
        self.sessions.get_mut(&tid)
    }

    /// Test-only: capacity of `tid`'s completed-command history ring buffer.
    #[doc(hidden)]
    pub fn session_history_capacity(&self, tid: TerminalId) -> usize {
        self.sessions
            .get(&tid)
            .map(|s| s.command_history().capacity())
            .unwrap_or(0)
    }
}
