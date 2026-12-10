//! Receiver source backoff, sender address backoff and the one-strike attempt stop (spec 5.7 "送り元の待ち時間",
//! "送る側").
//!
//! Everything lives in `GuardState` behind the guard's one lock. Monotonic time (`Instant`) measures the
//! backoffs; the stop is shown to the user, so it keeps a wall-clock resume time.

use super::*;
use noriba_messaging::handshake::{HandshakeError, HandshakeFailure, Stage};
use std::collections::{HashMap, VecDeque};
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;

/// Receiver source entries kept per project (spec 5.7 table caps).
const SOURCE_CAP: usize = 256;
/// Sender address entries kept per project.
const ADDRESS_CAP: usize = 256;
/// A receiver-side stall backoff starts here and doubles.
const STALL_FIRST: Duration = Duration::from_secs(1);
/// A sender-side address backoff starts here and doubles.
const ADDRESS_FIRST: Duration = Duration::from_secs(5);
/// Neither backoff grows past this.
const BACKOFF_MAX: Duration = Duration::from_secs(10 * 60);
/// A refused connection pushes the source's backoff to at least this far from now.
const REFUSED_MIN: Duration = Duration::from_secs(1);
/// Closes before any msg1 byte are free up to `FREE_CLOSES` inside this window (N3).
pub(super) const FREE_WINDOW: Duration = Duration::from_secs(10);
const FREE_CLOSES: usize = 4;
/// A stopped address is tried again once per this long, on the wall clock.
const STOP_RETRY: Duration = Duration::from_secs(60 * 60);

fn doubled(current: Duration, first: Duration) -> Duration {
    if current.is_zero() {
        first
    } else {
        (current * 2).min(BACKOFF_MAX)
    }
}

/// What the end of a responder connection does to its source's backoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Effect {
    /// A CPace that ran to the end with this IP (Ta verified): the backoff goes, a reserve hint is made.
    FullCpace,
    /// Stall-type doubling.
    Stall,
    /// An empty close before the first msg1 byte: free for the first `FREE_CLOSES` inside `FREE_WINDOW`.
    Free,
    /// The connection was refused before a reply: the backoff reaches at least now + 1 s.
    Refused,
    Nothing,
}

/// Spec 5.7: only a guess-like or stalling connection costs its source anything.
///
/// - `tags_verified` (Ta was right) is a full CPace whatever came after, e.g. `SelfPeer`.
/// - A ticketed `Abandoned` / `BadTag` needs a correct `offer_proof`, so it is not a guess; a refused offer
///   (`Rejected`, type 0x03) and a refused ticketed connection (`Refused`, handshake slots full) add nothing.
/// - `Protocol` after a complete msg1 adds nothing: spec 5.7 lists only `BadTag`, `Abandoned` and a msg1
///   that does not arrive as the stall types, and a malformed message is no guess (each such connection
///   still passes the admission limits). A msg1 that did not arrive in full is a stall at any error.
fn classify_responder(end: Result<(), HandshakeFailure>) -> Effect {
    let f = match end {
        Ok(()) => return Effect::FullCpace,
        Err(f) => f,
    };
    if f.tags_verified {
        return Effect::FullCpace;
    }
    match (f.error, f.stage) {
        (HandshakeError::Rejected, _) => Effect::Nothing,
        (HandshakeError::Refused, _) if f.ticketed => Effect::Nothing,
        (HandshakeError::Refused, _) => Effect::Refused,
        (HandshakeError::Abandoned | HandshakeError::BadTag, _) if f.ticketed => Effect::Nothing,
        (HandshakeError::Abandoned | HandshakeError::BadTag, _) => Effect::Stall,
        (_, Stage::PartialMsg1) => Effect::Stall,
        // The 1 s msg1 deadline passing with nothing read is a stall; an EOF or reset is an empty close.
        (
            HandshakeError::Io(ErrorKind::TimedOut | ErrorKind::WouldBlock),
            Stage::BeforeMsg1Byte,
        ) => Effect::Stall,
        (HandshakeError::Io(_), Stage::BeforeMsg1Byte) => Effect::Free,
        _ => Effect::Nothing,
    }
}

#[derive(Default)]
struct Source {
    /// The last doubling step applied; zero before the first stall.
    delay: Duration,
    until: Option<Instant>,
    /// The end of the stall-type part of `until` (a stall, `Abandoned`, `BadTag`, the 5th empty close); a
    /// `Refused` raise leaves it alone, so the admission can tell the two kinds of backoff apart.
    stall_until: Option<Instant>,
    /// Times of the free empty closes still inside `FREE_WINDOW`.
    closes: VecDeque<Instant>,
}

impl Source {
    fn in_backoff(&self, now: Instant) -> bool {
        self.until.is_some_and(|u| u > now)
    }

