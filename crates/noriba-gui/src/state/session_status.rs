//! v0.4.6: session-level shell integration state derived from the OSC 133
//! event stream. Consumed by `App::sync_shell_integration_events`.

use crate::state::ids::TerminalId;
use noriba_gallery::widgets::{StatusDot, StatusLabel, StatusTone, WaitKind};
use std::time::{Duration, Instant, SystemTime};

/// Who is behind a `Running` status: an AI agent reporting via OSC 7501, or a
/// plain foreground process seen through OSC 133.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunBy {
    Agent,
    Process,
}

/// Session state derived from OSC 133 event stream. `Unknown` is the
/// pre-integration state (no A/B/C/D observed yet — either the shell
/// hasn't emitted its first prompt or shell integration is disabled).
#[derive(Clone, Debug, Default)]
pub enum SessionStatus {
    #[default]
    Unknown,
    Idle,
    Running {
        command: Option<String>,
        start: Instant,
        by: RunBy,
    },
    Finished {
        exit_code: Option<i32>,
        duration: Duration,
        command: Option<String>,
        /// When the Finished state began; used by UI residual overlays
        /// to decide when to fade back to Idle presentation (~3s).
        finished_at: Instant,
    },
}

/// v0.4.6: derive the header status label for a `MainTerminalContainer`.
/// Returns `None` when nothing should be shown (Idle / Unknown, or a
/// Finished state older than 3 seconds). The command text is never
/// included (Q9 spec decision — it's already shown on the input line, so
/// repeating it in the header is redundant). The PreviewCard-side
/// counterpart from the original v0.4.6 (a body-strip overlay derived by
/// `preview_overlay_text_for_status`) was dropped in the v0.4.6 revision
/// so the miniature grid is never occluded.
///
/// Formats status elapsed duration into concise human-readable text.
pub fn format_status_time(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86_400)
    }
}

/// Lives here rather than alongside `StatusLabel` in `noriba-gallery`
/// because it consumes `SessionStatus`, and the dependency direction
/// (`noriba-gui` -> `noriba-gallery`, never the reverse) keeps that type
/// out of the gallery crate.
///
/// v0.4.23: priority is waiting (`waiting_since`) > Running > Finished.
pub fn main_terminal_status_label(
    status: &SessionStatus,
    by: Option<RunBy>,
    waiting_since: Option<Instant>,
    wait_kind: Option<WaitKind>,
    agent_idle: bool,
    now: Instant,
) -> Option<StatusLabel> {
    const RESIDUAL_FADE_AFTER: Duration = Duration::from_secs(3);
    if let Some(since) = waiting_since {
        let elapsed = now.saturating_duration_since(since);
        let time_str = format_status_time(elapsed);
        let (dot, text, tone) = match wait_kind {
            Some(WaitKind::Permission) => (
                StatusDot::Waiting,
                format!("Action Required — {time_str}"),
                StatusTone::Waiting,
            ),
            Some(WaitKind::Question) => (
                StatusDot::Waiting,
                format!("Question — {time_str}"),
                StatusTone::Waiting,
            ),
            Some(WaitKind::Auth) => (
                StatusDot::Waiting,
                format!("Sign-in required — {time_str}"),
                StatusTone::Waiting,
            ),
            Some(WaitKind::Done) => (
                StatusDot::Done,
                format!("Turn complete — {time_str}"),
                StatusTone::Success,
            ),
            Some(WaitKind::Error) => (
                StatusDot::Error,
                format!("Error — {time_str}"),
                StatusTone::Failed,
            ),
            None => {
                let minutes = elapsed.as_secs() / 60;
                let text = if minutes == 0 {
                    "Waiting for input — <1m".to_string()
                } else {
                    format!("Waiting for input — {minutes}m")
                };
                (StatusDot::Waiting, text, StatusTone::Waiting)
            }
        };
        return Some(StatusLabel::with_dot(dot, text, tone));
    }
    if agent_idle {
        return Some(StatusLabel::with_dot(
            StatusDot::AgentIdle,
            "Ready".to_string(),
            StatusTone::Running,
        ));
    }
    match status {
        SessionStatus::Unknown | SessionStatus::Idle => None,
        SessionStatus::Running {
            start,
            by: status_by,
            ..
        } => {
            let elapsed = now.saturating_duration_since(*start).as_secs();
            // A plain process is grey, an agent blue (#158), its text too (R10).
            let (dot, tone) = match by.unwrap_or(*status_by) {
                RunBy::Agent => (StatusDot::Running, StatusTone::Running),
                RunBy::Process => (StatusDot::Process, StatusTone::Neutral),
            };
            Some(StatusLabel::with_dot(
                dot,
                format!("Running — {elapsed}s"),
                tone,
            ))
        }
        SessionStatus::Finished {
            exit_code,
            duration,
            finished_at,
            ..
        } => {
            let since_finish = now.saturating_duration_since(*finished_at);
            if since_finish > RESIDUAL_FADE_AFTER {
                return None;
            }
            let (dot, tone) = match exit_code {
                Some(0) | None => (StatusDot::Done, StatusTone::Success),
                Some(_) => (StatusDot::Failed, StatusTone::Failed),
            };
            let code_str = exit_code
                .map(|c| format!("exit {c}"))
                .unwrap_or_else(|| "exit ?".to_string());
            Some(StatusLabel::with_dot(
                dot,
                format!("{code_str} in {}s", duration.as_secs()),
                tone,
            ))
        }
    }
}

