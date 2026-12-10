//! The queue of messages a host has received for its joined terminals (Phase A drains it).
//!
//! Two producers fill it: the listener's peer threads (a message from another PC) and the same-noriba path
//! (a message from a terminal of the same project host, spec 5.3). It is bounded and never waits on anything
//! but its own short lock.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use noriba_messaging::protocol::MessagePayload;
use noriba_pty::WakeFn;

use super::IncomingMessage;

/// Messages held at once: more are dropped, counted and logged (spec 5.3).
pub const INCOMING_QUEUE_CAP: usize = 256;

pub struct IncomingQueue {
    queue: Mutex<Vec<IncomingMessage>>,
    cap: usize,
    dropped: AtomicU64,
    wake: WakeFn,
}

impl IncomingQueue {
    pub fn new(wake: WakeFn) -> Self {
        Self::with_cap(wake, INCOMING_QUEUE_CAP)
    }

    pub fn with_cap(wake: WakeFn, cap: usize) -> Self {
        Self {
            queue: Mutex::new(Vec::new()),
            cap,
            dropped: AtomicU64::new(0),
            wake,
        }
    }

    /// Queue `msg` and wake the UI thread; `false` (the message is dropped, counted and logged) when `cap`
    /// messages are already waiting. Never waits for anything but the queue's own short lock.
    pub fn push(&self, msg: IncomingMessage) -> bool {
        {
            let mut q = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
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
        }
        (self.wake)();
        true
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
        }
    }
}
