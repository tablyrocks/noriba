//! The queue of messages a host has received for its joined terminals (Phase A drains it).
//!
//! Two producers fill it: the listener's peer threads (a message from another PC) and the same-noriba path
//! (a message from a terminal of the same project host, spec 5.3). It is bounded and never waits on anything
//! but its own short lock.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use noriba_messaging::protocol::MessagePayload;
use noriba_pty::WakeFn;

use super::IncomingMessage;
use crate::messaging::guard::ProjectGuard;

/// Messages held at once: more are dropped, counted and logged (spec 5.3).
pub const INCOMING_QUEUE_CAP: usize = 256;

pub struct IncomingQueue {
    queue: Mutex<Vec<IncomingMessage>>,
    cap: usize,
    dropped: AtomicU64,
    wake: WakeFn,
    /// The host's own handle on the project's guard: a host whose credential epoch has ended takes nothing in, and
    /// what it does take in is stamped with the epoch it belongs to.
    guard: ProjectGuard,
}

impl IncomingQueue {
    pub fn new(wake: WakeFn, guard: ProjectGuard) -> Self {
        Self::with_cap(wake, INCOMING_QUEUE_CAP, guard)
    }

    pub fn with_cap(wake: WakeFn, cap: usize, guard: ProjectGuard) -> Self {
        Self {
            queue: Mutex::new(Vec::new()),
            cap,
            dropped: AtomicU64::new(0),
            wake,
            guard,
        }
    }

    /// Queue `msg` under the epoch of this queue's host and wake the UI thread; `false` (the message is dropped,
    /// counted and logged) when `cap` messages are already waiting. A host whose credential epoch has ended takes
    /// nothing in: the message is dropped and counted as an epoch discard (spec 5.7). Never waits for anything but
    /// the queue's own short lock.
    ///
    /// The stale check and the insert are one critical section under the queue lock, and the cutover drains under
    /// the same lock after the guard advanced: a racing push is either in the queue when it is drained (and counted
    /// there) or refused and counted here. The lock order is queue, then guard; nothing takes them the other way.
    pub fn push(&self, mut msg: IncomingMessage) -> bool {
        let q = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        if self.guard.is_stale() {
            drop(q);
            self.guard.add_epoch_discards(1);
            return false;
        }
        msg.epoch = self.guard.epoch();
        self.insert(q, msg)
    }

    /// `push` of a message whose epoch stamp is already set (the test seam sets it explicitly), with no stale check.
    #[cfg(any(test, feature = "test-support"))]
    pub(super) fn push_stamped(&self, msg: IncomingMessage) -> bool {
        self.insert(
            self.queue.lock().unwrap_or_else(PoisonError::into_inner),
            msg,
        )
    }

    /// Insert under the caller's lock, release it, and wake; `false` when the queue is full.
    fn insert(&self, mut q: MutexGuard<'_, Vec<IncomingMessage>>, msg: IncomingMessage) -> bool {
        if q.len() >= self.cap {
            drop(q);
            let n = self.dropped.fetch_add(1, Ordering::Relaxed) + 1;
            // The kind and the count only, never the text; a flood logs once in 64.
            if n == 1 || n.is_multiple_of(64) {
                tracing::warn!(
                    "messaging: incoming queue full ({} waiting); {n} message(s) dropped so far",
                    self.cap
                );
            }
            return false;
        }
        q.push(msg);
        drop(q);
        (self.wake)();
        true
    }

    /// Test seam: holds the queue lock, so a test can park a producer between its entry and its insert.
    #[cfg(test)]
    pub(super) fn hold_lock_for_test(&self) -> MutexGuard<'_, Vec<IncomingMessage>> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn drain(&self) -> Vec<IncomingMessage> {
        std::mem::take(&mut *self.queue.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// How many messages were dropped because the queue was full.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

impl From<MessagePayload> for IncomingMessage {
    fn from(p: MessagePayload) -> Self {
        Self {
            target_id: p.target_id,
            target_role: p.target_role,
            content: p.content,
            no_enter: p.no_enter,
            sender_host: p.sender_host,
            sender_term: p.sender_term,
            sender_role: p.sender_role,
            epoch: 0,
        }
    }
}