/// One completed command captured for the per-session history ring
/// buffer. Feeds toast display and future block-history UI (Backlog §5.2).
#[derive(Clone, Debug)]
pub struct CommandRecord {
    pub command: Option<String>,
    pub start: Instant,
    pub duration: Duration,
    pub exit_code: Option<i32>,
    /// Wall-clock time of finish, used for toast display and history sorting.
    pub finished_at: SystemTime,
}

/// Metadata attached to `AppState.unread_failures` for a terminal that
/// finished with a non-zero exit. Cleared on `set_active_terminal(tid)`,
/// `close_terminal(tid)`, or `reconnect_terminal(tid)`.
#[derive(Clone, Debug)]
pub struct ExitInfo {
    pub exit_code: i32,
    pub command: Option<String>,
    pub duration: Duration,
    pub finished_at: SystemTime,
}

/// A completion-notification card in `AppState.completion_toasts`.
/// Distinct from v0.4.2's crash toast (`AppState.toasts`) but rendered
/// into the same bottom-right vertical stack.
#[derive(Clone, Debug)]
pub struct CompletionToast {
    pub tid: TerminalId,
    pub record: CommandRecord,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn session_status_default_is_unknown() {
        assert!(matches!(SessionStatus::default(), SessionStatus::Unknown));
    }

    #[test]
    fn command_record_construction_holds_all_fields() {
        let start = Instant::now();
        let rec = CommandRecord {
            command: Some("cargo build".to_string()),
            start,
            duration: Duration::from_secs(12),
            exit_code: Some(0),
            finished_at: std::time::SystemTime::now(),
        };
        assert_eq!(rec.command.as_deref(), Some("cargo build"));
        assert_eq!(rec.exit_code, Some(0));
        assert_eq!(rec.duration, Duration::from_secs(12));
    }

    #[test]
    fn exit_info_records_command_metadata() {
        let info = ExitInfo {
            exit_code: 1,
            command: Some("cargo test".to_string()),
            duration: Duration::from_secs(8),
            finished_at: std::time::SystemTime::now(),
        };
        assert_eq!(info.exit_code, 1);
        assert!(info.duration >= Duration::from_secs(8));
    }
}

#[cfg(test)]
mod v0_4_6_main_terminal_tests {
    use super::*;
    use noriba_gallery::widgets::LabelPart;

    fn running(by: RunBy, start: Instant) -> SessionStatus {
        SessionStatus::Running {
            command: Some("ignored".into()),
            start,
            by,
        }
    }

