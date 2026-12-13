//! Reserve hints, dial hints, route refusals and the status view (spec 5.4, 5.7 "受け付け").
//!
//! Like the tickets, nothing here is written to disk and everything lives in `GuardState`.

use super::tickets::Tickets;
use super::*;
use noriba_messaging::route::{IfaceV4, RouteError, in_dial_scope};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;

/// Reserve hints kept per project (spec 5.7 table caps).
const RESERVE_CAP: usize = 128;
/// A reserve hint outlives the last mirror connection with its IP, and the last CPace, by this long.
const HINT_IDLE_LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);
/// Dial hints kept per peer (spec 5.4).
const DIAL_PER_PEER: usize = 4;
/// Dial hints kept per project: 32 peers x 4.
const DIAL_CAP: usize = 128;
/// Last route refusals kept per address; reuses the sender address cap (256).
const REFUSAL_CAP: usize = 256;

struct DialHint {
    peer: InstanceId,
    addr: SocketAddrV4,
    /// Creation order, never reused: the "oldest" of the caps.
    order: u64,
}

/// The hint side of `GuardState`.
#[derive(Default)]
pub(super) struct Hints {
    /// IP of a full CPace (either direction) -> the later of the last CPace and the last mirror end.
    reserve: HashMap<Ipv4Addr, SystemTime>,
    dial: Vec<DialHint>,
    next_order: u64,
    /// The last refusal per address, with its order for the cap.
    refusals: HashMap<SocketAddrV4, (RouteError, u64)>,
    epoch_discards: u64,
}

impl Hints {
    /// A credential epoch ends. The epoch-discard counter is a lifetime count and stays.
    pub(super) fn clear(&mut self) {
        self.reserve.clear();
        self.dial.clear();
        self.refusals.clear();
    }

    fn next_order(&mut self) -> u64 {
        self.next_order += 1;
        self.next_order
    }

    /// Removes every expired reserve hint at once; a removed hint is never brought back (a later mirror
    /// start does not revive it, only a new CPace makes a new one). Callers run this before any update that
    /// could extend a deadline.
    pub(super) fn expire(&mut self, wall: SystemTime, tickets: &Tickets) {
        self.reserve
            .retain(|ip, last| tickets.ip_alive(*ip) || wall < *last + HINT_IDLE_LIFETIME);
    }

    /// A full CPace with `ip`. Expires the table first, so an expired hint is replaced, never extended.
    pub(super) fn record_cpace(&mut self, ip: Ipv4Addr, wall: SystemTime, tickets: &Tickets) {
        self.expire(wall, tickets);
        if !self.reserve.contains_key(&ip) && self.reserve.len() >= RESERVE_CAP {
            // Expired ones are gone; take the oldest hint whose IP has no live mirror.
            let victim = self
                .reserve
                .iter()
                .filter(|(i, _)| !tickets.ip_alive(**i))
                .min_by_key(|(_, last)| **last)
                .map(|(i, _)| *i);
            match victim {
                Some(v) => {
                    self.reserve.remove(&v);
                }
                None => return,
            }
        }
        self.reserve.insert(ip, wall);
    }

    /// The last mirror connection with `ip` ended: the 24 h run from now (an existing hint only).
    pub(super) fn mirror_ended(&mut self, ip: Ipv4Addr, wall: SystemTime) {
        if let Some(last) = self.reserve.get_mut(&ip) {
            *last = (*last).max(wall);
        }
    }

    fn add_dial(&mut self, peer: InstanceId, addr: SocketAddrV4) {
        let order = self.next_order();
        if let Some(d) = self
            .dial
            .iter_mut()
            .find(|d| d.peer == peer && d.addr == addr)
        {
            d.order = order;
            return;
        }
        self.dial.push(DialHint { peer, addr, order });
        let own: Vec<u64> = self
            .dial
            .iter()
            .filter(|d| d.peer == peer)
            .map(|d| d.order)
            .collect();
        if own.len() > DIAL_PER_PEER {
            let oldest = own.into_iter().min();
            self.dial.retain(|d| Some(d.order) != oldest);
        }
        if self.dial.len() > DIAL_CAP {
            let oldest = self.dial.iter().map(|d| d.order).min();
            self.dial.retain(|d| Some(d.order) != oldest);
        }
    }

    /// `peer` proved `addr` by a full CPace: hints of any other peer at that `SocketAddr` are older claims.
    pub(super) fn drop_dial_others(&mut self, peer: InstanceId, addr: SocketAddrV4) {
        self.dial.retain(|d| d.addr != addr || d.peer == peer);
    }

    fn refuse(&mut self, addr: SocketAddrV4, why: RouteError) {
        if !self.refusals.contains_key(&addr) && self.refusals.len() >= REFUSAL_CAP {
            let oldest = self
                .refusals
                .iter()
                .min_by_key(|(_, (_, order))| *order)
                .map(|(a, _)| *a);
            if let Some(a) = oldest {
                self.refusals.remove(&a);
            }
        }
        let order = self.next_order();
        self.refusals.insert(addr, (why, order));
    }
}

