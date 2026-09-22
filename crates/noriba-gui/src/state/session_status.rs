//! v0.4.6: session-level shell integration state derived from the OSC 133
//! event stream. Consumed by `App::sync_shell_integration_events`.

use crate::state::ids::TerminalId;
use noriba_gallery::widgets::{
    PreviewStatusOverlay, STATUS_FAILED_COLOR, STATUS_RUNNING_COLOR, STATUS_SUCCESS_COLOR,
    StatusLabel,
};
use std::time::{Duration, Instant, SystemTime};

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

/// v0.4.6: derive the overlay text for a `PreviewCard`'s status strip.
/// Returns `None` when nothing should be shown (Idle / Unknown, or a
/// Finished state older than 3 seconds).
///
/// Lives here rather than alongside `PreviewStatusOverlay` in
/// `noriba-gallery` because it consumes `SessionStatus`, and the
/// dependency direction (`noriba-gui` -> `noriba-gallery`, never the
/// reverse) keeps that type out of the gallery crate.
pub fn preview_overlay_text_for_status(
    status: &SessionStatus,
    now: Instant,
) -> Option<PreviewStatusOverlay> {
    const CMD_TRUNCATE_AT: usize = 40;
    const RESIDUAL_FADE_AFTER: Duration = Duration::from_secs(3);
    match status {
        SessionStatus::Unknown | SessionStatus::Idle => None,
        SessionStatus::Running { command, start } => {
            let elapsed = now.saturating_duration_since(*start).as_secs();
            let head = truncate_head(command.as_deref().unwrap_or(""), CMD_TRUNCATE_AT);
            let text = if head.is_empty() {
                format!("⏳ ({elapsed}s)")
            } else {
                format!("⏳ {head} ({elapsed}s)")
            };
            Some(PreviewStatusOverlay {
                text,
                color: STATUS_RUNNING_COLOR,
            })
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
            let (glyph, color) = match exit_code {
                Some(0) | None => ("✓", STATUS_SUCCESS_COLOR),
                Some(_) => ("❌", STATUS_FAILED_COLOR),
            };
            let code_str = exit_code
                .map(|c| format!("exit {c}"))
                .unwrap_or_else(|| "exit ?".to_string());
            let text = format!("{glyph} {code_str} in {}s", duration.as_secs());
            Some(PreviewStatusOverlay { text, color })
        }
    }
}

/// v0.4.6: derive the header status label for a `MainTerminalContainer`.
/// Returns `None` when nothing should be shown (Idle / Unknown, or a
/// Finished state older than 3 seconds). Unlike `preview_overlay_text_for_status`,
/// the command text is never included (Q9 spec decision — it's already
/// shown on the input line, so repeating it in the header is redundant).
///
/// Lives here rather than alongside `StatusLabel` in `noriba-gallery`
/// because it consumes `SessionStatus`, and the dependency direction
/// (`noriba-gui` -> `noriba-gallery`, never the reverse) keeps that type
/// out of the gallery crate.
pub fn main_terminal_status_label(status: &SessionStatus, now: Instant) -> Option<StatusLabel> {
    const RESIDUAL_FADE_AFTER: Duration = Duration::from_secs(3);
    match status {
        SessionStatus::Unknown | SessionStatus::Idle => None,
        SessionStatus::Running { start, .. } => {
            let elapsed = now.saturating_duration_since(*start).as_secs();
            Some(StatusLabel {
                text: format!("⏳ Running — {elapsed}s"),
                color: STATUS_RUNNING_COLOR,
            })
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
            let (glyph, color) = match exit_code {
                Some(0) | None => ("✓", STATUS_SUCCESS_COLOR),
                Some(_) => ("❌", STATUS_FAILED_COLOR),
            };
            let code_str = exit_code
                .map(|c| format!("exit {c}"))
                .unwrap_or_else(|| "exit ?".to_string());
            Some(StatusLabel {
                text: format!("{glyph} {code_str} in {}s", duration.as_secs()),
                color,
            })
        }
    }
}

