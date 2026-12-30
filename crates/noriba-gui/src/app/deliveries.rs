//! Phase A glue for the per-terminal delivery queues (#288): messaging and the
//! remote reply paste text into a terminal and may follow it with Enter. The
//! Enter is its own write, `enter_delay` after the paste. A queued delivery is
//! pasted only while its precondition still holds: a message needs the terminal
//! joined to messaging (and, for an Enter, auto-enter still on), a remote reply
//! needs it joined and sharing its screen; `sync_deliveries` re-checks that
//! before every step and drops only deliveries not yet pasted. The Enter of a
//! written paste is always written, unless the terminal dies, exits or closes.
//! While a program that speaks OSC 7501 has unfinished input, pastes wait:
//! until 3 minutes after the input stops, a pile-up or the `Deliver` button
//! (#438). What is held when that program goes away stays held until one is
//! there again or `Deliver` is pressed.

use std::time::Instant;

use super::App;
use super::DeadlineKind;
use super::delivery_queue::{Delivery, DeliverySource, Step, TerminalQueue};
use crate::session::HOLD_TIMEOUT;
use crate::state::ids::TerminalId;
use crate::state::project::TerminalStatus;

/// What `enqueue_delivery` did with a delivery.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::app) enum Enqueued {
    /// Queued (and written at once when nothing holds it back).
    Queued,
    /// Remote terminal, unknown terminal, not alive, or no session.
    NotRunning,
    /// The terminal's queue is at its limit.
    Full,
}

impl App {
    /// Queue `d` for `tid` and step the queues at once. A delivery refused while
    /// others are held for input releases that hold and is tried once more, so
    /// the hold does not fill the queue against it (#438).
    pub(in crate::app) fn enqueue_delivery(&mut self, tid: TerminalId, d: Delivery) -> Enqueued {
        if !self.delivery_target_alive(tid) {
            return Enqueued::NotRunning;
        }
        let len = d.text.len();
        let now = Instant::now();
        // A copy is kept only while a hold can be the reason for a refusal. A
        // parked queue is only released by a person.
        let parked = self.deliveries.get(&tid).is_some_and(|q| q.is_parked());
        let retry = (!parked && self.held_deliveries(tid, now) > 0).then(|| d.clone());
        let mut queued = self.deliveries.entry(tid).or_default().push(d);
        if !queued && let Some(d) = retry {
            self.deliver_held_now(tid);
            queued = self.deliveries.entry(tid).or_default().push(d);
        }
        if !queued {
            // Length only: message text never reaches a log.
            tracing::warn!(terminal = ?tid, len, "delivery queue full, delivery refused");
            return Enqueued::Full;
        }
        self.sync_deliveries(Instant::now());
        Enqueued::Queued
    }

    /// Hold the deliveries of a terminal just opened with a command until it is
    /// ready for input (bracketed paste on and quiet, or the gate timeout).
    /// Steps the queues so the `Delivery` deadline is armed.
    pub(in crate::app) fn gate_terminal(&mut self, tid: TerminalId, now: Instant) {
        self.deliveries.insert(tid, TerminalQueue::gated(now));
        self.sync_deliveries(now);
    }

    /// The terminal printed something at `now`: a gated queue waits for quiet again.
    pub(in crate::app) fn note_delivery_output(&mut self, tid: TerminalId, now: Instant) {
        if let Some(q) = self.deliveries.get_mut(&tid) {
            q.note_output(now);
        }
    }

    /// `Some((share_screen, auto_enter))` of the join when `tid` is joined to messaging on any
    /// project's host, `None` when it is not (or its project has no host).
    fn join_flags(&self, tid: TerminalId) -> Option<(bool, bool)> {
        self.messaging.values().find_map(|host| {
            host.terminals
                .get(&tid)
                .map(|info| (info.share_screen, info.auto_enter))
        })
    }

    /// A local terminal that is alive and has a session.
    fn delivery_target_alive(&self, tid: TerminalId) -> bool {
        !self.state.is_remote(tid)
            && self
                .state
                .find_terminal(tid)
                .is_some_and(|t| t.status == TerminalStatus::Alive)
            && self.sessions.contains_key(&tid)
    }

    /// Write the Enter of a delivery: a single `\r`, always its own write and
    /// never inside a paste bracket (Codex takes an Enter that arrives in the
    /// same write as the paste, or before it has taken the paste in, as a newline;
    /// #288, #310).
    /// CR on both OSes, exactly what the key encoder sends for the Enter key
    /// (`noriba_input::encode`). A cooked-mode PTY turns it into LF through
    /// ICRNL, and a raw-mode TUI (Ink, which Claude Code uses) only treats CR
    /// as "return"; LF is noriba's Shift / Ctrl+Enter "insert newline" and
    /// would be swallowed as a line break instead of submitting. `false` when
    /// the terminal has no session.
    fn write_enter(&mut self, tid: TerminalId) -> bool {
        let Some(session) = self.sessions.get_mut(&tid) else {
            return false;
        };
        let _ = session.send_input(b"\r", Instant::now());
        self.note_user_input(tid);
        true
    }

