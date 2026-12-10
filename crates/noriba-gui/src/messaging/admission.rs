//! Admission of inbound connections (spec 5.7 "受け付け"): a slot before the first msg1 byte, chosen by the
//! source IP, and the swap of that slot for a handshake slot once a full msg1 is in.
//!
//! - Normal tier: `per_ip` (2) per IP, `normal` (24) in all. Reserve tier: `reserve` (8) in all, one per IP,
//!   only for an IP the guard has a reserve hint for. The reserve takes an IP the normal tier cannot serve:
//!   its tier or its per-IP count is full, or it is in a receiver backoff. In a stall-type backoff (stall,
//!   `Abandoned`, `BadTag`) it does so only while a mirror connection with that IP is alive
//!   (`mirror_alive_ip`); an IP in a `Refused` backoff (<= 1 s) needs no mirror. An IP that is in backoff
//!   and has no hint is closed.
//!   A connection without a ticket is closed at msg1 (`begin(false)` is an `Err`) while its IP is in
//!   backoff, in either tier, also when the backoff began after `admit`: the reserve exists for ticketed
//!   connections, and a bare CPace guess must not get past the backoff.
//! - Handshake slots: `handshake` (32) in all; `handshake_ticketed` (8) of them are never given to a bare
//!   connection, so a ticketed peer can always get in. A bare connection also takes its receive-budget hold,
//!   in the same critical section as the slot.
//!   A handshake that succeeds does not give its slot back: it passes to the `ConnGate`, which returns it when
//!   the connection is done (after the one message frame was read, or when a mirror connection is handed to
//!   its publishers), so an authenticated peer that withholds its frame still counts (main's `InflightSlot`).
//! - `threads` (64) bounds the connections alive: pre-msg1 slots plus handshake slots. A swap leaves the sum
//!   unchanged, so the bound can only be hit in `admit`.
//!
//! Locking: one admission mutex (`Admission::counts`). `admit` reads everything it needs from the guard first
//! and takes the admission mutex afterwards, never holding both. `ConnGate::begin` takes the admission mutex
//! and, inside it, the guard's mutex (through `hold_receive`) so that the slot and the hold are taken or
//! refused together. The order is admission -> guard, and nothing that holds the guard's mutex ever takes
//! the admission mutex (a hold settles into the guard only), so the two cannot deadlock. Nothing here waits
//! on I/O or does crypto.

use super::guard::ProjectGuard;
use super::guard::budget::ReceiveHold;
use noriba_messaging::handshake::{ResponderGate, ResponderLease};
use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The limits of one `Admission`; `Default` is the spec's numbers.
#[derive(Debug, Clone, Copy)]
pub struct AdmissionLimits {
    /// Pre-msg1 slots of the normal tier.
    pub normal: usize,
    /// Normal-tier slots per source IP.
    pub per_ip: usize,
    /// Pre-msg1 slots of the reserve tier (one per IP).
    pub reserve: usize,
    /// Handshake slots in all.
    pub handshake: usize,
    /// Handshake slots a bare connection may not use.
    pub handshake_ticketed: usize,
    /// Connections alive (pre-msg1 plus handshake).
    pub threads: usize,
    /// How long after acceptance a msg1 may take; the serve loop enforces it.
    pub msg1_deadline: Duration,
}

impl Default for AdmissionLimits {
    fn default() -> Self {
        Self {
            normal: 24,
            per_ip: 2,
            reserve: 8,
            handshake: 32,
            handshake_ticketed: 8,
            threads: 64,
            msg1_deadline: Duration::from_secs(1),
        }
    }
}