    /// An N3 free-close window is still running: its entry is not expired.
    fn window_running(&self, now: Instant) -> bool {
        self.closes
            .back()
            .is_some_and(|t| now.duration_since(*t) < FREE_WINDOW)
    }

    fn raise(&mut self, to: Instant) {
        self.until = Some(self.until.map_or(to, |u| u.max(to)));
    }
}

/// An attempt stop (bare tries only). The hourly retry is due when either clock says the hour is over, so a
/// wall clock set back cannot hold the retry off for longer than the hour.
#[derive(Clone, Copy)]
struct Stop {
    /// Resume time shown to the user; a time in the past means the hourly retry is due.
    resume: SystemTime,
    due: Instant,
}

impl Stop {
    fn new(now: Instant, wall: SystemTime) -> Self {
        Self {
            resume: wall + STOP_RETRY,
            due: now + STOP_RETRY,
        }
    }

    fn retry_due(&self, now: Instant, wall: SystemTime) -> bool {
        now >= self.due || wall >= self.resume
    }
}

#[derive(Default)]
struct Address {
    delay: Duration,
    until: Option<Instant>,
    stop: Option<Stop>,
}

impl Address {
    fn in_backoff(&self, now: Instant) -> bool {
        self.stop.is_some() || self.until.is_some_and(|u| u > now)
    }
}

/// The backoff side of `GuardState`.
#[derive(Default)]
pub(super) struct Backoff {
    sources: HashMap<Ipv4Addr, Source>,
    addrs: HashMap<SocketAddrV4, Address>,
    /// Hourly-retry results that ended in a bare `BadTag`: the notifier must not count them (spec 5.7).
    hourly_retry_bad_tags: u64,
}

impl Backoff {
    /// Lifts the attempt stop on `addr`; a running ticketed backoff stays.
    pub(super) fn lift_stop(&mut self, addr: SocketAddrV4) {
        if let Some(a) = self.addrs.get_mut(&addr) {
            a.stop = None;
            if a.until.is_none() {
                self.addrs.remove(&addr);
            }
        }
    }

    pub(super) fn clear(&mut self) {
        self.sources.clear();
        self.addrs.clear();
    }

    /// The entry of `ip`, made when absent. A full table drops, in this order: entries with neither a running
    /// backoff nor a running N3 window (expired), then the entry with the oldest N3 window; an entry in backoff
    /// is never dropped, so when every entry is in backoff the new source gets no entry (the budgets alone
    /// handle it).
    fn source(&mut self, ip: Ipv4Addr, now: Instant) -> Option<&mut Source> {
        if !self.sources.contains_key(&ip) && self.sources.len() >= SOURCE_CAP {
            self.sources
                .retain(|_, s| s.in_backoff(now) || s.window_running(now));
            if self.sources.len() >= SOURCE_CAP {
                let oldest = self
                    .sources
                    .iter()
                    .filter(|(_, s)| !s.in_backoff(now))
                    .min_by_key(|(_, s)| s.closes.back().copied())
                    .map(|(ip, _)| *ip);
                if let Some(old) = oldest {
                    self.sources.remove(&old);
                }
            }
            if self.sources.len() >= SOURCE_CAP {
                return None;
            }
        }
        Some(self.sources.entry(ip).or_default())
    }

    fn address(&mut self, addr: SocketAddrV4, now: Instant) -> Option<&mut Address> {
        if !self.addrs.contains_key(&addr) && self.addrs.len() >= ADDRESS_CAP {
            self.addrs.retain(|_, a| a.in_backoff(now));
            if self.addrs.len() >= ADDRESS_CAP {
                return None;
            }
        }
        Some(self.addrs.entry(addr).or_default())
    }

    fn stall(&mut self, ip: Ipv4Addr, now: Instant) {
        if let Some(s) = self.source(ip, now) {
            s.delay = doubled(s.delay, STALL_FIRST);
            let to = now + s.delay;
            s.raise(to);
            s.stall_until = Some(s.stall_until.map_or(to, |u| u.max(to)));
        }
    }

    fn apply(&mut self, effect: Effect, ip: Ipv4Addr, now: Instant) {
        match effect {
            Effect::FullCpace => {
                self.sources.remove(&ip);
            }
            Effect::Stall => self.stall(ip, now),
            Effect::Refused => {
                if let Some(s) = self.source(ip, now) {
                    s.raise(now + REFUSED_MIN);
                }
            }
            Effect::Free => {
                let Some(s) = self.source(ip, now) else {
                    return; // table full of backoffs: the budgets handle this source
                };
                while s
                    .closes
                    .front()
                    .is_some_and(|t| now.duration_since(*t) >= FREE_WINDOW)
                {
                    s.closes.pop_front();
                }
                if s.closes.len() < FREE_CLOSES {
                    s.closes.push_back(now);
                } else {
                    self.stall(ip, now); // the 5th empty close inside the window is a stall (N3)
                }
            }
            Effect::Nothing => {}
        }
    }