/// A view of the guard for `msg status` (N4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardStatus {
    pub epoch: u64,
    /// Receiver source backoffs still running.
    pub source_backoffs: usize,
    /// Sender address backoffs (ticketed failures) still running.
    pub address_backoffs: usize,
    /// Stopped addresses with their resume time, sorted by address; a time in the past means the hourly
    /// retry is due.
    pub paused: Vec<(SocketAddrV4, SystemTime)>,
    pub reserve_hints: usize,
    pub dial_hints: usize,
    /// The last route refusal per address, sorted by address.
    pub route_refusals: Vec<(SocketAddrV4, RouteError)>,
    /// Discarded epoch-stale reports, over the lifetime of the guard.
    pub epoch_discards: u64,
    /// Hourly-retry results that ended in a bare `BadTag`, over the lifetime of the guard: the notifier
    /// (`notify::counted_by_initiator`) leaves these out of its count.
    pub hourly_retry_bad_tags: u64,
}

impl ProjectGuard {
    /// Whether `ip` has a reserve hint: the IP of a full CPace in either direction, kept while a mirror
    /// connection with that IP is alive and 24 h after the last one ended or the last CPace.
    pub fn is_reserve_hinted(&self, ip: Ipv4Addr) -> bool {
        let wall = self.clock.wall();
        let mut g = self.lock();
        let GuardState { hints, tickets, .. } = &mut *g;
        hints.expire(wall, tickets);
        hints.reserve.contains_key(&ip)
    }

    /// A dial hint: the IP an authenticated mirror connection came from plus the `listen_port` of its Hello.
    /// Ignored for port 0, a stale epoch, an IP outside the dial scope, and an address that is another
    /// peer's verified listener. At most 4 per peer (the oldest goes).
    pub fn add_dial_hint(
        &self,
        epoch: u64,
        peer: InstanceId,
        ip: Ipv4Addr,
        listen_port: u16,
        ifaces: &[IfaceV4],
    ) {
        if listen_port == 0 || !in_dial_scope(ip, ifaces) {
            return;
        }
        let addr = SocketAddrV4::new(ip, listen_port);
        let mut g = self.lock();
        if g.epoch != epoch {
            return;
        }
        if g.tickets.held_by_others(peer, addr) {
            return;
        }
        g.hints.add_dial(peer, addr);
    }

    /// The dial hints, newest first.
    pub fn dial_hints(&self) -> Vec<(InstanceId, SocketAddrV4)> {
        let g = self.lock();
        let mut all: Vec<&DialHint> = g.hints.dial.iter().collect();
        all.sort_by_key(|d| std::cmp::Reverse(d.order));
        all.into_iter().map(|d| (d.peer, d.addr)).collect()
    }

    /// Keeps the last route refusal of `addr` (at most 256 addresses; the oldest goes). A stale epoch is ignored.
    pub fn record_route_refusal(&self, epoch: u64, addr: SocketAddrV4, why: RouteError) {
        let mut g = self.lock();
        if g.epoch != epoch {
            return;
        }
        g.hints.refuse(addr, why);
    }

    /// Adds `n` reports dropped for a stale epoch to the counter.
    pub fn add_epoch_discards(&self, n: usize) {
        let mut g = self.lock();
        g.hints.epoch_discards = g.hints.epoch_discards.saturating_add(n as u64);
    }

    /// The number of reserve hints held right now, read without expiring anything (`status` expires first, so it
    /// cannot tell a sweep from a read).
    #[cfg(any(test, feature = "test-support"))]
    pub fn reserve_hints_unexpired(&self) -> usize {
        self.lock().hints.reserve.len()
    }

    pub fn status(&self) -> GuardStatus {
        let (now, wall) = (self.clock.now(), self.clock.wall());
        let mut g = self.lock();
        let GuardState {
            epoch,
            backoff,
            hints,
            tickets,
            ..
        } = &mut *g;
        hints.expire(wall, tickets);
        let (source_backoffs, address_backoffs) = backoff.counts(now);
        let mut route_refusals: Vec<_> = hints
            .refusals
            .iter()
            .map(|(a, (why, _))| (*a, *why))
            .collect();
        route_refusals.sort_by_key(|(a, _)| *a);
        GuardStatus {
            epoch: *epoch,
            source_backoffs,
            address_backoffs,
            paused: backoff.paused(wall),
            reserve_hints: hints.reserve.len(),
            dial_hints: hints.dial.len(),
            route_refusals,
            epoch_discards: hints.epoch_discards,
            hourly_retry_bad_tags: backoff.hourly_retry_bad_tags(),
        }
    }
}
