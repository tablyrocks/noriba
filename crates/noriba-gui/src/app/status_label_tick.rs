//! #158 (Ruling R9): keep the elapsed time of the main terminal's header
//! label live without repainting from inside `render`.
//!
//! The label of the active terminal counts from its own start: "Running — Ns"
//! changes every second, an OSC 7501 wait ("Question — 3s") every second
//! under a minute and then at each minute, hour and day boundary
//! (`format_status_time`), and the plain "Waiting for input — Nm" every
//! minute. One `DeadlineKind::StatusLabel` deadline asks for a frame at the
//! label's next visible change, on the shared ambient grid (#148): an agent at
//! work usually emits output, whose `AmbientOutput` frames land on the same
//! grid, so the tick mostly shares a frame instead of adding one, and it is at
//! most one grid interval late (100 ms, 250 ms when background ticks are
//! deferred). A deadline wakes an unfocused window with no output too, and
//! nothing invalidates while a frame renders (on macOS that queued a second
//! full frame).
//!
//! A remote terminal's header ("Question — 3s · host · updated 2s ago") is
//! not ticked here: Phase A re-arms its age refresh every second while it is
//! the active terminal (`sync_remote_terminals`), which also redraws the wait
//! counter, so a second deadline would double its frames.
//!
//! #160: the residual "exit N in Ns" label counts nothing; it gets one
//! deadline just after `RESIDUAL_FADE_AFTER` from the finish, the frame that
//! drops it (`shown_exit_label_end`).
//!
//! A hidden window keeps no label deadline: a past-due one would be replaced
//! by every later `arm` and wake the hidden window for nothing. The first
//! visible frame arms it again.

use std::time::{Duration, Instant};

use super::frame_deadlines::AMBIENT_SNAP_SLACK;
use super::{App, DeadlineKind};
use crate::state::session_status::{RESIDUAL_FADE_AFTER, SessionStatus};

/// How the header label shows the time elapsed since its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LabelClock {
    /// "Running — Ns": whole seconds.
    Seconds,
    /// An OSC 7501 wait: `format_status_time` (s under a minute, then m, h, d).
    StatusTime,
    /// The plain wait: "<1m", then whole minutes.
    Minutes,
}

/// The next instant after `now` at which a label counting from `start` with
/// `clock` shows a new value (pure).
pub(crate) fn next_label_change(start: Instant, now: Instant, clock: LabelClock) -> Instant {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 3_600;
    const DAY: u64 = 86_400;
    let secs = now.saturating_duration_since(start).as_secs();
    let unit = match clock {
        LabelClock::Seconds => 1,
        LabelClock::Minutes => MINUTE,
        LabelClock::StatusTime if secs < MINUTE => 1,
        LabelClock::StatusTime if secs < HOUR => MINUTE,
        LabelClock::StatusTime if secs < DAY => HOUR,
        LabelClock::StatusTime => DAY,
    };
    start + Duration::from_secs((secs / unit + 1) * unit)
}

impl App {
    /// What the active terminal's header label counts from, and how, as
    /// `main_terminal_status_label` words it (a wait wins over Running).
    /// `None` for a remote terminal (see the module docs) or a label without
    /// a counter.
    pub(super) fn shown_label_clock(&self) -> Option<(Instant, LabelClock)> {
        let tid = self.state.active_terminal?;
        // #213: a dead terminal's header shows its static dead reason.
        if self.terminal_is_dead(tid) {
            return None;
        }
        let session = self.sessions.get(&tid);
        if session.is_none() && self.state.remote.get(tid).is_some() {
            return None;
        }
        if let Some(attn) = self.state.attention.get(&tid)
            && let Some(since) = attn.waiting_since()
        {
            let clock = match attn.header_wait_kind() {
                Some(_) => LabelClock::StatusTime,
                None => LabelClock::Minutes,
            };
            return Some((since, clock));
        }
        match session?.status() {
            SessionStatus::Running { start, .. } => Some((*start, LabelClock::Seconds)),
            _ => None,
        }
    }