    /// Resume time of a stop as shown, never further off than one retry period (the wall clock may be set back).
    fn resume(stop: &Stop, wall: SystemTime) -> SystemTime {
        stop.resume.min(wall + STOP_RETRY)
    }

    pub(super) fn counts(&self, now: Instant) -> (usize, usize) {
        (
            self.sources.values().filter(|s| s.in_backoff(now)).count(),
            self.addrs
                .values()
                .filter(|a| a.until.is_some_and(|u| u > now))
                .count(),
        )
    }

    pub(super) fn paused(&self, wall: SystemTime) -> Vec<(SocketAddrV4, SystemTime)> {
        let mut all: Vec<_> = self
            .addrs
            .iter()
            .filter_map(|(a, s)| s.stop.as_ref().map(|r| (*a, Self::resume(r, wall))))
            .collect();
        all.sort();
        all
    }

    pub(super) fn hourly_retry_bad_tags(&self) -> u64 {
        self.hourly_retry_bad_tags
    }
}

impl ProjectGuard {
    /// Responder end, from `HandshakeFailure` (or `Ok`). See `classify_responder` for what adds what.
    /// A full CPace with `ip` (the `Ok`, or any end with `tags_verified`) clears its backoff and makes a
    /// reserve hint; a valid offer proof alone never clears. A stale epoch changes nothing.
    ///
    /// Returns `true` when this end made a mismatch notice due: nothing qualified before and something does now
    /// (`Notify::record`), whether it can be shown at once or is held back by the 30 minutes. The caller wakes the
    /// UI thread, which takes it with `take_notice` or, when `has_notice` is false, arms a deadline at
    /// `notice_ready_at`. This is the only wake the notice needs from a background thread; further ends while a
    /// notice already qualifies return `false`.
    pub fn on_responder_end(
        &self,
        epoch: u64,
        ip: Ipv4Addr,
        end: Result<(), HandshakeFailure>,
    ) -> bool {
        let (now, wall) = (self.clock.now(), self.clock.wall());
        let mut g = self.lock();
        if g.epoch != epoch {
            return false;
        }
        let counted = end.as_ref().err().and_then(notify::counted_by_responder);
        let effect = classify_responder(end);
        let GuardState {
            backoff,
            hints,
            tickets,
            notify,
            ..
        } = &mut *g;
        backoff.apply(effect, ip, now);
        if effect == Effect::FullCpace {
            hints.record_cpace(ip, wall, tickets);
        }
        notify.record(now, ip, counted)
    }

    /// Initiator end for the address `addr` was dialled at.
    ///
    /// - Bare `BadTag`: the attempt stop for that address (bare tries only; tickets are still offered).
    /// - Ticketed `BadTag`, or a ticketed try whose ack is missing or wrong (`Protocol`): the address
    ///   backoff, 5 s doubling to 10 min. `Io` and everything else add nothing here (`mirror_watch::BACKOFF`).
    /// - `Ok` or `tags_verified`: a full CPace. It clears the source backoff of the IP and the address
    ///   backoff and records a reserve hint. It lifts no stop: that is `record_verified_listener` (the address
    ///   just dialled) and `on_peer_proved` (the peer's other verified listeners), which need the peer instance.
    /// - `hourly_retry` marks the result of a `take_hourly_retry` try; its bare `BadTag` is counted in
    ///   `GuardStatus::hourly_retry_bad_tags` so the notifier can leave it out.
    ///
    /// Returns `true` when this end made a mismatch notice due, like `on_responder_end`.
    pub fn on_initiator_end(
        &self,
        epoch: u64,
        addr: SocketAddrV4,
        end: Result<(), HandshakeFailure>,
        hourly_retry: bool,
    ) -> bool {
        let (now, wall) = (self.clock.now(), self.clock.wall());
        let mut g = self.lock();
        if g.epoch != epoch {
            return false;
        }
        let counted = end
            .as_ref()
            .err()
            .and_then(|f| notify::counted_by_initiator(f, hourly_retry));
        let GuardState {
            backoff,
            hints,
            tickets,
            notify,
            ..
        } = &mut *g;
        let ready = notify.record(now, *addr.ip(), counted);
        let full = match end {
            Ok(()) => true,
            Err(f) => f.tags_verified,
        };
        if full {
            backoff.sources.remove(addr.ip());
            if let Some(a) = backoff.addrs.get_mut(&addr) {
                a.until = None;
                a.delay = Duration::ZERO;
                if a.stop.is_none() {
                    backoff.addrs.remove(&addr);
                }
            }
            hints.record_cpace(*addr.ip(), wall, tickets);
            return ready;
        }
        let Err(f) = end else { return ready };
        match (f.error, f.ticketed) {
            (HandshakeError::BadTag, false) => {
                if hourly_retry {
                    backoff.hourly_retry_bad_tags += 1;
                }
                if let Some(a) = backoff.address(addr, now)
                    && a.stop.is_none()
                {
                    a.stop = Some(Stop::new(now, wall));
                }
            }
            (HandshakeError::BadTag | HandshakeError::Protocol, true) => {
                if let Some(a) = backoff.address(addr, now) {
                    a.delay = doubled(a.delay, ADDRESS_FIRST);
                    let to = now + a.delay;
                    a.until = Some(a.until.map_or(to, |u| u.max(to)));
                }
            }
            _ => {}
        }
        ready
    }

