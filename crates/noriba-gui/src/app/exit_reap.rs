//! How `App::reap_exited_sessions` classifies a session whose PTY is no
//! longer alive (v0.5.0-mac.5b QA finding).
//!
//! `NativePty` flips `alive` from two threads: the reader on EOF and the
//! child waiter after it has recorded the exit status. On macOS the reader
//! usually wins, so a session can be "not alive" before its status exists.
//! Treating that gap as a crash showed the dead header (Reconnect / Close) for a
//! clean `exit`, and the next frame then closed the terminal under it.
//! A missing status is therefore waited for, up to [`EXIT_STATUS_GRACE`].

use std::time::{Duration, Instant};

use noriba_pty::ProcessExitStatus;

/// How long a session may stay "not alive, no exit status" before it is
/// treated as a crash with an unknown code. The waiter records a status
/// even when `wait()` fails, so this only covers a waiter that never
/// returns; normally the status lands within milliseconds of EOF, and the
/// waiter's own wake re-runs the reap. Nothing schedules a render at the
/// end of the grace period itself: a waiter that never returns is marked
/// Dead on the next render for any other reason (blink, input, output).
pub(crate) const EXIT_STATUS_GRACE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ExitDecision {
    /// The status is not known yet: keep the terminal as it is.
    Wait,
    /// Exited successfully: close the terminal.
    Close,
    /// Exited abnormally (or never reported): mark it Dead with this status.
    Dead(Option<ProcessExitStatus>),
}

/// Decide what to do with a not-alive session first seen dead at
/// `dead_since`.
pub(crate) fn exit_decision(
    status: Option<ProcessExitStatus>,
    dead_since: Instant,
    now: Instant,
) -> ExitDecision {
    match status {
        Some(st) if st.success => ExitDecision::Close,
        Some(st) => ExitDecision::Dead(Some(st)),
        None if now.saturating_duration_since(dead_since) < EXIT_STATUS_GRACE => ExitDecision::Wait,
        None => ExitDecision::Dead(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(success: bool, code: u32) -> ProcessExitStatus {
        ProcessExitStatus {
            code: Some(code),
            success,
            signal: None,
        }
    }

    #[test]
    fn success_closes_and_failure_is_dead() {
        let t = Instant::now();
        assert_eq!(
            exit_decision(Some(status(true, 0)), t, t),
            ExitDecision::Close
        );
        assert_eq!(
            exit_decision(Some(status(false, 1)), t, t),
            ExitDecision::Dead(Some(status(false, 1)))
        );
    }

    #[test]
    fn missing_status_waits_within_the_grace_period() {
        let t = Instant::now();
        assert_eq!(exit_decision(None, t, t), ExitDecision::Wait);
        assert_eq!(
            exit_decision(None, t, t + EXIT_STATUS_GRACE - Duration::from_millis(1)),
            ExitDecision::Wait
        );
    }

    #[test]
    fn missing_status_becomes_dead_after_the_grace_period() {
        let t = Instant::now();
        assert_eq!(
            exit_decision(None, t, t + EXIT_STATUS_GRACE),
            ExitDecision::Dead(None)
        );
    }
}
