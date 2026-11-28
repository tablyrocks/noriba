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
/// Most deliveries one terminal's queue holds.
pub(crate) const MAX_QUEUED_DELIVERIES: usize = 16;
/// Most text bytes one terminal's queue holds.
pub(crate) const MAX_QUEUED_BYTES: usize = 256 * 1024;

/// Who queued a delivery (a `msg leave` drops only `Message` ones).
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
    /// Nothing queued.
    Idle,
}

#[derive(Default, Debug)]
pub(crate) struct TerminalQueue {
    waiting: VecDeque<Delivery>,
    queued_bytes: usize,
    enter_due: Option<Instant>,
}

impl TerminalQueue {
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
    pub(crate) fn step(&mut self, now: Instant, alive: bool) -> Step {
        if !alive {
            self.waiting.clear();
            self.queued_bytes = 0;
            self.enter_due = None;
            return Step::Idle;
        }
        if let Some(at) = self.enter_due {
            if now >= at {
                self.enter_due = None;
                return Step::Enter;
            }
            return Step::Wait(at);
        }
        match self.waiting.pop_front() {
            Some(d) => {
                self.queued_bytes -= d.text.len();
                Step::Paste(d)
            }
            None => Step::Idle,
        }
    }

    /// The paste returned by `step` was written at `now`.
    pub(crate) fn pasted(&mut self, enter: bool, now: Instant) {
        if enter {
            self.enter_due = Some(now + ENTER_DELAY);
        }
    }

    /// The paste returned by `step` could not be written: no Enter follows.
    pub(crate) fn paste_failed(&mut self) {
        self.enter_due = None;
    }

    /// Drop queued deliveries of `source` (a pending Enter stays: its paste is already in the terminal).
    pub(crate) fn drop_source(&mut self, source: DeliverySource) {
        self.waiting.retain(|d| d.source != source);
        self.queued_bytes = self.waiting.iter().map(|d| d.text.len()).sum();
    }

    /// Nothing queued and no Enter pending.
    pub(crate) fn is_idle(&self) -> bool {
        self.waiting.is_empty() && self.enter_due.is_none()
    }
}

#[cfg(test)]
mod tests;
