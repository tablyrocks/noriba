//! Per-terminal queue of text deliveries (#288).
//!
//! Messaging and the remote reply paste text into a terminal and may follow it
//! with Enter. Codex takes an Enter that arrives in the same write as the paste
//! (or before it has taken the paste in) as a newline, so the Enter is its own
//! write, `enter_delay` after the paste. This queue keeps the deliveries of one
//! terminal in order, never lets the next paste overtake the previous Enter,
//! and has no Enter for a paste that was not written. Once a paste is written its
//! Enter is always written (a lost precondition drops only deliveries not yet
//! pasted); only a terminal that is gone drops a pending Enter.
//!
//! A queue whose deliveries were held for input when their program went away is
//! parked (#438): nothing of it is pasted to what reads the terminal next, until
//! a program that speaks OSC 7501 is there again or a person releases it.
//!
//! Pure state machine: no `App`, no PTY, no clock. The caller passes the time
//! in and performs the writes the returned `Step` asks for.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The shortest time between a paste and its Enter, which is its own write (#288):
/// Codex takes an Enter that follows a fast run of characters at once as a newline.
pub(crate) const ENTER_DELAY: Duration = Duration::from_millis(300);
/// What each character of a paste adds to `ENTER_DELAY` (#310): Codex on Windows
/// takes a paste in at about 0.8 ms per character (100 ms + 0.8 ms each, measured
/// up to 4,068 characters) and takes an Enter that arrives before the end as a
/// line break of the paste. Characters, not bytes: 400 Japanese characters took
/// what 400 ASCII ones do.
pub(crate) const ENTER_DELAY_PER_CHAR: Duration = Duration::from_millis(2);
/// The longest time between a paste and its Enter, whatever the length.
pub(crate) const ENTER_DELAY_MAX: Duration = Duration::from_secs(30);
/// A terminal counts as ready once `?2004h` is on and it has printed nothing for this long.
pub(crate) const READY_QUIET: Duration = Duration::from_secs(1);
/// A terminal that is still not ready this long after it was opened gets its deliveries anyway.
pub(crate) const GATE_TIMEOUT: Duration = Duration::from_secs(30);
/// Most deliveries one terminal's queue holds.
pub(crate) const MAX_QUEUED_DELIVERIES: usize = 16;
/// Most text bytes one terminal's queue holds.
pub(crate) const MAX_QUEUED_BYTES: usize = 256 * 1024;
/// A queue with this many deliveries waiting stops holding them for unfinished input
/// (#438): half the limit, so deliveries that arrive while it drains still fit.
pub(crate) const HOLD_RELEASE_DELIVERIES: usize = 8;
/// The same for the queued text bytes.
pub(crate) const HOLD_RELEASE_BYTES: usize = 128 * 1024;

/// How long after the paste of `text` its Enter is written:
/// `ENTER_DELAY` plus `ENTER_DELAY_PER_CHAR` per character, `ENTER_DELAY_MAX` at most.
pub(crate) fn enter_delay(text: &str) -> Duration {
    let chars = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
    ENTER_DELAY
        .saturating_add(ENTER_DELAY_PER_CHAR.saturating_mul(chars))
        .min(ENTER_DELAY_MAX)
}

/// Who queued a delivery; it decides what the delivery needs to still be written
/// (a message: joined; a remote reply: joined and sharing the screen).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DeliverySource {
    Message,
    RemoteReply,
}

/// One text to paste into a terminal, with an optional Enter after it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Delivery {
    pub text: String,
    pub enter: bool,
    pub allow_newlines: bool,
    pub source: DeliverySource,
}

/// What the caller must do next for one terminal.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    /// Write this paste now, then call `pasted` or `paste_failed`.
    Paste(Delivery),
    /// Write `\r` now.
    Enter,
    /// Nothing to write before this time.
    Wait(Instant),
    /// Nothing to do and no time to wait for: nothing queued, or the queue is parked.
    Idle,
}

/// Holds a terminal opened with a command back until it is ready for input.
#[derive(Clone, Copy, Debug)]
struct StartupGate {
    opened_at: Instant,
    last_output_at: Instant,
}