    /// #160: the first instant at which the active terminal's residual
    /// "exit N in Ns" label is no longer shown, while it still shows at `now`.
    /// `None` when `main_terminal_status_label` words anything else (a wait,
    /// an agent in standby, a dead or remote terminal) or the label is gone.
    pub(super) fn shown_exit_label_end(&self, now: Instant) -> Option<Instant> {
        let tid = self.state.active_terminal?;
        if self.terminal_is_dead(tid) {
            return None;
        }
        let session = self.sessions.get(&tid)?;
        let waits = self
            .state
            .attention
            .get(&tid)
            .is_some_and(|attn| attn.waiting_since().is_some());
        if waits || session.is_osc7501_idle() {
            return None;
        }
        match session.status() {
            SessionStatus::Finished { finished_at, .. } => {
                // The label hides once strictly more than the fade time passed.
                let end = *finished_at + RESIDUAL_FADE_AFTER + Duration::from_millis(1);
                (now < end).then_some(end)
            }
            _ => None,
        }
    }

    /// Arm `DeadlineKind::StatusLabel` at the first ambient grid point at or
    /// after the shown label's next change (a counting label's next value, or
    /// the end of the residual exit label, #160), or disarm it when neither
    /// shows or the window is hidden. Runs before the hidden gate.
    pub(super) fn sync_status_label_deadline(&mut self, now: Instant) {
        let hidden = self.state.window_state.is_hidden();
        // #213: a shown notice replaces the label, so the one change to ask a
        // frame for is its expiry; the label's own counter is not visible.
        let notice_expiry = self
            .state
            .active_notice
            .as_ref()
            .map(|n| n.expires_at)
            .filter(|at| now < *at && !hidden);
        let boundary = if let Some(at) = notice_expiry {
            at
        } else {
            let clock = if hidden {
                None
            } else {
                self.shown_label_clock()
            };
            let exit_end = if hidden {
                None
            } else {
                self.shown_exit_label_end(now)
            };
            match (clock, exit_end) {
                (Some((start, clock)), _) => next_label_change(start, now, clock),
                // #160: the exit label counts nothing; its one change is its end.
                (None, Some(end)) => end,
                (None, None) => {
                    self.frame_deadlines.disarm(DeadlineKind::StatusLabel);
                    return;
                }
            }
        };
        let interval_ms = self.ambient_frame_interval_ms();
        // `snap_ambient` may round down by its slack; a frame before the
        // boundary would still show the old value.
        let at = self.frame_deadlines.snap_ambient(
            boundary + AMBIENT_SNAP_SLACK,
            Duration::from_millis(interval_ms),
        );
        if self.frame_deadlines.deadline_of(DeadlineKind::StatusLabel) == Some(at) {
            return;
        }
        // Replace (not keep the earlier): a label of another start must not
        // wake a frame at a change it never shows.
        self.frame_deadlines.disarm(DeadlineKind::StatusLabel);
        self.arm_frame_deadline(DeadlineKind::StatusLabel, at);
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{LabelClock, next_label_change};

    #[test]
    fn the_next_label_second_is_the_next_whole_second_from_the_start() {
        let start = Instant::now();
        let s = Duration::from_secs;
        let ms = Duration::from_millis;
        let next = |now| next_label_change(start, now, LabelClock::Seconds);
        assert_eq!(next(start), start + s(1));
        assert_eq!(next(start + ms(999)), start + s(1));
        assert_eq!(next(start + s(1)), start + s(2));
        assert_eq!(next(start + ms(4500)), start + s(5));
        // A clock read before the start counts from zero.
        assert_eq!(
            next_label_change(start + s(3), start, LabelClock::Seconds),
            start + s(4)
        );
    }

    #[test]
    fn a_status_time_label_changes_at_seconds_then_minute_hour_and_day_boundaries() {
        let start = Instant::now();
        let s = Duration::from_secs;
        let next = |at: u64| next_label_change(start, start + s(at), LabelClock::StatusTime);
        assert_eq!(next(3), start + s(4));
        assert_eq!(next(59), start + s(60));
        assert_eq!(next(60), start + s(120));
        assert_eq!(next(90), start + s(120));
        assert_eq!(next(3_599), start + s(3_600));
        assert_eq!(next(3_600), start + s(7_200));
        assert_eq!(next(86_399), start + s(86_400));
        assert_eq!(next(86_400 + 5), start + s(172_800));
    }

    #[test]
    fn a_minutes_label_changes_at_each_minute() {
        let start = Instant::now();
        let s = Duration::from_secs;
        let next = |at: u64| next_label_change(start, start + s(at), LabelClock::Minutes);
        assert_eq!(next(0), start + s(60));
        assert_eq!(next(10), start + s(60));
        assert_eq!(next(60), start + s(120));
        assert_eq!(next(4_000), start + s(4_020));
    }
}