    /// Until when `tid`'s deliveries wait for unfinished input at `now` (#438).
    /// `None` unless the program speaks OSC 7501. A composition in the terminal
    /// is input not yet written, so it holds for as long as it lasts.
    pub(in crate::app) fn delivery_hold_until(
        &self,
        tid: TerminalId,
        now: Instant,
    ) -> Option<Instant> {
        let session = self.sessions.get(&tid)?;
        if !session.is_osc7501_active() {
            return None;
        }
        // A modal or the reply panel composes in its own text field.
        let composing = self.composition.is_some()
            && self.state.active_terminal == Some(tid)
            && self.state.modal_stack.is_empty()
            && !self.remote_input_has_focus();
        if composing {
            Some(now + HOLD_TIMEOUT)
        } else {
            session.input_hold_until()
        }
    }

    /// How many deliveries of `tid` wait for unfinished input.
    pub(crate) fn held_deliveries(&self, tid: TerminalId, now: Instant) -> usize {
        let hold_until = self.delivery_hold_until(tid, now);
        self.deliveries
            .get(&tid)
            .map_or(0, |q| q.held_len(now, hold_until))
    }

    /// Whether `tid`'s held deliveries are parked: their program is gone.
    pub(crate) fn held_deliveries_parked(&self, tid: TerminalId) -> bool {
        self.deliveries.get(&tid).is_some_and(|q| q.is_parked())
    }

    /// The `Deliver` button: stop holding `tid`'s queue and step it. `false` when
    /// nothing was held.
    pub(crate) fn deliver_held_now(&mut self, tid: TerminalId) -> bool {
        let now = Instant::now();
        if self.held_deliveries(tid, now) == 0 {
            return false;
        }
        if let Some(q) = self.deliveries.get_mut(&tid) {
            q.release_hold();
        }
        self.sync_deliveries(now);
        true
    }

    /// Phase A: write every delivery step that is due at `now` and arm
    /// `DeadlineKind::Delivery` for the earliest one still ahead. Also records
    /// the held counts and asks for a full frame when they change (#438).
    pub(crate) fn sync_deliveries(&mut self, now: Instant) {
        let ids: Vec<TerminalId> = self.deliveries.keys().copied().collect();
        let mut earliest: Option<Instant> = None;
        let mut wrote = false;
        let mut held = std::collections::HashMap::new();
        for tid in ids {
            let Some(mut queue) = self.deliveries.remove(&tid) else {
                continue;
            };
            // A delivery not yet pasted outlives neither the join nor, for a remote
            // reply, the screen sharing it was accepted under; a message that wants
            // an Enter also needs the join to still have auto-enter on (a message
            // without an Enter never needed it). A pending Enter is never dropped
            // here: its paste is already on the input line, and a dropped Enter
            // would leave that text for a later delivery's Enter to submit too.
            let joined = self.join_flags(tid);
            let mut dropped = 0;
            match joined {
                None => dropped += queue.drop_source(DeliverySource::Message),
                Some((_, false)) => dropped += queue.drop_entering(DeliverySource::Message),
                Some((_, true)) => {}
            }
            if !matches!(joined, Some((true, _))) {
                dropped += queue.drop_source(DeliverySource::RemoteReply);
            }
            if dropped > 0 {
                // Count only: message text never reaches a log.
                tracing::debug!(terminal = ?tid, dropped, "queued deliveries dropped: precondition lost");
            }
            queue.follow_program(
                self.sessions
                    .get(&tid)
                    .is_some_and(|s| s.is_osc7501_active()),
            );
            loop {
                let alive = self.delivery_target_alive(tid);
                let bracketed = self
                    .sessions
                    .get(&tid)
                    .is_some_and(|s| s.bracketed_paste_active());
                // Asked every step: a paste just written is unfinished input itself.
                let hold_until = self.delivery_hold_until(tid, now);
                match queue.step(now, alive, bracketed, hold_until) {
                    Step::Paste(d) => {
                        if self.paste_into(tid, &d.text, d.allow_newlines) {
                            queue.pasted(&d, now);
                            wrote = true;
                            // The wait a reply answers ends when the reply is written,
                            // not when it is accepted: it may be held for input first.
                            if d.source == DeliverySource::RemoteReply {
                                self.acknowledge_wait(tid);
                            }
                        } else {
                            queue.paste_failed();
                        }
                    }
                    Step::Enter => {
                        wrote |= self.write_enter(tid);
                    }
                    Step::Wait(at) => {
                        earliest = Some(earliest.map_or(at, |e| e.min(at)));
                        break;
                    }
                    Step::Idle => break,
                }
            }
            let hold_until = self.delivery_hold_until(tid, now);
            queue.note_input_hold(now, hold_until);
            let count = queue.held_len(now, hold_until);
            if count > 0 {
                held.insert(tid, count);
            }
            if !queue.is_idle() {
                self.deliveries.insert(tid, queue);
            }
        }
        self.frame_deadlines.disarm(DeadlineKind::Delivery);
        // Ask for this deadline itself, not the earliest: while the window is hidden a past
        // deadline of another kind stays armed (only Phase B clears it), and asking for that one
        // redraws at once on macOS, so Phase A would spin until the queue stops waiting.
        if let Some(at) = earliest
            && self
                .frame_deadlines
                .arm(DeadlineKind::Delivery, at, now)
                .is_some()
        {
            self.window().request_frame_at(at);
        }
        if wrote {
            self.mark_dirty();
        }
        // A hold can begin or end without a byte written: the indicator still needs a frame.
        let held_changed = held != self.held_counts;
        if held_changed {
            self.held_counts = held;
            self.frame_policy.note_external_change();
        }
        if wrote || held_changed {
            self.invalidate();
        }
    }
}
