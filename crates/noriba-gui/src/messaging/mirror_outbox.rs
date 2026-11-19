//! Viewer-side outbox for `Input` frames (v0.5.17) and `Seen` frames (#155):
//! one queue per live mirror connection. The UI thread pushes (short lock, never blocks); the
//! connection's writer thread sleeps on a `Condvar`, so an input leaves
//! without waiting for the writer's polling turn.
//!
//! The queue belongs to the connection: when the connection ends whatever is
//! still queued (or was taken but not written) is discarded and handed back
//! as seqs, so the UI can mark those replies as not sent. Nothing is ever
//! carried over to a reconnection.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use noriba_messaging::mirror::{InputAction, TerminalUuid};

use super::mirror_watch::PeerKey;

/// Inputs one connection may hold unsent; a further one is refused.
pub(crate) const MAX_QUEUED_INPUTS: usize = 64;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) struct QueuedInput {
    pub(crate) seq: u64,
    pub(crate) terminal: TerminalUuid,
    pub(crate) action: InputAction,
}

#[derive(Default)]
struct ConnState {
    queue: VecDeque<QueuedInput>,
    /// #155: `(terminal, epoch)` of the `Seen` frames to write; dropped with the connection.
    seen: VecDeque<(TerminalUuid, u64)>,
    /// Taken by the writer but not written (the write failed).
    lost: Vec<u64>,
    open: bool,
}

/// One connection's queue.
pub(crate) struct Conn {
    state: Mutex<ConnState>,
    wake: Condvar,
    /// A test seam: while set the writer takes nothing.
    hold: Arc<AtomicBool>,
    /// Whether the peer's `Hello` says it accepts `Input`.
    supports_input: bool,
    /// Whether the peer's `Hello` says it accepts `Seen` (#155).
    supports_seen: bool,
}

impl Conn {
    fn push(&self, input: QueuedInput) -> bool {
        let mut st = lock(&self.state);
        if !st.open || !self.supports_input || st.queue.len() >= MAX_QUEUED_INPUTS {
            return false;
        }
        st.queue.push_back(input);
        drop(st);
        self.wake.notify_all();
        true
    }

    fn push_seen(&self, terminal: TerminalUuid, epoch: u64) -> bool {
        let mut st = lock(&self.state);
        if !st.open || !self.supports_seen || st.seen.len() >= MAX_QUEUED_INPUTS {
            return false;
        }
        st.seen.push_back((terminal, epoch));
        drop(st);
        self.wake.notify_all();
        true
    }

    /// The next `Seen` to write, if any.
    pub(crate) fn pop_seen(&self) -> Option<(TerminalUuid, u64)> {
        lock(&self.state).seen.pop_front()
    }

    /// The next input to write, if any (and the seam does not hold it back).
    pub(crate) fn pop(&self) -> Option<QueuedInput> {
        if self.hold.load(Ordering::Acquire) {
            return None;
        }
        lock(&self.state).queue.pop_front()
    }

    /// Sleeps until an input is queued, the connection is shut down or `turn`
    /// passes, whichever comes first; on a connection already shut it sleeps
    /// the whole `turn` (unless woken), since nothing more will be queued.
    pub(crate) fn wait(&self, turn: Duration) {
        let st = lock(&self.state);
        let idle = st.queue.is_empty() || self.hold.load(Ordering::Acquire);
        // A shut connection (replaced by a newer `open`, #249) has nothing
        // more to send: take the turn too, so its writer does not spin until
        // the session's reader ends.
        if !st.open || (idle && st.seen.is_empty()) {
            let _ = self.wake.wait_timeout(st, turn);
        }
    }

    /// The write of `seq` failed after `pop`: it counts as dropped.
    pub(crate) fn mark_lost(&self, seq: u64) {
        lock(&self.state).lost.push(seq);
    }

    /// No further input is accepted; wakes the writer.
    pub(crate) fn shut(&self) {
        lock(&self.state).open = false;
        self.wake.notify_all();
    }