fn truncate_head(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push('…');
        out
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
mod v0_4_6_overlay_tests {
    use super::*;

    #[test]
    fn overlay_text_for_running_uses_hourglass_and_elapsed_seconds() {
        let text = preview_overlay_text_for_status(
            &SessionStatus::Running {
                command: Some("cargo build".into()),
                start: Instant::now() - Duration::from_secs(12),
            },
            Instant::now(),
        );
        assert!(text.is_some());
        let t = text.unwrap().text;
        assert!(t.starts_with("⏳"));
        assert!(t.contains("12s") || t.contains("13s"), "elapsed near 12s");
        assert!(t.contains("cargo build"));
    }

    #[test]
    fn overlay_text_for_finished_success_within_3s_shows_check() {
        let finished_at = Instant::now() - Duration::from_secs(1);
        let text = preview_overlay_text_for_status(
            &SessionStatus::Finished {
                exit_code: Some(0),
                duration: Duration::from_secs(12),
                command: Some("cargo build".into()),
                finished_at,
            },
            Instant::now(),
        );
        let t = text.unwrap().text;
        assert!(t.starts_with("✓"));
        assert!(t.contains("exit 0"));
    }

    #[test]
    fn overlay_text_for_finished_failure_within_3s_shows_x() {
        let finished_at = Instant::now() - Duration::from_secs(1);
        let text = preview_overlay_text_for_status(
            &SessionStatus::Finished {
                exit_code: Some(1),
                duration: Duration::from_secs(8),
                command: Some("cargo test".into()),
                finished_at,
            },
            Instant::now(),
        );
        let t = text.unwrap().text;
        assert!(t.starts_with("❌"));
        assert!(t.contains("exit 1"));
    }

    #[test]
    fn overlay_text_for_finished_after_3s_returns_none() {
        let finished_at = Instant::now() - Duration::from_secs(5);
        let text = preview_overlay_text_for_status(
            &SessionStatus::Finished {
                exit_code: Some(0),
                duration: Duration::from_secs(12),
                command: None,
                finished_at,
            },
            Instant::now(),
        );
        assert!(text.is_none(), "finished residual fades after 3s");
    }

    #[test]
    fn overlay_text_for_idle_and_unknown_is_none() {
        assert!(preview_overlay_text_for_status(&SessionStatus::Idle, Instant::now()).is_none());
        assert!(preview_overlay_text_for_status(&SessionStatus::Unknown, Instant::now()).is_none());
    }

    #[test]
    fn overlay_text_truncates_long_commands_to_40_chars() {
        let long = "a".repeat(200);
        let text = preview_overlay_text_for_status(
            &SessionStatus::Running {
                command: Some(long.clone()),
                start: Instant::now() - Duration::from_secs(1),
            },
            Instant::now(),
        );
        let t = text.unwrap().text;
        assert!(t.len() < 100, "must truncate before ~100 chars");
    }
}

#[cfg(test)]
mod v0_4_6_main_terminal_tests {
    use super::*;

    #[test]
    fn header_label_running_shows_running_and_seconds() {
        let text = main_terminal_status_label(
            &SessionStatus::Running {
                command: Some("ignored".into()),
                start: Instant::now() - Duration::from_secs(5),
            },
            Instant::now(),
        );
        let t = text.unwrap().text;
        assert!(t.starts_with("⏳ Running"));
        assert!(t.contains("5s") || t.contains("6s"));
        assert!(
            !t.contains("ignored"),
            "MainTerminal label must not repeat command (Q9)"
        );
    }

    #[test]
    fn header_label_finished_success_residual_within_3s() {
        let text = main_terminal_status_label(
            &SessionStatus::Finished {
                exit_code: Some(0),
                duration: Duration::from_secs(12),
                command: None,
                finished_at: Instant::now() - Duration::from_secs(1),
            },
            Instant::now(),
        );
        let t = text.unwrap().text;
        assert!(t.starts_with("✓"));
        assert!(t.contains("exit 0"));
    }

    #[test]
    fn header_label_idle_and_unknown_hidden() {
        assert!(main_terminal_status_label(&SessionStatus::Idle, Instant::now()).is_none());
        assert!(main_terminal_status_label(&SessionStatus::Unknown, Instant::now()).is_none());
    }
}