    #[test]
    fn header_label_running_shows_running_and_seconds() {
        let now = Instant::now();
        let label = main_terminal_status_label(
            &running(RunBy::Process, now - Duration::from_secs(8)),
            None,
            None,
            None,
            false,
            now,
        )
        .unwrap();
        assert_eq!(label.text(), "Running — 8s");
        assert!(
            !label.text().contains("ignored"),
            "MainTerminal label must not repeat command (Q9)"
        );
    }

    #[test]
    fn a_plain_process_is_grey_and_an_agent_blue() {
        let now = Instant::now();
        let start = now - Duration::from_secs(8);
        let process = main_terminal_status_label(
            &running(RunBy::Process, start),
            None,
            None,
            None,
            false,
            now,
        )
        .unwrap();
        assert_eq!(process.parts[0], LabelPart::Dot(StatusDot::Process));
        // R10: blue means agent work on every surface; a process's text is neutral.
        assert_eq!(process.tone, StatusTone::Neutral);
        let agent =
            main_terminal_status_label(&running(RunBy::Agent, start), None, None, None, false, now)
                .unwrap();
        assert_eq!(agent.parts[0], LabelPart::Dot(StatusDot::Running));
        assert_eq!(agent.tone, StatusTone::Running);
        // The caller's run kind wins over the session's.
        let by = main_terminal_status_label(
            &running(RunBy::Process, start),
            Some(RunBy::Agent),
            None,
            None,
            false,
            now,
        )
        .unwrap();
        assert_eq!(by.parts[0], LabelPart::Dot(StatusDot::Running));
        assert_eq!(by.tone, StatusTone::Running);
    }

    #[test]
    fn the_residual_exit_line_uses_done_and_failed_dots() {
        let now = Instant::now();
        let finished = |code, secs| SessionStatus::Finished {
            exit_code: Some(code),
            duration: Duration::from_secs(secs),
            command: None,
            finished_at: now - Duration::from_secs(1),
        };
        let ok =
            main_terminal_status_label(&finished(0, 21), None, None, None, false, now).unwrap();
        assert_eq!(ok.parts[0], LabelPart::Dot(StatusDot::Done));
        assert_eq!(ok.text(), "exit 0 in 21s");
        let bad =
            main_terminal_status_label(&finished(101, 34), None, None, None, false, now).unwrap();
        assert_eq!(bad.parts[0], LabelPart::Dot(StatusDot::Failed));
        assert_eq!(bad.text(), "exit 101 in 34s");
        assert_eq!(bad.tone, StatusTone::Failed);
    }

    #[test]
    fn header_label_shows_ready_when_agent_idle() {
        let now = Instant::now();
        let label = main_terminal_status_label(
            &SessionStatus::Idle,
            None,
            None,
            None,
            true, // agent_idle
            now,
        );
        let l = label.expect("label present");
        assert_eq!(l.tone, StatusTone::Running);
        assert_eq!(
            l.parts,
            vec![
                LabelPart::Dot(StatusDot::AgentIdle),
                LabelPart::Text("Ready".to_string()),
            ]
        );

        // A waiting state overrides agent_idle
        let waiting = main_terminal_status_label(
            &SessionStatus::Idle,
            None,
            Some(now),
            Some(WaitKind::Question),
            true, // agent_idle
            now,
        )
        .expect("waiting label present");
        assert_eq!(waiting.tone, StatusTone::Waiting);
        assert_eq!(waiting.parts[0], LabelPart::Dot(StatusDot::Waiting));
    }

    #[test]
    fn header_label_idle_and_unknown_hidden() {
        assert!(
            main_terminal_status_label(
                &SessionStatus::Idle,
                None,
                None,
                None,
                false,
                Instant::now()
            )
            .is_none()
        );
        assert!(
            main_terminal_status_label(
                &SessionStatus::Unknown,
                None,
                None,
                None,
                false,
                Instant::now()
            )
            .is_none()
        );
    }