    /// Seqs that never went out: written-and-failed first, then still queued.
    fn drain(&self) -> Vec<u64> {
        let mut st = lock(&self.state);
        st.open = false;
        st.seen.clear();
        let mut seqs = std::mem::take(&mut st.lost);
        seqs.extend(st.queue.drain(..).map(|i| i.seq));
        seqs
    }
}

#[derive(Default)]
pub(crate) struct Outbox {
    conns: Mutex<HashMap<PeerKey, Arc<Conn>>>,
    hold: Arc<AtomicBool>,
}

impl Outbox {
    /// Registers the live connection to `peer`, replacing (and shutting) any
    /// older one.
    pub(crate) fn open(
        &self,
        peer: &PeerKey,
        supports_input: bool,
        supports_seen: bool,
    ) -> Arc<Conn> {
        let conn = Arc::new(Conn {
            state: Mutex::new(ConnState {
                open: true,
                ..ConnState::default()
            }),
            wake: Condvar::new(),
            hold: self.hold.clone(),
            supports_input,
            supports_seen,
        });
        if let Some(old) = lock(&self.conns).insert(peer.clone(), conn.clone()) {
            old.shut();
        }
        conn
    }

    /// Queues an input for `peer`; false when no live connection to it takes
    /// input (nothing is queued then).
    pub(crate) fn send(&self, peer: &PeerKey, input: QueuedInput) -> bool {
        let conn = lock(&self.conns).get(peer).cloned();
        conn.is_some_and(|c| c.push(input))
    }

    /// #155: queues a `Seen` for `peer`; false when no live connection to it takes `Seen`.
    pub(crate) fn send_seen(&self, peer: &PeerKey, terminal: TerminalUuid, epoch: u64) -> bool {
        let conn = lock(&self.conns).get(peer).cloned();
        conn.is_some_and(|c| c.push_seen(terminal, epoch))
    }

    /// The connection ended: forgets it and returns the seqs that never went
    /// out. `on_current` runs only when `conn` was still the registered
    /// connection to `peer` (not once a later `open` replaced it, #249), under
    /// the registry lock together with the check and the removal, so no newer
    /// connection's `open` (and its `Hello`) slips in before what it reports.
    pub(crate) fn close(
        &self,
        peer: &PeerKey,
        conn: &Arc<Conn>,
        on_current: impl FnOnce(),
    ) -> Vec<u64> {
        {
            let mut conns = lock(&self.conns);
            if conns.get(peer).is_some_and(|c| Arc::ptr_eq(c, conn)) {
                conns.remove(peer);
                on_current();
            }
        }
        conn.drain()
    }

    /// Runs `f` only while `conn` is the registered connection to `peer`
    /// (#249). `f` runs under the registry lock, so no `open` of a newer
    /// connection lands between the check and what `f` reports.
    pub(crate) fn if_current(&self, peer: &PeerKey, conn: &Arc<Conn>, f: impl FnOnce()) {
        let conns = lock(&self.conns);
        if conns.get(peer).is_some_and(|c| Arc::ptr_eq(c, conn)) {
            f();
        }
    }

    /// Runs `f` only while no connection to `peer` is registered, i.e. no
    /// session to it said `Hello` and is still going (#249). Same lock rule as
    /// `if_current`.
    pub(crate) fn if_none(&self, peer: &PeerKey, f: impl FnOnce()) {
        let conns = lock(&self.conns);
        if !conns.contains_key(peer) {
            f();
        }
    }