/// What the admission holds now and the highest each count has been (for tests).
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AdmissionCounts {
    pub normal: usize,
    pub reserve: usize,
    pub handshake: usize,
    pub threads: usize,
    pub peak_normal: usize,
    pub peak_reserve: usize,
    pub peak_handshake: usize,
    pub peak_threads: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tier {
    Normal,
    Reserve,
}

#[derive(Default)]
struct Counts {
    normal: usize,
    normal_ips: HashMap<Ipv4Addr, usize>,
    reserve: usize,
    reserve_ips: HashSet<Ipv4Addr>,
    handshake: usize,
    #[cfg(any(test, feature = "test-support"))]
    peaks: [usize; 4],
}

impl Counts {
    fn threads(&self) -> usize {
        self.normal + self.reserve + self.handshake
    }

    #[cfg(any(test, feature = "test-support"))]
    fn note_peaks(&mut self) {
        let now = [self.normal, self.reserve, self.handshake, self.threads()];
        for (peak, n) in self.peaks.iter_mut().zip(now) {
            *peak = (*peak).max(n);
        }
    }

    #[cfg(not(any(test, feature = "test-support")))]
    fn note_peaks(&mut self) {}

    fn take(&mut self, tier: Tier, ip: Ipv4Addr) {
        match tier {
            Tier::Normal => {
                self.normal += 1;
                *self.normal_ips.entry(ip).or_insert(0) += 1;
            }
            Tier::Reserve => {
                self.reserve += 1;
                self.reserve_ips.insert(ip);
            }
        }
        self.note_peaks();
    }

    fn release_handshake(&mut self) {
        debug_assert!(self.handshake > 0, "a handshake slot returned twice");
        self.handshake = self.handshake.saturating_sub(1);
    }

    fn release(&mut self, tier: Tier, ip: Ipv4Addr) {
        match tier {
            Tier::Normal => {
                debug_assert!(self.normal > 0, "a normal slot returned twice");
                self.normal = self.normal.saturating_sub(1);
                if let Some(n) = self.normal_ips.get_mut(&ip) {
                    *n = n.saturating_sub(1);
                    if *n == 0 {
                        self.normal_ips.remove(&ip);
                    }
                }
            }
            Tier::Reserve => {
                debug_assert!(
                    self.reserve_ips.contains(&ip),
                    "a reserve slot returned twice"
                );
                if self.reserve_ips.remove(&ip) {
                    self.reserve = self.reserve.saturating_sub(1);
                }
            }
        }
    }
}

/// The admission of one messaging host: counts, limits, nothing per project (the guard is passed in).
pub struct Admission {
    limits: AdmissionLimits,
    counts: Mutex<Counts>,
}

impl Admission {
    pub fn new(limits: AdmissionLimits) -> Arc<Self> {
        Arc::new(Self {
            limits,
            counts: Mutex::default(),
        })
    }

    /// Poison is recovered: every update leaves the counts consistent before it can panic.
    fn lock(&self) -> MutexGuard<'_, Counts> {
        self.counts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A pre-msg1 slot for a connection from `ip`, or `None` (the caller closes without writing anything).
    /// Constant-time lookups only; never waits; no crypto. The guard is read before the admission mutex is
    /// taken, so a hint or backoff that changes in between is at most one connection out of date.
    pub fn admit(self: &Arc<Self>, ip: Ipv4Addr, guard: &ProjectGuard) -> Option<ConnGate> {
        let epoch = guard.epoch();
        let in_backoff = guard.source_backoff(ip).is_some();
        let stall = in_backoff && guard.source_backoff_is_stall(ip);
        let hinted = guard.is_reserve_hinted(ip);
        let vouched = hinted && (!stall || guard.mirror_alive_ip(ip));
        let l = &self.limits;
        let mut c = self.lock();
        if c.threads() >= l.threads {
            return None;
        }
        let normal_room =
            c.normal < l.normal && c.normal_ips.get(&ip).copied().unwrap_or(0) < l.per_ip;
        let tier = if !in_backoff && normal_room {
            Tier::Normal
        } else if vouched && c.reserve < l.reserve && !c.reserve_ips.contains(&ip) {
            Tier::Reserve
        } else {
            return None;
        };
        c.take(tier, ip);
        drop(c);
        Some(ConnGate {
            admission: self.clone(),
            guard: guard.clone(),
            ip,
            epoch,
            slot: Some(tier),
            accepted: Instant::now(),
            carried: Arc::default(),
        })
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn counts(&self) -> AdmissionCounts {
        let c = self.lock();
        AdmissionCounts {
            normal: c.normal,
            reserve: c.reserve,
            handshake: c.handshake,
            threads: c.threads(),
            peak_normal: c.peaks[0],
            peak_reserve: c.peaks[1],
            peak_handshake: c.peaks[2],
            peak_threads: c.peaks[3],
        }
    }
}

/// One accepted connection. It owns its pre-msg1 slot until `begin` swaps it, and gives it back on drop.
pub struct ConnGate {
    admission: Arc<Admission>,
    guard: ProjectGuard,
    ip: Ipv4Addr,
    /// The guard's epoch when the connection was admitted; a bare `begin` fails if it has moved on.
    epoch: u64,
    /// The pre-msg1 slot; `None` once `begin` has swapped it for a handshake slot.
    slot: Option<Tier>,
    accepted: Instant,
    /// Set by the lease of this gate when its handshake succeeded: the handshake slot then belongs to the
    /// gate and goes back when the gate drops.
    carried: Arc<AtomicBool>,
}

impl ConnGate {
    /// The guard's epoch when the connection was admitted: the end of its handshake settles under this one.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// When the connection was accepted.
    pub fn accepted(&self) -> Instant {
        self.accepted
    }

    /// The instant by which msg1 must be in: `accepted` plus the limit, read by the serve loop.
    pub fn msg1_deadline(&self) -> Instant {
        self.accepted + self.admission.limits.msg1_deadline
    }
}

impl Drop for ConnGate {
    fn drop(&mut self) {
        if let Some(tier) = self.slot.take() {
            self.admission.lock().release(tier, self.ip);
        }
        if self.carried.load(Ordering::Acquire) {
            self.admission.lock().release_handshake();
        }
    }
}

impl ResponderGate for ConnGate {
    /// Step 4 of the responder, after a full msg1: under the admission lock take a handshake slot (a bare
    /// connection only one of `handshake - handshake_ticketed`) and, for a bare connection, the receive
    /// hold of the epoch the connection was admitted in; then give back the pre-msg1 slot. If either is
    /// missing nothing is taken and the pre-msg1 slot stays with the gate (it goes back when the gate drops).
    /// The sum of the tiers never changes in the swap, and no tier is above its limit at any instant.
    /// A bare `begin` (no ticket, so a CPace guess) is also refused while the source IP is in a receiver
    /// backoff, whatever tier the gate holds (a reserve connection that proves no ticket gets the normal
    /// treatment: closed during the backoff); a ticketed `begin` is not affected.
    /// A gate that has begun has no pre-msg1 slot left to swap, so a second `begin` is an `Err`.
    fn begin(&mut self, ticketed: bool) -> Result<Box<dyn ResponderLease>, ()> {
        let tier = self.slot.ok_or(())?;
        let l = &self.admission.limits;
        let cap = if ticketed {
            l.handshake
        } else {
            l.handshake.saturating_sub(l.handshake_ticketed)
        };
        let mut c = self.admission.lock();
        if c.handshake >= cap {
            return Err(());
        }
        if !ticketed && self.guard.source_backoff(self.ip).is_some() {
            return Err(());
        }
        let hold = if ticketed {
            None
        } else {
            Some(self.guard.hold_receive(self.epoch).ok_or(())?)
        };
        c.release(tier, self.ip);
        c.handshake += 1;
        c.note_peaks();
        drop(c);
        self.slot = None;
        Ok(Box::new(HandshakeLease {
            admission: self.admission.clone(),
            hold,
            carried: self.carried.clone(),
        }))
    }
}

/// A handshake slot plus, for a bare connection, its receive hold (the slot passes to the gate on `succeed`). The hold settles by its own rules
/// (refund before `msg2_write_started`, spend after it without `succeed`, refund on `succeed`).
struct HandshakeLease {
    admission: Arc<Admission>,
    hold: Option<ReceiveHold>,
    /// Shared with the gate; set by `succeed`, so this lease does not return the slot.
    carried: Arc<AtomicBool>,
}

impl ResponderLease for HandshakeLease {
    fn msg2_write_started(&mut self) {
        if let Some(h) = self.hold.as_mut() {
            h.msg2_write_started();
        }
    }

    fn succeed(mut self: Box<Self>) {
        if let Some(h) = self.hold.take() {
            Box::new(h).succeed();
        }
        // The slot stays taken: it passes to the gate, which returns it at the end of the connection.
        self.carried.store(true, Ordering::Release);
    }
}

impl Drop for HandshakeLease {
    /// The slot goes back here; the hold field drops after this body, when the admission lock is already
    /// released, and settles into the guard.
    fn drop(&mut self) {
        if !self.carried.load(Ordering::Acquire) {
            self.admission.lock().release_handshake();
        }
    }
}

#[cfg(test)]
#[path = "admission_tests.rs"]
mod tests;
