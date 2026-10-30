//! #158 (Ruling R9): keep the elapsed time of the main terminal's header
//! label live without repainting from inside `render`.
//!
//! The "Running — Ns" label of the active terminal changes once a second, so
//! a frame is asked for at the next whole second of the label actually shown,
//! on the shared ambient grid (#148): an agent at work usually emits output,
//! whose `AmbientOutput` frames land on the same grid, so the second tick
//! mostly shares a frame instead of adding one, and it is at most one grid
//! interval late (100 ms, 250 ms when background ticks are deferred). A deadline
//! wakes an unfocused window with no output too, and nothing invalidates while
//! a frame renders (on macOS that queued a second full frame).
//!
//! The waiting label (v0.4.23) changes once a minute and is re-requested when
//! the shown minute changes.

use std::time::{Duration, Instant};

use super::frame_deadlines::AMBIENT_SNAP_SLACK;
use super::{App, DeadlineKind};
use crate::attention::Attention;
use crate::state::session_status::SessionStatus;

/// The next instant after `now` at which a label counting whole seconds
/// from `start` shows a new value (pure).
pub(crate) fn next_label_second(start: Instant, now: Instant) -> Instant {
    let secs = now.saturating_duration_since(start).as_secs();
    start + Duration::from_secs(secs + 1)
}

impl App {
    /// When the active terminal's header shows "Running — Ns": the start of
    /// the command it counts from. `None` for a remote terminal, a waiting
    /// one (the wait label wins, as in `main_terminal_status_label`) or one
    /// that does not run.
    pub(super) fn running_label_start(&self) -> Option<Instant> {
        let tid = self.state.active_terminal?;
        let session = self.sessions.get(&tid)?;
        if self
            .state
            .attention
            .get(&tid)
            .and_then(Attention::waiting_since)
            .is_some()
        {
            return None;
        }
        match session.status() {
            SessionStatus::Running { start, .. } => Some(*start),
            _ => None,
        }
    }

    /// Arm `DeadlineKind::RunningLabel` at the first ambient grid point at or
    /// after the next whole second of the shown Running label, or disarm it
    /// when no Running label shows.
    pub(super) fn sync_running_label_deadline(&mut self, now: Instant) {
        let Some(start) = self.running_label_start() else {
            self.frame_deadlines.disarm(DeadlineKind::RunningLabel);
            return;
        };
        let boundary = next_label_second(start, now);
        let interval_ms = self.ambient_frame_interval_ms();
        // `snap_ambient` may round down by its slack; a frame before the
        // boundary would still show the old second.
        let at = self.frame_deadlines.snap_ambient(
            boundary + AMBIENT_SNAP_SLACK,
            Duration::from_millis(interval_ms),
        );
        if self.frame_deadlines.deadline_of(DeadlineKind::RunningLabel) == Some(at) {
            return;
        }
        // Replace (not keep the earlier): a label of another start must not
        // wake a frame at a second it never shows.
        self.frame_deadlines.disarm(DeadlineKind::RunningLabel);
        self.arm_frame_deadline(DeadlineKind::RunningLabel, at);
    }

    /// v0.4.23: the waiting label changes once a minute. Repaint when the
    /// shown minute changes (the cursor blink keeps frames coming while the
    /// window is focused).
    pub(super) fn sync_waiting_label_frame(&mut self) {
        let waiting_minute = self
            .state
            .active_terminal
            .and_then(|tid| self.state.attention.get(&tid))
            .and_then(Attention::waiting_since)
            .map(|since| {
                let s = since.elapsed().as_secs();
                if s < 60 { s } else { 60 + s / 60 }
            });
        if waiting_minute.is_some() && waiting_minute != self.last_waiting_label_minute {
            self.window().request_frame_after_render();
        }
        self.last_waiting_label_minute = waiting_minute;
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::next_label_second;

    #[test]
    fn the_next_label_second_is_the_next_whole_second_from_the_start() {
        let start = Instant::now();
        let s = Duration::from_secs;
        let ms = Duration::from_millis;
        assert_eq!(next_label_second(start, start), start + s(1));
        assert_eq!(next_label_second(start, start + ms(999)), start + s(1));
        assert_eq!(next_label_second(start, start + s(1)), start + s(2));
        assert_eq!(next_label_second(start, start + ms(4500)), start + s(5));
        // A clock read before the start counts from zero.
        assert_eq!(next_label_second(start + s(3), start), start + s(4));
    }
}