    #[test]
    fn wait_labels_lead_with_the_dot_and_keep_their_words() {
        let now = Instant::now();
        let t0 = now - Duration::from_secs(40);
        let label = |kind| {
            main_terminal_status_label(&SessionStatus::Idle, None, Some(t0), kind, false, now)
                .unwrap()
        };
        let q = label(Some(WaitKind::Question));
        assert_eq!(q.parts[0], LabelPart::Dot(StatusDot::Waiting));
        assert_eq!(q.text(), "Question — 40s");
        assert_eq!(
            label(Some(WaitKind::Permission)).text(),
            "Action Required — 40s"
        );
        assert_eq!(label(Some(WaitKind::Auth)).text(), "Sign-in required — 40s");
        let done = label(Some(WaitKind::Done));
        assert_eq!(done.parts[0], LabelPart::Dot(StatusDot::Done));
        assert_eq!(done.text(), "Turn complete — 40s");
        assert_eq!(done.tone, StatusTone::Success);
        let err = label(Some(WaitKind::Error));
        assert_eq!(err.parts[0], LabelPart::Dot(StatusDot::Error));
        assert_eq!(err.text(), "Error — 40s");
        assert_eq!(err.tone, StatusTone::Failed);
        let plain = main_terminal_status_label(
            &SessionStatus::Idle,
            None,
            Some(now),
            None,
            false,
            now + Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(plain.parts[0], LabelPart::Dot(StatusDot::Waiting));
        assert_eq!(plain.text(), "Waiting for input — <1m");
    }

    #[test]
    fn waiting_label_wins_and_counts_whole_minutes() {
        let now = Instant::now();
        let running = running(RunBy::Process, now);
        let label =
            main_terminal_status_label(&running, None, Some(now), None, false, now).unwrap();
        assert_eq!(label.text(), "Waiting for input — <1m");
        assert_eq!(label.tone, StatusTone::Waiting);
        let label = main_terminal_status_label(
            &running,
            None,
            Some(now - Duration::from_secs(150)),
            None,
            false,
            now,
        )
        .unwrap();
        assert_eq!(label.text(), "Waiting for input — 2m");
    }

    #[test]
    fn no_label_text_contains_an_emoji() {
        let now = Instant::now();
        let t0 = now - Duration::from_secs(40);
        let mut labels = Vec::new();
        for kind in [
            None,
            Some(WaitKind::Permission),
            Some(WaitKind::Question),
            Some(WaitKind::Auth),
            Some(WaitKind::Done),
            Some(WaitKind::Error),
        ] {
            labels.push(
                main_terminal_status_label(&SessionStatus::Idle, None, Some(t0), kind, false, now)
                    .unwrap(),
            );
        }
        labels.push(
            main_terminal_status_label(&running(RunBy::Agent, t0), None, None, None, false, now)
                .unwrap(),
        );
        for code in [0, 1] {
            labels.push(
                main_terminal_status_label(
                    &SessionStatus::Finished {
                        exit_code: Some(code),
                        duration: Duration::from_secs(3),
                        command: None,
                        finished_at: now,
                    },
                    None,
                    None,
                    None,
                    false,
                    now,
                )
                .unwrap(),
            );
        }
        for l in labels {
            assert!(
                l.text().chars().all(|c| c.is_ascii() || "—·".contains(c)),
                "{}",
                l.text()
            );
        }
    }
}

#[cfg(test)]
mod osc7501_session_status_tests {
    use super::*;
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    use crate::app::App;
    use crate::session::Session;
    use noriba_terminal::ShellIntegrationEvent;
    use noriba_terminal::osc::{ProgramBlockedKind, ProgramState, ProgramStatusEvent};