#[derive(Default, Debug)]
pub(crate) struct TerminalQueue {
    waiting: VecDeque<Delivery>,
    queued_bytes: usize,
    /// When the pending Enter is due. Once a paste is written its Enter is always
    /// written, whatever happens to the join; only the terminal dying, exiting or
    /// closing drops it.
    enter_due: Option<Instant>,
    gate: Option<StartupGate>,
    /// The input hold is off (piled up, or released by hand) until nothing waits.
    hold_released: bool,
    /// The input hold covered what waits when it was last looked at.
    input_held: bool,
    /// Held for a program that is gone: nothing is pasted, with no time limit.
    parked: bool,
}

impl TerminalQueue {
    /// A queue for a terminal opened at `now` by `terminal open` with a command:
    /// deliveries are held until the terminal is ready.
    pub(crate) fn gated(now: Instant) -> Self {
        Self {
            gate: Some(StartupGate {
                opened_at: now,
                last_output_at: now,
            }),
            ..Self::default()
        }
    }

    /// The terminal printed something at `now` (ignored once the gate is gone).
    pub(crate) fn note_output(&mut self, now: Instant) {
        if let Some(gate) = &mut self.gate {
            gate.last_output_at = now;
        }
    }

    /// Whether the startup gate is still up.
    pub(crate) fn is_gated(&self) -> bool {
        self.gate.is_some()
    }

    /// Queue `d`; `false` (and nothing queued) when a limit would be exceeded.
    pub(crate) fn push(&mut self, d: Delivery) -> bool {
        if self.waiting.len() >= MAX_QUEUED_DELIVERIES
            || self.queued_bytes.saturating_add(d.text.len()) > MAX_QUEUED_BYTES
        {
            return false;
        }
        self.queued_bytes += d.text.len();
        self.waiting.push_back(d);
        let piled_up = self.waiting.len() >= HOLD_RELEASE_DELIVERIES
            || self.queued_bytes >= HOLD_RELEASE_BYTES;
        if piled_up && !self.parked {
            self.hold_released = true;
        }
        true
    }

    /// The next action at `now`. `alive == false` empties the queue and returns `Idle`.
    /// `bracketed` is whether the terminal has bracketed paste on; while the startup
    /// gate is up nothing is pasted until it is on and the output has been quiet.
    /// `hold_until` is until when the terminal has unfinished input (#438): no
    /// paste before that time, unless the hold is released. It never delays an Enter.
    pub(crate) fn step(
        &mut self,
        now: Instant,
        alive: bool,
        bracketed: bool,
        hold_until: Option<Instant>,
    ) -> Step {
        if !alive {
            self.waiting.clear();
            self.queued_bytes = 0;
            self.enter_due = None;
            self.gate = None;
            self.end_release_if_nothing_waits();
            return Step::Idle;
        }
        if let Some(at) = self.enter_due {
            if now >= at {
                self.enter_due = None;
                return Step::Enter;
            }
            return Step::Wait(at);
        }
        if let Some(gate) = self.gate {
            let timeout = gate.opened_at + GATE_TIMEOUT;
            let quiet_at = gate.last_output_at + READY_QUIET;
            if now >= timeout {
                // A command that never turns bracketed paste on reaches the timeout
                // with nothing queued; only a timeout with waiting deliveries is notable.
                if !self.waiting.is_empty() {
                    tracing::warn!(
                        waiting = self.waiting.len(),
                        "delivery gate timed out before the terminal was ready"
                    );
                }
                self.gate = None;
            } else if bracketed && now >= quiet_at {
                self.gate = None;
            } else {
                let ready_at = if bracketed {
                    quiet_at.min(timeout)
                } else {
                    timeout
                };
                return Step::Wait(ready_at);
            }
        }
        if self.parked && !self.waiting.is_empty() {
            return Step::Idle;
        }
        if let Some(until) = self.input_hold(now, hold_until) {
            return Step::Wait(until);
        }
        match self.waiting.pop_front() {
            Some(d) => {
                self.queued_bytes -= d.text.len();
                self.end_release_if_nothing_waits();
                Step::Paste(d)
            }
            None => Step::Idle,
        }
    }

    /// The time the input hold keeps the next paste until, when it is in force at `now`.
    fn input_hold(&self, now: Instant, hold_until: Option<Instant>) -> Option<Instant> {
        hold_until.filter(|&until| now < until && !self.hold_released && !self.waiting.is_empty())
    }

