//! The per-project handshake policy of a messaging host.

mod backoff;
pub mod budget;
mod hints;
mod notify;
mod tickets;

use backoff::Backoff;
use budget::{Budget, ReceiveHold, SendHold};
pub use hints::GuardStatus;
use hints::Hints;
use noriba_messaging::handshake::{
    InstanceId, ResponderGate, ResponderLease, SendLease, TicketCopy, TicketPolicy,
};
use notify::Notify;
pub use notify::{ABANDONED_NOTICE_COUNT, MismatchNotice, NOTICE_INTERVAL};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime};
use tickets::Tickets;

/// Time source of the guard. `now` (monotonic) measures budget regeneration: after a sleep it only runs
/// slower, never faster (spec 5.7). `wall` is for values shown or compared across restarts.
pub trait Clock: Send + Sync {
    fn now(&self) -> Instant;
    fn wall(&self) -> SystemTime;
}

/// The real clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn wall(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// A clock that moves only when told to; `advance` moves both readings.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug)]
pub struct FakeClock {
    at: Mutex<(Instant, SystemTime)>,
}

#[cfg(any(test, feature = "test-support"))]
impl FakeClock {
    pub fn new() -> Self {
        Self {
            at: Mutex::new((Instant::now(), SystemTime::now())),
        }
    }

    pub fn advance(&self, by: std::time::Duration) {
        let mut at = self.at.lock().unwrap_or_else(PoisonError::into_inner);
        at.0 += by;
        at.1 += by;
    }

