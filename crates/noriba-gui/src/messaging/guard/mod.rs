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
use noriba_messaging::handshake::{InstanceId, SendLease, TicketCopy, TicketPolicy};
// The guard's tests (sibling files that `use super::*`) drive the leases through these traits.
#[cfg(test)]
use noriba_messaging::handshake::ResponderLease;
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
    /// The credential epoch this handle belongs to (`for_host`), or `None` for the project's own handle, which
    /// always follows the live epoch. A host works under the epoch it was started in: once the live epoch moves
    /// on, every settlement of the host is stale and no new lease is given to it.
    pin: Option<u64>,
}

impl ProjectGuard {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self::build(clock, budget::BUDGET_CAP)
    }

    /// A guard whose two budgets hold `cap` guesses instead of 5, for tests that open many bare sessions at once.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_budget_cap(clock: Arc<dyn Clock>, cap: u32) -> Self {
        Self::build(clock, cap)
    }

    fn build(clock: Arc<dyn Clock>, cap: u32) -> Self {
        let now = clock.now();
        Self {
            inner: Arc::new(Mutex::new(GuardState {
                epoch: 0,
                send: Budget::with_cap(now, cap),
                receive: Budget::with_cap(now, cap),
                tickets: Tickets::default(),
                backoff: Backoff::default(),
                hints: Hints::default(),
                notify: Notify::default(),
            })),
            clock,
            pin: None,
        }
    }

    /// A handle of the same state that belongs to the epoch that is live now (spec 5.7): a host started after a
    /// cutover is given one, so its threads keep reporting under that epoch whatever the live one becomes, and
    /// nothing of an older host is ever recorded under a newer epoch.
    pub fn for_host(&self) -> Self {
        Self {
            pin: Some(self.live_epoch()),
            ..self.clone()
        }
    }

    /// Poison is recovered, not propagated: every update leaves the state consistent before it can panic.
    fn lock(&self) -> MutexGuard<'_, GuardState> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The epoch this handle belongs to: the pinned one of a host's handle, the live one otherwise.
    pub fn epoch(&self) -> u64 {
        self.pin.unwrap_or_else(|| self.live_epoch())
    }

    /// The epoch the project is in now, whatever this handle is pinned to.
    pub fn live_epoch(&self) -> u64 {
        self.lock().epoch
    }

    /// Whether this handle is pinned to an epoch other than the one `g` (the locked state) is in: a stale host's
    /// handle, which is given no ticket and accepts none of the live epoch.
    fn is_pinned_elsewhere(&self, g: &GuardState) -> bool {
        self.pin.is_some_and(|p| p != g.epoch)
    }

    /// Whether this handle's epoch is over (a pinned handle whose project has moved on). Never true for the
    /// project's own handle.
    pub fn is_stale(&self) -> bool {
        self.pin.is_some_and(|p| p != self.live_epoch())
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
        // A host of an ended epoch is given nothing: a guess it took would be spent from the new epoch's budget.
        if self.pin.is_some_and(|p| p != g.epoch) || !g.send.take(now) {
            return None;
        }
        Some(Box::new(SendHold::new(&self.inner, &self.clock, g.epoch)))
    }

    /// Whether the send budget has nothing left to give a bare try now (after regeneration); takes nothing.
    pub fn send_budget_empty(&self) -> bool {
        let now = self.clock.now();
        self.lock().send.available(now) == 0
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

    /// Empties the receive budget (the guesses a bare connection to this PC would use), for tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn drain_receive_budget(&self) {
        let now = self.clock.now();
        self.lock().receive.drain(now);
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
#[path = "tests/pin_tests.rs"]
mod pin_tests;

#[cfg(test)]
#[path = "tests/stop_tests.rs"]
mod stop_tests;

#[cfg(test)]
#[path = "tests/ticket_tests.rs"]
mod ticket_tests;