    #[test]
    fn session_with_active_osc7501_suppresses_exit_toast_and_derives_status() {
        let mut s = Session::new_for_test();
        s.set_status(SessionStatus::Running {
            command: Some("agent-cli".into()),
            start: Instant::now(),
            by: RunBy::Process,
        });
        assert!(matches!(s.status(), SessionStatus::Running { .. }));

        // OSC 7501 Working -> Running
        s.apply_program_status_event(&ProgramStatusEvent {
            state: ProgramState::Working,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        assert!(s.is_osc7501_active());
        assert!(matches!(s.status(), SessionStatus::Running { .. }));

        // OSC 7501 Blocked -> Idle
        s.apply_program_status_event(&ProgramStatusEvent {
            state: ProgramState::Blocked,
            kind: Some(ProgramBlockedKind::Question),
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        assert!(matches!(s.status(), SessionStatus::Idle));

        // OSC 7501 Idle -> Idle
        s.apply_program_status_event(&ProgramStatusEvent {
            state: ProgramState::Idle,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        assert!(matches!(s.status(), SessionStatus::Idle));

        // OSC 7501 Done -> Idle
        s.apply_program_status_event(&ProgramStatusEvent {
            state: ProgramState::Done,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        assert!(matches!(s.status(), SessionStatus::Idle));

        // OSC 7501 Error -> Idle
        s.apply_program_status_event(&ProgramStatusEvent {
            state: ProgramState::Error,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        assert!(matches!(s.status(), SessionStatus::Idle));

        // OSC 7501 Working again -> Running
        s.apply_program_status_event(&ProgramStatusEvent {
            state: ProgramState::Working,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        assert!(matches!(s.status(), SessionStatus::Running { .. }));

        // OSC 7501 Clear -> returns to shell status (Running)
        s.apply_program_status_event(&ProgramStatusEvent {
            state: ProgramState::Clear,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        assert!(!s.is_osc7501_active());
        assert!(matches!(s.status(), SessionStatus::Running { .. }));

        // Toast & unread failure suppression test
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            let mut app = App::new_test_app().expect("test app");
            let (tid, _) = app.test_seed_fake_session();
            app.settings.notification.long_command_threshold_secs = 5;
            app.set_window_active_for_test(false);

            // Active OSC 7501 on a command running for 10 seconds
            app.set_session_status_for_test(
                tid,
                SessionStatus::Running {
                    command: Some("agent-cli".into()),
                    start: Instant::now() - Duration::from_secs(10),
                    by: RunBy::Process,
                },
            );
            if let Some(session) = app.session_mut(tid) {
                session.apply_program_status_event(&ProgramStatusEvent {
                    state: ProgramState::Working,
                    kind: None,
                    title: None,
                    message: None,
                    progress: None,
                    id: None,
                });
            }

            // Command exits with failure code
            app.push_shell_event_for_test(
                tid,
                ShellIntegrationEvent::CommandFinish { exit_code: Some(1) },
            );
            app.sync_shell_integration_events();

            // Both completion toast and unread failure must be suppressed
            assert_eq!(
                app.state().completion_toasts.len(),
                0,
                "OSC 133;D must not push to completion_toasts when OSC 7501 was active"
            );
            assert!(
                !app.state().unread_failures.contains_key(&tid),
                "OSC 133;D must not set unread_failures when OSC 7501 was active"
            );
        }
    }

    #[test]
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    fn osc7501_cleared_before_exit_still_suppresses_toast_and_unread_failure() {
        let mut app = App::new_test_app().expect("test app");
        let (tid, _) = app.test_seed_fake_session();
        app.settings.notification.long_command_threshold_secs = 5;
        app.set_window_active_for_test(false);

        // Command starts
        app.push_shell_event_for_test(
            tid,
            ShellIntegrationEvent::CommandExec {
                command: Some("claude".into()),
            },
        );
        app.sync_shell_integration_events();

        // Overwrite start to simulate long-running command (> threshold)
        app.set_session_status_for_test(
            tid,
            SessionStatus::Running {
                command: Some("claude".into()),
                start: Instant::now() - Duration::from_secs(20),
                by: RunBy::Process,
            },
        );

        // Active OSC 7501 during command execution
        if let Some(session) = app.session_mut(tid) {
            session.apply_program_status_event(&ProgramStatusEvent {
                state: ProgramState::Working,
                kind: None,
                title: None,
                message: None,
                progress: None,
                id: None,
            });
            // Agent emits clear right before exit
            session.apply_program_status_event(&ProgramStatusEvent {
                state: ProgramState::Clear,
                kind: None,
                title: None,
                message: None,
                progress: None,
                id: None,
            });
        }

        // Command finishes with error exit code (e.g. 130 SIGINT)
        app.push_shell_event_for_test(
            tid,
            ShellIntegrationEvent::CommandFinish {
                exit_code: Some(130),
            },
        );
        app.sync_shell_integration_events();

        // Must still suppress toast and unread failure
        assert_eq!(app.state().completion_toasts.len(), 0);
        assert!(!app.state().unread_failures.contains_key(&tid));
    }

    #[test]
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    fn osc7501_exit_code_zero_resolves_prior_unread_failure() {
        let mut app = App::new_test_app().expect("test app");
        let (tid, _) = app.test_seed_fake_session();
        app.settings.notification.long_command_threshold_secs = 5;
        app.set_window_active_for_test(false);

        // Plant a prior unread failure
        app.state_mut().unread_failures.insert(
            tid,
            ExitInfo {
                exit_code: 1,
                command: Some("failed-cmd".into()),
                duration: Duration::from_secs(1),
                finished_at: SystemTime::now(),
            },
        );
        assert!(app.state().unread_failures.contains_key(&tid));

        // Now run an agent command with OSC 7501 that finishes with 0
        app.set_session_status_for_test(
            tid,
            SessionStatus::Running {
                command: Some("agent".into()),
                start: Instant::now() - Duration::from_secs(10),
                by: RunBy::Process,
            },
        );
        if let Some(session) = app.session_mut(tid) {
            session.apply_program_status_event(&ProgramStatusEvent {
                state: ProgramState::Working,
                kind: None,
                title: None,
                message: None,
                progress: None,
                id: None,
            });
        }

        app.push_shell_event_for_test(
            tid,
            ShellIntegrationEvent::CommandFinish { exit_code: Some(0) },
        );
        app.sync_shell_integration_events();

        // Prior unread failure must be cleared on exit 0
        assert!(!app.state().unread_failures.contains_key(&tid));
        assert_eq!(app.state().completion_toasts.len(), 0);
    }

    #[test]
    fn session_status_override_preserves_command_and_start() {
        let mut s = Session::new_for_test();
        let t0 = Instant::now() - Duration::from_secs(15);
        s.set_status(SessionStatus::Running {
            command: Some("test-command".into()),
            start: t0,
            by: RunBy::Process,
        });

        // While Working, command and start time are preserved
        s.apply_program_status_event(&ProgramStatusEvent {
            state: ProgramState::Working,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        match s.status() {
            SessionStatus::Running { command, start, .. } => {
                assert_eq!(command.as_deref(), Some("test-command"));
                assert_eq!(*start, t0);
            }
            other => panic!("expected Running, got {other:?}"),
        }

        // While Blocked, status is Idle
        s.apply_program_status_event(&ProgramStatusEvent {
            state: ProgramState::Blocked,
            kind: Some(ProgramBlockedKind::Permission),
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        assert!(matches!(s.status(), SessionStatus::Idle));
        // But underlying shell_status is intact
        assert!(matches!(s.shell_status(), SessionStatus::Running { .. }));

        // While Done, status is Idle
        s.apply_program_status_event(&ProgramStatusEvent {
            state: ProgramState::Done,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        assert!(matches!(s.status(), SessionStatus::Idle));

        // When returning to Working, command and start are still preserved
        s.apply_program_status_event(&ProgramStatusEvent {
            state: ProgramState::Working,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        match s.status() {
            SessionStatus::Running { command, start, .. } => {
                assert_eq!(command.as_deref(), Some("test-command"));
                assert_eq!(*start, t0);
            }
            other => panic!("expected Running, got {other:?}"),
        }
    }
}
