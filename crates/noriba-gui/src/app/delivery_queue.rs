//! Per-terminal queue of text deliveries (#288).
//!
//! Messaging and the remote reply paste text into a terminal and may follow it
//! with Enter. Codex takes an Enter that arrives in the same write as the paste
//! (or within ~120 ms of it) as a newline, so the Enter is its own write,
//! `ENTER_DELAY` after the paste. This queue keeps the deliveries of one
//! terminal in order, never lets the next paste overtake the previous Enter,
//! and drops an Enter whose paste was not written or whose terminal is gone.
//!
//! Pure state machine: no `App`, no PTY, no clock. The caller passes the time
//! in and performs the writes the returned `Step` asks for.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How long after a paste its Enter is written, as its own write (#288):
/// Codex takes an Enter within 120 ms of a fast run of characters as a newline.
pub(crate) const ENTER_DELAY: Duration = Duration::from_millis(300);
/// A terminal counts as ready once `?2004h` is on and it has printed nothing for this long.
pub(crate) const READY_QUIET: Duration = Duration::from_secs(1);
/// A terminal that is still not ready this long after it was opened gets its deliveries anyway.
pub(crate) const GATE_TIMEOUT: Duration = Duration::from_secs(30);
/// Most deliveries one terminal's queue holds.
pub(crate) const MAX_QUEUED_DELIVERIES: usize = 16;
/// Most text bytes one terminal's queue holds.
pub(crate) const MAX_QUEUED_BYTES: usize = 256 * 1024;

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

/// What a `drop_*` call removed.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Dropped {
    /// Queued deliveries plus a pending Enter that were dropped.
    pub count: usize,
    /// Whether a pending Enter (its paste already written) was among them.
    pub enter: bool,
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
    /// Nothing queued.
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
    /// When the pending Enter is due, and the source of the paste it follows.
    enter_due: Option<(Instant, DeliverySource)>,
    gate: Option<StartupGate>,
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
        true
    }

    /// The next action at `now`. `alive == false` empties the queue and returns `Idle`.
    /// `bracketed` is whether the terminal has bracketed paste on; while the startup
    /// gate is up nothing is pasted until it is on and the output has been quiet.
    pub(crate) fn step(&mut self, now: Instant, alive: bool, bracketed: bool) -> Step {
        if !alive {
            self.waiting.clear();
            self.queued_bytes = 0;
            self.enter_due = None;
            self.gate = None;
            return Step::Idle;
        }
        if let Some((at, _)) = self.enter_due {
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
                tracing::warn!("delivery gate timed out before the terminal was ready");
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
        match self.waiting.pop_front() {
            Some(d) => {
                self.queued_bytes -= d.text.len();
                Step::Paste(d)
            }
            None => Step::Idle,
        }
    }

    /// The paste returned by `step` was written at `now`; its Enter, if it has one, is due `ENTER_DELAY` later.
    pub(crate) fn pasted(&mut self, d: &Delivery, now: Instant) {
        if d.enter {
            self.enter_due = Some((now + ENTER_DELAY, d.source));
        }
    }

    /// The paste returned by `step` could not be written: no Enter follows.
    pub(crate) fn paste_failed(&mut self) {
        self.enter_due = None;
    }

    /// Drop the queued deliveries of `source` and a pending Enter whose paste came from
    /// `source`; a pending Enter of the other source stays. `sync_deliveries` calls it
    /// for each source whose precondition (joined; joined and sharing the screen) no
    /// longer holds. Reports how many deliveries and Enters were dropped, and whether
    /// a pending Enter was among them.
    pub(crate) fn drop_source(&mut self, source: DeliverySource) -> Dropped {
        self.drop_where(source, false)
    }

    /// Like `drop_source`, but only the deliveries of `source` that want an Enter
    /// (and a pending Enter of a `source` paste): a delivery without an Enter never
    /// needed what was withdrawn (auto-enter) and stays queued.
    pub(crate) fn drop_entering(&mut self, source: DeliverySource) -> Dropped {
        self.drop_where(source, true)
    }

    fn drop_where(&mut self, source: DeliverySource, only_entering: bool) -> Dropped {
        let mut dropped = Dropped::default();
        if matches!(self.enter_due, Some((_, s)) if s == source) {
            self.enter_due = None;
            dropped.count += 1;
            dropped.enter = true;
        }
        let before = self.waiting.len();
        self.waiting
            .retain(|d| !(d.source == source && (d.enter || !only_entering)));
        dropped.count += before - self.waiting.len();
        self.queued_bytes = self.waiting.iter().map(|d| d.text.len()).sum();
        dropped
    }

    /// Drop every queued delivery, whatever its source, and return how many. The
    /// caller does this after a pending Enter was dropped: that paste is still on
    /// the input line, and the next delivery's Enter would submit both texts as one
    /// input. The startup gate stays (the terminal may still be starting up).
    pub(crate) fn clear_waiting(&mut self) -> usize {
        let n = self.waiting.len();
        self.waiting.clear();
        self.queued_bytes = 0;
        n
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