    /// Whether the terminal's program speaks OSC 7501 now; call it before the
    /// steps. Without one, deliveries that were held for input are parked. So is
    /// what still waits when the program exits during a drain, whether the
    /// release came from a pile-up or from `release_hold`.
    pub(crate) fn follow_program(&mut self, speaks: bool) {
        if speaks {
            self.parked = false;
        } else if self.input_held {
            self.parked = true;
            self.hold_released = false;
        }
    }

    /// Remember whether input holds what waits; call it after the steps. A
    /// pending Enter, the startup gate or a release do not change the answer.
    pub(crate) fn note_input_hold(&mut self, now: Instant, hold_until: Option<Instant>) {
        self.input_held = !self.waiting.is_empty() && hold_until.is_some_and(|until| now < until);
    }

    /// Whether the queue is parked.
    pub(crate) fn is_parked(&self) -> bool {
        self.parked
    }

    /// Stop holding for input until nothing waits, a parked queue included. With nothing waiting it does
    /// nothing, so it cannot release a later delivery of a queue that is still alive
    /// (an Enter pending, or the startup gate up).
    pub(crate) fn release_hold(&mut self) {
        if !self.waiting.is_empty() {
            self.hold_released = true;
            self.input_held = false;
            self.parked = false;
        }
    }

    /// How many deliveries wait because of `hold_until` at `now`, or are parked: 0
    /// when none, when released, or while a pending Enter or the startup gate is
    /// what they wait for. A parked queue counts whatever else it waits for.
    pub(crate) fn held_len(&self, now: Instant, hold_until: Option<Instant>) -> usize {
        if self.parked {
            return self.waiting.len();
        }
        if self.enter_due.is_some() || self.gate.is_some() {
            return 0;
        }
        self.input_hold(now, hold_until)
            .map_or(0, |_| self.waiting.len())
    }

    /// The paste returned by `step` was written at `now`; its Enter, if it has one, is due `enter_delay` of its text later.
    pub(crate) fn pasted(&mut self, d: &Delivery, now: Instant) {
        if d.enter {
            self.enter_due = Some(now + enter_delay(&d.text));
        }
    }

    /// The paste returned by `step` could not be written: no Enter follows.
    pub(crate) fn paste_failed(&mut self) {
        self.enter_due = None;
    }

    /// Drop the queued deliveries of `source` that are not yet pasted. A pending
    /// Enter is never touched: its paste is already on the terminal's input line,
    /// and dropping the Enter would leave that text for a later delivery's Enter to
    /// submit together with its own. `sync_deliveries` calls it for each source
    /// whose precondition (joined; joined and sharing the screen) no longer holds.
    /// Returns how many deliveries were dropped.
    pub(crate) fn drop_source(&mut self, source: DeliverySource) -> usize {
        self.drop_where(source, false)
    }

    /// Like `drop_source`, but only the deliveries of `source` that want an Enter:
    /// a delivery without one never needed what was withdrawn (auto-enter) and stays
    /// queued. A pending Enter stays too.
    pub(crate) fn drop_entering(&mut self, source: DeliverySource) -> usize {
        self.drop_where(source, true)
    }

    fn drop_where(&mut self, source: DeliverySource, only_entering: bool) -> usize {
        let before = self.waiting.len();
        self.waiting
            .retain(|d| !(d.source == source && (d.enter || !only_entering)));
        self.queued_bytes = self.waiting.iter().map(|d| d.text.len()).sum();
        self.end_release_if_nothing_waits();
        before - self.waiting.len()
    }

    /// A release covers what waits: once that is gone, the next delivery is held again.
    fn end_release_if_nothing_waits(&mut self) {
        if self.waiting.is_empty() {
            self.hold_released = false;
            self.input_held = false;
            self.parked = false;
        }
    }

    /// Test-only: how many deliveries wait to be pasted.
    #[cfg(test)]
    pub(crate) fn queued_len(&self) -> usize {
        self.waiting.len()
    }

    /// Nothing queued, no Enter pending and no startup gate.
    pub(crate) fn is_idle(&self) -> bool {
        self.waiting.is_empty() && self.enter_due.is_none() && self.gate.is_none()
    }
}

#[cfg(test)]
mod tests;
