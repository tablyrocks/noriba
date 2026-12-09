//! Guess budgets and their leases (spec 5.7 "枠" / "枠の精算").
//!
//! One `Budget` type serves both directions (send: bare attempts we make; receive: bare handshakes we
//! answer). Every lease carries the credential epoch it was taken in and settles exactly once by RAII.

use super::{Clock, GuardState};
use noriba_messaging::handshake::{ResponderLease, SendLease};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

/// A budget starts full and never holds more than this (available + currently held).
pub const BUDGET_CAP: u32 = 5;
/// One guess comes back per interval, measured on the monotonic clock.
pub const REGEN_INTERVAL: Duration = Duration::from_secs(10 * 60);

/// Which of the two budgets a lease belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Send,
    Receive,
}

/// `available + held <= BUDGET_CAP` always: a refund moves one from held to available, a spend drops
/// one from held, and regeneration only fills the room below the cap.
#[derive(Debug)]
pub struct Budget {
    /// `BUDGET_CAP`; only a test builds a guard with another one (`ProjectGuard::with_budget_cap`).
    cap: u32,
    available: u32,
    held: u32,
    /// The instant the next regeneration interval is measured from; reset whenever the budget is full.
    anchor: Instant,
}

impl Budget {
    pub fn new(now: Instant) -> Self {
        Self::with_cap(now, BUDGET_CAP)
    }

    pub(super) fn with_cap(now: Instant, cap: u32) -> Self {
        Self {
            cap,
            available: cap,
            held: 0,
            anchor: now,
        }
    }

    /// Add what the elapsed intervals earned, never past the cap. Time spent at the cap is not banked.
    fn refresh(&mut self, now: Instant) {
        let total = self.available + self.held;
        if total >= self.cap {
            self.anchor = now;
            return;
        }
        let elapsed = now.saturating_duration_since(self.anchor);
        let intervals =
            (elapsed.as_secs() / REGEN_INTERVAL.as_secs()).min(u64::from(self.cap)) as u32;
        if intervals == 0 {
            return;
        }
        let add = intervals.min(self.cap - total);
        self.available += add;
        if total + add >= self.cap {
            self.anchor = now;
        } else {
            self.anchor += REGEN_INTERVAL * intervals;
        }
    }

    /// Take one guess into a lease; false when none is available.
    pub fn take(&mut self, now: Instant) -> bool {
        self.refresh(now);
        if self.available == 0 {
            return false;
        }
        self.available -= 1;
        self.held += 1;
        true
    }

    pub fn refund(&mut self, now: Instant) {
        self.refresh(now);
        if self.held > 0 {
            self.held -= 1;
            self.available += 1;
        }
    }

    pub fn spend(&mut self, now: Instant) {
        self.refresh(now);
        self.held = self.held.saturating_sub(1);
    }

    pub fn available(&mut self, now: Instant) -> u32 {
        self.refresh(now);
        self.available
    }

    /// Reset to a full budget with nothing held (a new credential epoch).
    pub fn refill(&mut self, now: Instant) {
        *self = Self::with_cap(now, self.cap);
    }

    /// (available, held), after regeneration.
    #[cfg(any(test, feature = "test-support"))]
    pub fn counts(&mut self, now: Instant) -> (u32, u32) {
        self.refresh(now);
        (self.available, self.held)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn drain(&mut self, now: Instant) {
        self.refresh(now);
        self.available = 0;
    }
}

/// What a lease needs to settle itself later.
///
/// It holds a `Weak` to the project state, not a strong reference: deleting a project drops its
/// `ProjectGuard`, and a lease still held by a connection must not keep the dead project's state alive.
/// A settlement after deletion refunds into nothing, which is correct because nothing is left to guess.
struct Slot {
    state: Weak<Mutex<GuardState>>,
    clock: Arc<dyn Clock>,
    epoch: u64,
    side: Side,
}

impl Slot {
    fn new(state: &Arc<Mutex<GuardState>>, clock: &Arc<dyn Clock>, epoch: u64, side: Side) -> Self {
        Self {
            state: Arc::downgrade(state),
            clock: clock.clone(),
            epoch,
            side,
        }
    }

    /// Runs from `Drop`, so it must never panic: the lock is taken with poison recovery (a panic in
    /// another thread must not turn every later drop into a double panic), and a stale epoch or a
    /// deleted project settles nothing.
    fn settle(self, spend: bool) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.epoch != self.epoch {
            return;
        }
        let now = self.clock.now();
        let budget = match self.side {
            Side::Send => &mut guard.send,
            Side::Receive => &mut guard.receive,
        };
        if spend {
            budget.spend(now);
        } else {
            budget.refund(now);
        }
    }
}

/// The lease of a bare send attempt: dropped = refund, `spend` = spent (only on `BadTag`).
pub struct SendHold {
    slot: Option<Slot>,
}

impl SendHold {
    pub(super) fn new(state: &Arc<Mutex<GuardState>>, clock: &Arc<dyn Clock>, epoch: u64) -> Self {
        Self {
            slot: Some(Slot::new(state, clock, epoch, Side::Send)),
        }
    }
}

impl SendLease for SendHold {
    fn spend(mut self: Box<Self>) {
        if let Some(slot) = self.slot.take() {
            slot.settle(true);
        }
    }
}

impl Drop for SendHold {
    fn drop(&mut self) {
        if let Some(slot) = self.slot.take() {
            slot.settle(false);
        }
    }
}

/// The receive-budget hold of a bare handshake: refunded before `msg2_write_started` and on `succeed`,
/// spent when dropped after `msg2_write_started` without `succeed` (even if 0 bytes went out: the lease
/// only sees the call, the caller decides when to make it).
pub struct ReceiveHold {
    slot: Option<Slot>,
    msg2_started: bool,
}

impl ReceiveHold {
    pub(super) fn new(state: &Arc<Mutex<GuardState>>, clock: &Arc<dyn Clock>, epoch: u64) -> Self {
        Self {
            slot: Some(Slot::new(state, clock, epoch, Side::Receive)),
            msg2_started: false,
        }
    }
}

impl ResponderLease for ReceiveHold {
    fn msg2_write_started(&mut self) {
        self.msg2_started = true;
    }

    fn succeed(mut self: Box<Self>) {
        if let Some(slot) = self.slot.take() {
            slot.settle(false);
        }
    }
}

impl Drop for ReceiveHold {
    fn drop(&mut self) {
        if let Some(slot) = self.slot.take() {
            slot.settle(self.msg2_started);
        }
    }
}
