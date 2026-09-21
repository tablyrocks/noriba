//! Per-frame reconciliation between live PTY/session state and
//! `AppState`: OSC 0/2 titles, OSC 7 cwd, and the bell-notification
//! dispatch matrix. Also hosts the small `Window`-delegating
//! convenience methods (`window`, `play_bell_sound`, `flash_taskbar`,
//! `is_window_active`) that `sync_bell_events` leans on heavily.

use std::time::{Duration, Instant};

use noriba_terminal::SYNC_OUTPUT_TIMEOUT_MS;

use crate::session::Session;
use crate::state::ids::TerminalId;
use crate::window::Window;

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
    pub fn window(&self) -> Window {
        Window::from_raw(self.hwnd_raw)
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

    /// Drain bell events from all sessions and dispatch feedback according to the 2x2 matrix.
    pub fn sync_bell_events(&mut self) {
        let bell_style = self.settings.terminal.bell;
        if bell_style == BellStyle::Off {
            for session in self.sessions.values_mut() {
                let _ = session.take_bell_events();
            }
            return;
        }

        let mut session_bells = Vec::with_capacity(self.sessions.len());
        for (tid, session) in &mut self.sessions {
            let bells = session.take_bell_events();
            if bells > 0 {
                tracing::info!(tid = ?tid, count = bells, "BEL received");
                session_bells.push((*tid, bells));
            }
        }

        let actions = evaluate_bell_dispatch(
            bell_style,
            self.window().is_window_active(),
            self.state.active_terminal,
            &session_bells,
        );

        let mut invalidated = false;
        for tid in actions.unread_terminals {
            if self.state.unread_bells.insert(tid) {
                invalidated = true;
            }
        }

        if actions.play_sound {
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
            self.window().flash_taskbar();
        }

        if invalidated {
            self.invalidate();
        }
    }
}