    /// A full CPace with `peer` ran to the end in either direction (a valid Ta, or a verified Tb): every
    /// attempt stop on an address that is `peer`'s verified listener is lifted (spec 5.7 "試行の中止", 5.4).
    /// The wiring calls it after any full CPace whose peer instance is known: the responder once
    /// `Session.peer_instance` is known after a valid Ta (also for a message connection), the initiator after
    /// any `Ok` / `tags_verified` with a known instance. A valid offer proof alone is not a full CPace. A stale
    /// epoch changes nothing; stops at other addresses stay. An address that only becomes `peer`'s verified
    /// listener through this very connection is covered by `record_verified_listener`, which lifts its stop
    /// when it keeps the record, so the call order of the two does not matter.
    pub fn on_peer_proved(&self, epoch: u64, peer: InstanceId) {
        let mut g = self.lock();
        if g.epoch != epoch {
            return;
        }
        let GuardState {
            backoff, tickets, ..
        } = &mut *g;
        backoff.addrs.retain(|addr, a| {
            if a.stop.is_some() && tickets.is_verified(peer, *addr) {
                a.stop = None;
            }
            a.stop.is_some() || a.until.is_some()
        });
    }

    /// Until when the receiver backoff of `ip` lasts; `None` when it is not in backoff.
    pub fn source_backoff(&self, ip: Ipv4Addr) -> Option<Instant> {
        let now = self.clock.now();
        let g = self.lock();
        g.backoff.sources.get(&ip)?.until.filter(|u| *u > now)
    }

    /// The resume time of the attempt stop on `addr` (bare tries only), for the CLI. A time in the past means
    /// the hourly retry is due, not that the stop has ended.
    pub fn address_paused(&self, addr: SocketAddrV4) -> Option<SystemTime> {
        let wall = self.clock.wall();
        let g = self.lock();
        g.backoff
            .addrs
            .get(&addr)?
            .stop
            .as_ref()
            .map(|r| Backoff::resume(r, wall))
    }

    /// Whether the receiver backoff of `ip` running now was raised by a stall-type end (a stall, `Abandoned`,
    /// `BadTag`, the 5th empty close), not only by a `Refused` connection. Epoch-free, like `source_backoff`.
    pub fn source_backoff_is_stall(&self, ip: Ipv4Addr) -> bool {
        let now = self.clock.now();
        let g = self.lock();
        g.backoff
            .sources
            .get(&ip)
            .and_then(|s| s.stall_until)
            .is_some_and(|u| u > now)
    }

    /// Until when the ticketed-failure backoff of `addr` lasts; `None` when it is not in backoff.
    pub fn address_backoff(&self, addr: SocketAddrV4) -> Option<Instant> {
        let now = self.clock.now();
        let g = self.lock();
        g.backoff.addrs.get(&addr)?.until.filter(|u| *u > now)
    }

    /// Whether `take_hourly_retry` would grant its right now, without taking it (the watcher's selection looks;
    /// the dial takes the right when it is about to connect, so a dial cancelled earlier burns nothing).
    pub fn hourly_retry_due(&self, addr: SocketAddrV4) -> bool {
        let (now, wall) = (self.clock.now(), self.clock.wall());
        self.lock()
            .backoff
            .addrs
            .get(&addr)
            .and_then(|a| a.stop)
            .is_some_and(|stop| stop.retry_due(now, wall))
    }

    /// The one retry right of a stopped address per hour, shared by `MirrorWatcher` and `msg send`: true for
    /// the first caller once the hour is over (and the next right comes an hour later), false for the second.
    /// A stop is never lifted by this alone, nor by an mDNS change (there is no call for it).
    pub fn take_hourly_retry(&self, addr: SocketAddrV4) -> bool {
        let (now, wall) = (self.clock.now(), self.clock.wall());
        let mut g = self.lock();
        let Some(a) = g.backoff.addrs.get_mut(&addr) else {
            return false;
        };
        let Some(stop) = a.stop else {
            return false;
        };
        if !stop.retry_due(now, wall) {
            return false;
        }
        a.stop = Some(Stop::new(now, wall));
        true
    }
}