    pub(crate) fn hold_writers(&self, hold: bool) {
        self.hold.store(hold, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(seq: u64) -> QueuedInput {
        QueuedInput {
            seq,
            terminal: [0; 16],
            action: InputAction::Text("x".into()),
        }
    }

    #[test]
    fn a_full_queue_refuses_and_close_returns_what_is_left() {
        let outbox = Outbox::default();
        let peer = PeerKey { instance: [1; 16] };
        let conn = outbox.open(&peer, true, true);
        for n in 0..MAX_QUEUED_INPUTS as u64 {
            assert!(outbox.send(&peer, input(n)));
        }
        assert!(!outbox.send(&peer, input(999)));
        assert_eq!(conn.pop().unwrap().seq, 0);
        conn.mark_lost(0);
        let left = outbox.close(&peer, &conn, || {});
        assert_eq!(left.len(), MAX_QUEUED_INPUTS);
        assert_eq!(left[0], 0);
        assert!(!outbox.send(&peer, input(1)), "closed: nothing is queued");
    }

    #[test]
    fn an_old_peer_takes_nothing() {
        let outbox = Outbox::default();
        let peer = PeerKey { instance: [1; 16] };
        let conn = outbox.open(&peer, false, false);
        assert!(!outbox.send(&peer, input(1)));
        assert!(outbox.close(&peer, &conn, || {}).is_empty());
    }

    #[test]
    fn a_new_connection_does_not_inherit_the_old_queue() {
        let outbox = Outbox::default();
        let peer = PeerKey { instance: [1; 16] };
        let old = outbox.open(&peer, true, true);
        assert!(outbox.send(&peer, input(1)));
        let new = outbox.open(&peer, true, true);
        assert!(new.pop().is_none());
        // Closing the stale connection leaves the new one registered.
        assert_eq!(outbox.close(&peer, &old, || {}), vec![1]);
        assert!(outbox.send(&peer, input(2)));
    }

    #[test]
    fn an_old_peer_takes_no_seen() {
        let outbox = Outbox::default();
        let peer = PeerKey { instance: [1; 16] };
        let conn = outbox.open(&peer, true, false);
        assert!(!outbox.send_seen(&peer, [2; 16], 3));
        assert!(conn.pop_seen().is_none());
    }

    /// #249: a peer re-reached at another endpoint gets a new connection whose
    /// `open` replaces the old one; closing the old one must say it was no
    /// longer current and leave the peer live.
    #[test]
    fn closing_a_replaced_connection_reports_it_and_keeps_the_peer_live() {
        let outbox = Outbox::default();
        let peer = PeerKey { instance: [1; 16] };
        let old = outbox.open(&peer, true, true);
        let new = outbox.open(&peer, true, true);
        let mut ran = Vec::new();
        outbox.if_current(&peer, &old, || ran.push("old current"));
        outbox.if_current(&peer, &new, || ran.push("new current"));
        assert_eq!(ran, vec!["new current"]);
        outbox.close(&peer, &old, || ran.push("old closed as current"));
        outbox.if_none(&peer, || ran.push("none while new is live"));
        outbox.close(&peer, &new, || ran.push("new closed as current"));
        outbox.if_none(&peer, || ran.push("none"));
        assert_eq!(ran, vec!["new current", "new closed as current", "none"]);
    }

    /// #249 review: a shut connection's writer must not spin; `wait` still
    /// takes its turn.
    #[test]
    fn waiting_on_a_shut_connection_still_takes_the_turn() {
        let outbox = Outbox::default();
        let peer = PeerKey { instance: [1; 16] };
        let old = outbox.open(&peer, true, true);
        let _new = outbox.open(&peer, true, true);
        // Five turns: a spurious condvar wakeup can cut one short, not all.
        let start = std::time::Instant::now();
        for _ in 0..5 {
            old.wait(Duration::from_millis(20));
        }
        assert!(
            start.elapsed() >= Duration::from_millis(50),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn seen_is_not_carried_to_a_new_connection() {
        let outbox = Outbox::default();
        let peer = PeerKey { instance: [1; 16] };
        let old = outbox.open(&peer, true, true);
        assert!(outbox.send_seen(&peer, [2; 16], 3));
        let new = outbox.open(&peer, true, true);
        assert!(new.pop_seen().is_none());
        assert!(
            outbox.close(&peer, &old, || {}).is_empty(),
            "a seen is no input seq"
        );
        assert!(outbox.send_seen(&peer, [2; 16], 4));
        assert_eq!(new.pop_seen(), Some(([2; 16], 4)));
    }
}
