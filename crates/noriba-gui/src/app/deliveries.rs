//! Phase A glue for the per-terminal delivery queues (#288): messaging and the
//! remote reply paste text into a terminal and may follow it with Enter. The
//! Enter is its own write, `ENTER_DELAY` after the paste. A queued delivery is
//! written only while its precondition still holds: a message needs the
//! terminal joined to messaging, a remote reply needs it joined and sharing its
//! screen; `sync_deliveries` re-checks that before every step.

use std::time::Instant;

use super::App;
use super::DeadlineKind;
use super::delivery_queue::{Delivery, DeliverySource, Dropped, Step, TerminalQueue};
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
    /// Queue `d` for `tid` and step the queues at once.
    pub(in crate::app) fn enqueue_delivery(&mut self, tid: TerminalId, d: Delivery) -> Enqueued {
        if !self.delivery_target_alive(tid) {
            return Enqueued::NotRunning;
        }
        let len = d.text.len();
        if !self.deliveries.entry(tid).or_default().push(d) {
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

    /// `Some((share_screen, auto_enter))` when `tid` is joined to messaging on any
    /// project's host, `None` when it is not (or its project has no host).
    fn joined_sharing(&self, tid: TerminalId) -> Option<(bool, bool)> {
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
    /// same write as the paste, or within ~120 ms of it, as a newline; #288).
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
        let _ = session.send(b"\r");
        self.note_user_input(tid);
        true
    }

    /// Phase A: write every delivery step that is due at `now` and arm
    /// `DeadlineKind::Delivery` for the earliest one still ahead.
    pub(crate) fn sync_deliveries(&mut self, now: Instant) {
        let ids: Vec<TerminalId> = self.deliveries.keys().copied().collect();
        let mut earliest: Option<Instant> = None;
        let mut wrote = false;
        for tid in ids {
            let Some(mut queue) = self.deliveries.remove(&tid) else {
                continue;
            };
            // A delivery (and its pending Enter) outlives neither the join nor,
            // for a remote reply, the screen sharing it was accepted under; a
            // message that wants an Enter also needs the join to still have
            // auto-enter on (a message without an Enter never needed it).
            let joined = self.joined_sharing(tid);
            let mut dropped = Dropped::default();
            let mut absorb = |d: Dropped| {
                dropped.count += d.count;
                dropped.enter |= d.enter;
            };
            match joined {
                None => absorb(queue.drop_source(DeliverySource::Message)),
                Some((_, false)) => absorb(queue.drop_entering(DeliverySource::Message)),
                Some((_, true)) => {}
            }
            if !matches!(joined, Some((true, _))) {
                absorb(queue.drop_source(DeliverySource::RemoteReply));
            }
            // A dropped Enter leaves its paste on the input line: whatever is queued
            // behind it would be submitted together with it (F3), so it goes too.
            if dropped.enter {
                dropped.count += queue.clear_waiting();
            }
            let dropped = dropped.count;
            if dropped > 0 {
                // Count only: message text never reaches a log.
                tracing::debug!(terminal = ?tid, dropped, "queued deliveries dropped: precondition lost");
            }
            loop {
                let alive = self.delivery_target_alive(tid);
                let bracketed = self
                    .sessions
                    .get(&tid)
                    .is_some_and(|s| s.bracketed_paste_active());
                match queue.step(now, alive, bracketed) {
                    Step::Paste(d) => {
                        if self.paste_into(tid, &d.text, d.allow_newlines) {
                            queue.pasted(&d, now);
                            wrote = true;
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
            if !queue.is_idle() {
                self.deliveries.insert(tid, queue);
            }
        }
        self.frame_deadlines.disarm(DeadlineKind::Delivery);
        if let Some(at) = earliest {
            self.arm_frame_deadline(DeadlineKind::Delivery, at);
        }
        if wrote {
            self.mark_dirty();
            self.invalidate();
        }
    }
}
