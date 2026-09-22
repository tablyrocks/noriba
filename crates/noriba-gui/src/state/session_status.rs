//! v0.4.6: session-level shell integration state derived from the OSC 133
//! event stream. Consumed by `App::sync_shell_integration_events`.

use crate::state::ids::TerminalId;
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