    /// Move only the wall clock back (a user or NTP stepping the clock); the monotonic reading stays.
    pub fn rewind_wall(&self, by: std::time::Duration) {
        let mut at = self.at.lock().unwrap_or_else(PoisonError::into_inner);
        at.1 -= by;
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Default for FakeClock {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Clock for FakeClock {
    fn now(&self) -> Instant {
        self.at.lock().unwrap_or_else(PoisonError::into_inner).0
    }

    fn wall(&self) -> SystemTime {
        self.at.lock().unwrap_or_else(PoisonError::into_inner).1
    }
}

/// Everything one project's guard keeps; `epoch` is the credential generation (spec 5.7 "資格の世代").
///
/// Tickets, their mirror counts, the verified listeners, the receiver and sender backoff, the attempt stops, the
/// reserve and dial hints and the route refusals are cleared by `ProjectGuard::advance_epoch`, and so are the
/// notification counts (the time of the last notice stays, so repeated epoch changes cannot make a notice storm).
struct GuardState {
    epoch: u64,
    send: Budget,
    receive: Budget,
    tickets: Tickets,
    backoff: Backoff,
    hints: Hints,
    notify: Notify,
}

/// Per-project, app-lifetime state (spec 5.7). Clone = same state; the state is freed with the last clone.
#[derive(Clone)]
pub struct ProjectGuard {
    inner: Arc<Mutex<GuardState>>,
    clock: Arc<dyn Clock>,
}

impl ProjectGuard {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        let now = clock.now();
        Self {
            inner: Arc::new(Mutex::new(GuardState {
                epoch: 0,
                send: Budget::new(now),
                receive: Budget::new(now),
                tickets: Tickets::default(),
                backoff: Backoff::default(),
                hints: Hints::default(),
                notify: Notify::default(),
            })),
            clock,
        }
    }

    /// Poison is recovered, not propagated: every update leaves the state consistent before it can panic.
    fn lock(&self) -> MutexGuard<'_, GuardState> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn epoch(&self) -> u64 {
        self.lock().epoch
    }

    /// Bump the epoch, refill both budgets, clear the tickets, mirror counts and verified listeners, the receiver
    /// and sender backoff, the attempt stops, the reserve and dial hints, the route refusals and the notification
    /// counts. Leases of the old epoch settle into nothing.
    pub fn advance_epoch(&self) -> u64 {
        let now = self.clock.now();
        let mut g = self.lock();
        g.epoch += 1;
        g.send.refill(now);
        g.receive.refill(now);
        g.tickets.clear();
        g.backoff.clear();
        g.hints.clear();
        g.notify.clear();
        g.epoch
    }

    /// A lease on one bare send attempt; `None` when the send budget is empty.
    pub fn try_send_lease(&self) -> Option<Box<dyn SendLease>> {
        let now = self.clock.now();
        let mut g = self.lock();
        if !g.send.take(now) {
            return None;
        }
        Some(Box::new(SendHold::new(&self.inner, &self.clock, g.epoch)))
    }

    /// Only for `admission::ConnGate`: a hold taken outside the two-tier slot swap would bypass the handshake-slot limit.
    /// `None` when the receive budget is empty or `epoch` is not the current one.
    pub fn hold_receive(&self, epoch: u64) -> Option<ReceiveHold> {
        let now = self.clock.now();
        let mut g = self.lock();
        if g.epoch != epoch || !g.receive.take(now) {
            return None;
        }
        Some(ReceiveHold::new(&self.inner, &self.clock, epoch))
    }

    /// Available (send, receive) guesses, after regeneration.
    #[cfg(any(test, feature = "test-support"))]
    pub fn budgets(&self) -> (u32, u32) {
        let now = self.clock.now();
        let mut g = self.lock();
        (g.send.available(now), g.receive.available(now))
    }

    /// ((available, held) of send, (available, held) of receive), after regeneration.
    #[cfg(any(test, feature = "test-support"))]
    pub fn budget_counts(&self) -> ((u32, u32), (u32, u32)) {
        let now = self.clock.now();
        let mut g = self.lock();
        (g.send.counts(now), g.receive.counts(now))
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn drain_send_budget(&self) {
        let now = self.clock.now();
        self.lock().send.drain(now);
    }
}

/// Interim until Task 20b; never released; branch builds use a throwaway passcode.
///
/// It keeps no tickets, opens every gate and holds no budget, so it limits no guessing at all: the
/// real policy (tickets, receive and send budgets, backoff) replaces it before the branch is finished.
#[derive(Debug, Clone, Copy, Default)]
pub struct OpenPolicy;

impl OpenPolicy {
    /// The lease of an `OfferPlan::Bare` attempt: it holds nothing, so spending or refunding it is a no-op.
    pub fn send_lease(&self) -> Box<dyn SendLease> {
        Box::new(OpenLease)
    }
}

/// Holds nothing; every settlement is a no-op.
struct OpenLease;

impl SendLease for OpenLease {
    fn spend(self: Box<Self>) {}
}

impl ResponderLease for OpenLease {
    fn msg2_write_started(&mut self) {}
    fn succeed(self: Box<Self>) {}
}

impl TicketPolicy for OpenPolicy {
    fn epoch(&self) -> u64 {
        0
    }

    fn ticket_for_offer(&self, _id: &[u8; 16], _peer: &InstanceId) -> Option<(TicketCopy, u64)> {
        None
    }

    fn accept_offer(&self, _id: &[u8; 16], _epoch: u64, _counter: u64) -> bool {
        false
    }

    fn mark_used(&self, _id: &[u8; 16], _epoch: u64) {}
}

impl ResponderGate for OpenPolicy {
    fn begin(&mut self, _ticketed: bool) -> Result<Box<dyn ResponderLease>, ()> {
        Ok(Box::new(OpenLease))
    }
}

#[cfg(test)]
#[path = "tests/backoff_tests.rs"]
mod backoff_tests;

#[cfg(test)]
#[path = "tests/budget_tests.rs"]
mod budget_tests;

#[cfg(test)]
#[path = "tests/hint_tests.rs"]
mod hint_tests;

#[cfg(test)]
#[path = "tests/stop_tests.rs"]
mod stop_tests;

#[cfg(test)]
#[path = "tests/ticket_tests.rs"]
mod ticket_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_policy_holds_no_tickets_and_always_opens() {
        let mut p = OpenPolicy;
        assert_eq!(p.epoch(), 0);
        assert!(p.ticket_for_offer(&[1; 16], &[2; 16]).is_none());
        assert!(!p.accept_offer(&[1; 16], 0, 1));
        let mut lease = p.begin(false).expect("a bare attempt opens");
        lease.msg2_write_started();
        lease.succeed();
        assert!(p.begin(true).is_ok());
        p.send_lease().spend();
    }
}
