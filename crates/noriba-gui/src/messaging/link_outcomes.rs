//! The last handshake outcome of each dialled address, kept per project (#375, spec 5.5 "project layer").
//!
//! The mirror watcher records how its dial to an address ended before the dial's result is folded into a
//! `DialEnd`, so the App can tell a passcode mismatch from a peer that waits for budget or is simply gone. The
//! table holds only enums, an `Instant` and a counter: never bytes, keys, names or tags. It belongs to the
//! project's `ProjectNet` and is cleared when the project's credentials change (an old `BadTag` means nothing
//! under a new passcode). Like the directory it follows the guard's credential epoch: a dial of an older epoch
//! that ends after the switch writes nothing.

use std::collections::HashMap;
use std::net::SocketAddrV4;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use noriba_messaging::handshake::HandshakeError;
use noriba_messaging::route::RouteError;

/// How many addresses the table keeps; recording a new one beyond this evicts the oldest outcome whose verdict is
/// not `BadTag` (the oldest overall when every entry is a `BadTag`).
pub const MAX_OUTCOMES: usize = 256;

/// How the last dial to an address ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutcomeKind {
    /// A full handshake: the peer holds this project's passcode.
    Proved,
    /// The peer answered but its confirmation tag did not match: another passcode.
    BadTag,
    /// No budget: either no send budget could be held so nothing was dialled (a denial), or a handshake ended in
    /// "no handshake budget" (a verdict).
    NoBudget,
    /// The address has an attempt stop, so no bare try was made.
    Paused,
    /// The peer refused the handshake (or every offer).
    Refused,
    /// The peer is not the instance the dial expected.
    WrongPeer,
    /// The connection could not be made, or the peer closed where msg2 should come.
    Unreachable,
    /// Connected, but no msg2 came.
    Silent,
    /// The route check refused the dial; no connection was opened.
    RouteRefused(RouteError),
    /// Any other failure (a protocol violation, an abandoned handshake, a scope refusal).
    Other,
}

impl OutcomeKind {
    /// The outcome a failed handshake stands for; `None` for the own instance, which is no peer at all.
    pub fn of_handshake_error(error: HandshakeError) -> Option<Self> {
        use std::io::ErrorKind;
        Some(match error {
            HandshakeError::BadTag => Self::BadTag,
            HandshakeError::WrongPeer => Self::WrongPeer,
            HandshakeError::Refused | HandshakeError::Rejected => Self::Refused,
            HandshakeError::NoBudget => Self::NoBudget,
            HandshakeError::Io(ErrorKind::TimedOut | ErrorKind::WouldBlock) => Self::Silent,
            HandshakeError::Io(_) => Self::Unreachable,
            HandshakeError::SelfPeer => return None,
            HandshakeError::Abandoned | HandshakeError::Protocol => Self::Other,
        })
    }
}

/// The last outcome of one address. `kind` is the last event, which includes a bare denial (`NoBudget` /
/// `Paused`: nothing was dialled); `verdict` is the last real handshake or dial result and is never replaced by a
/// denial, so a `BadTag` stays visible while the address is paused (the sidebar reads the verdict for the
/// passcode mismatch, #375 Task 22). `Proved` sets both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkOutcome {
    /// How the dial ended.
    pub kind: OutcomeKind,
    /// The last real handshake or dial result.
    pub verdict: Option<OutcomeKind>,
    /// When it ended.
    pub at: Instant,
    /// When `verdict` was set: only by a real result (`record`), never by a denial. Meaningful when `verdict` is
    /// `Some`; one stale verdict is told from a fresh one by this time, not by `at`.
    pub verdict_at: Instant,
    /// When the address last ended in `Proved`; kept by every later result and denial (a failure after a proof does
    /// not unsay that the passcode worked), gone with the table on an epoch change.
    pub proved_at: Option<Instant>,
    /// Failed reconnects since the last `Proved` (0 after a success), for "2 in a row": one per finished dial
    /// (its final outcome), however many connections or ticket offers it made.
    pub failures_in_a_row: u32,
}

/// The per-project table of outcomes by address. Clone = the same table. Locks are short and never held across
/// I/O.
#[derive(Clone, Default)]
pub struct LinkOutcomes {
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    /// The credential epoch the entries belong to.
    epoch: u64,
    table: HashMap<SocketAddrV4, LinkOutcome>,
}

impl LinkOutcomes {
    /// An empty table.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes that the dial of `epoch` to `addr` ended as `kind` at `now`, a real handshake or dial result: it is the event
    /// and the verdict. A success resets the failure count, any other result adds one. A new address past
    /// [`MAX_OUTCOMES`] evicts the entry with the oldest `at` whose verdict is not `BadTag` (the oldest overall
    /// when all are). Returns whether the entry's kind, verdict, failure count or proof time changed (the caller
    /// wakes the UI then: the Edit project list reads this table).
    pub fn record(&self, epoch: u64, addr: SocketAddrV4, kind: OutcomeKind, now: Instant) -> bool {
        self.put(epoch, addr, kind, true, now)
    }

    /// Notes a bare denial (no budget to dial, or an attempt stop): an event and a failure, but no handshake or
    /// dial result, so the verdict stays as it was. Returns whether the entry changed, as `record` does.
    pub fn record_denial(
        &self,
        epoch: u64,
        addr: SocketAddrV4,
        kind: OutcomeKind,
        now: Instant,
    ) -> bool {
        self.put(epoch, addr, kind, false, now)
    }

    fn put(
        &self,
        epoch: u64,
        addr: SocketAddrV4,
        kind: OutcomeKind,
        verdict: bool,
        now: Instant,
    ) -> bool {
        let mut state = self.lock();
        // A dial that began under credentials that have since ended writes nothing; a newer epoch (a cutover
        // that did not call `begin_epoch`) is adopted, dropping the older entries.
        if epoch < state.epoch {
            return false;
        }
        if epoch > state.epoch {
            state.epoch = epoch;
            state.table.clear();
        }
        let table = &mut state.table;
        let before = table.get(&addr).copied();
        let failures_in_a_row = if kind == OutcomeKind::Proved {
            0
        } else {
            before.map_or(0, |o| o.failures_in_a_row).saturating_add(1)
        };
        let verdict_at = if verdict {
            now
        } else {
            before.map_or(now, |o| o.verdict_at)
        };
        let proved_at = if kind == OutcomeKind::Proved {
            Some(now)
        } else {
            before.and_then(|o| o.proved_at)
        };
        let verdict = if verdict {
            Some(kind)
        } else {
            before.and_then(|o| o.verdict)
        };
        if before.is_none() && table.len() >= MAX_OUTCOMES {
            // A `BadTag` verdict is the one the Edit project hint needs, so a flood of new addresses evicts the
            // oldest other entry first; only a table of `BadTag`s alone gives up its oldest.
            let oldest = table
                .iter()
                .filter(|(_, o)| o.verdict != Some(OutcomeKind::BadTag))
                .min_by_key(|(_, o)| o.at)
                .or_else(|| table.iter().min_by_key(|(_, o)| o.at))
                .map(|(a, _)| *a);
            if let Some(oldest) = oldest {
                table.remove(&oldest);
            }
        }
        let changed = before.is_none_or(|o| {
            o.kind != kind
                || o.verdict != verdict
                || o.failures_in_a_row != failures_in_a_row
                || o.proved_at != proved_at
        });
        table.insert(
            addr,
            LinkOutcome {
                kind,
                verdict,
                at: now,
                verdict_at,
                proved_at,
                failures_in_a_row,
            },
        );
        changed
    }

    /// Every address with its last outcome, in no particular order.
    pub fn snapshot(&self) -> Vec<(SocketAddrV4, LinkOutcome)> {
        self.lock().table.iter().map(|(a, o)| (*a, *o)).collect()
    }

    /// The credential epoch moved on to `epoch`: every entry of the old one goes, and a later write of an older
    /// epoch is dropped. A call with the epoch already current changes nothing.
    pub fn begin_epoch(&self, epoch: u64) {
        let mut state = self.lock();
        if state.epoch != epoch {
            state.epoch = epoch;
            state.table.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;
    use std::net::Ipv4Addr;
    use std::time::Duration;

    fn addr(n: u16) -> SocketAddrV4 {
        SocketAddrV4::new(Ipv4Addr::new(10, 0, (n >> 8) as u8, n as u8), 41100)
    }

    fn kind_of(t: &LinkOutcomes, a: SocketAddrV4) -> OutcomeKind {
        t.snapshot()
            .into_iter()
            .find(|(x, _)| *x == a)
            .expect("recorded")
            .1
            .kind
    }

    #[test]
    fn a_record_reports_whether_the_entry_changed() {
        let t = LinkOutcomes::new();
        let a = addr(1);
        let now = Instant::now();
        assert!(t.record(0, a, OutcomeKind::Proved, now), "a new entry");
        assert!(
            !t.record(0, a, OutcomeKind::Proved, now),
            "the same proof again changes nothing"
        );
        assert!(t.record(0, a, OutcomeKind::BadTag, now), "a new kind");
        assert!(
            t.record(0, a, OutcomeKind::BadTag, now),
            "the same failure again counts one more"
        );
        assert!(
            t.record_denial(0, a, OutcomeKind::Paused, now),
            "a denial is an event"
        );
        assert!(
            t.record(0, a, OutcomeKind::Proved, now),
            "a proof after failures resets them"
        );
        assert!(
            !t.record(0, a, OutcomeKind::Proved, now),
            "and repeats quietly"
        );
        t.begin_epoch(5);
        assert!(
            !t.record(4, a, OutcomeKind::BadTag, now),
            "an older epoch writes nothing"
        );
    }

    #[test]
    fn handshake_errors_map_to_their_kinds() {
        let k = OutcomeKind::of_handshake_error;
        assert_eq!(k(HandshakeError::BadTag), Some(OutcomeKind::BadTag));
        assert_eq!(k(HandshakeError::NoBudget), Some(OutcomeKind::NoBudget));
        assert_eq!(k(HandshakeError::WrongPeer), Some(OutcomeKind::WrongPeer));
        assert_eq!(k(HandshakeError::Refused), Some(OutcomeKind::Refused));
        assert_eq!(k(HandshakeError::Rejected), Some(OutcomeKind::Refused));
        assert_eq!(
            k(HandshakeError::Io(ErrorKind::TimedOut)),
            Some(OutcomeKind::Silent)
        );
        assert_eq!(
            k(HandshakeError::Io(ErrorKind::ConnectionReset)),
            Some(OutcomeKind::Unreachable)
        );
        assert_eq!(k(HandshakeError::SelfPeer), None, "the own PC is no peer");
    }

    #[test]
    fn a_recorded_kind_is_kept_per_address() {
        let t = LinkOutcomes::new();
        let now = Instant::now();
        t.record(0, addr(1), OutcomeKind::BadTag, now);
        t.record(0, addr(2), OutcomeKind::NoBudget, now);
        t.record(0, addr(3), OutcomeKind::Paused, now);
        assert_eq!(kind_of(&t, addr(1)), OutcomeKind::BadTag);
        assert_eq!(kind_of(&t, addr(2)), OutcomeKind::NoBudget);
        assert_eq!(kind_of(&t, addr(3)), OutcomeKind::Paused);
    }

    #[test]
    fn a_later_success_resets_the_failures_in_a_row() {
        let t = LinkOutcomes::new();
        let now = Instant::now();
        t.record(0, addr(1), OutcomeKind::Unreachable, now);
        t.record(0, addr(1), OutcomeKind::Silent, now);
        let o = t.snapshot()[0].1;
        assert_eq!((o.kind, o.failures_in_a_row), (OutcomeKind::Silent, 2));
        t.record(0, addr(1), OutcomeKind::Proved, now);
        let o = t.snapshot()[0].1;
        assert_eq!((o.kind, o.failures_in_a_row), (OutcomeKind::Proved, 0));
        t.record(0, addr(1), OutcomeKind::BadTag, now);
        assert_eq!(t.snapshot()[0].1.failures_in_a_row, 1);
    }

    #[test]
    fn the_257th_address_evicts_the_oldest() {
        let t = LinkOutcomes::new();
        let base = Instant::now();
        for n in 0..MAX_OUTCOMES as u16 {
            t.record(
                0,
                addr(n),
                OutcomeKind::Silent,
                base + Duration::from_secs(u64::from(n)),
            );
        }
        assert_eq!(t.snapshot().len(), MAX_OUTCOMES);
        t.record(
            0,
            addr(1000),
            OutcomeKind::BadTag,
            base + Duration::from_secs(1000),
        );
        let snap = t.snapshot();
        assert_eq!(snap.len(), MAX_OUTCOMES);
        assert!(
            snap.iter().all(|(a, _)| *a != addr(0)),
            "the oldest is gone"
        );
        assert!(snap.iter().any(|(a, _)| *a == addr(1)));
        assert!(snap.iter().any(|(a, _)| *a == addr(1000)));
        // Updating a kept address never evicts.
        t.record(
            0,
            addr(1),
            OutcomeKind::Proved,
            base + Duration::from_secs(2000),
        );
        assert_eq!(t.snapshot().len(), MAX_OUTCOMES);
    }

    #[test]
    fn a_flood_of_new_addresses_never_evicts_a_bad_tag_while_others_remain() {
        let t = LinkOutcomes::new();
        let base = Instant::now();
        t.record(0, addr(0), OutcomeKind::BadTag, base);
        for n in 1..MAX_OUTCOMES as u16 {
            t.record(
                0,
                addr(n),
                OutcomeKind::Unreachable,
                base + Duration::from_secs(u64::from(n)),
            );
        }
        t.record(
            0,
            addr(1000),
            OutcomeKind::Unreachable,
            base + Duration::from_secs(1000),
        );
        let snap = t.snapshot();
        assert_eq!(snap.len(), MAX_OUTCOMES);
        assert!(snap.iter().any(|(a, _)| *a == addr(0)), "the BadTag stays");
        assert!(
            snap.iter().all(|(a, _)| *a != addr(1)),
            "the oldest other entry goes"
        );
    }

    #[test]
    fn when_every_entry_is_a_bad_tag_the_oldest_goes() {
        let t = LinkOutcomes::new();
        let base = Instant::now();
        for n in 0..MAX_OUTCOMES as u16 {
            t.record(
                0,
                addr(n),
                OutcomeKind::BadTag,
                base + Duration::from_secs(u64::from(n)),
            );
        }
        t.record(
            0,
            addr(1000),
            OutcomeKind::BadTag,
            base + Duration::from_secs(1000),
        );
        let snap = t.snapshot();
        assert_eq!(snap.len(), MAX_OUTCOMES);
        assert!(snap.iter().all(|(a, _)| *a != addr(0)));
        assert!(snap.iter().any(|(a, _)| *a == addr(1000)));
    }

    #[test]
    fn a_new_epoch_forgets_everything_and_a_clone_shares_the_table() {
        let t = LinkOutcomes::new();
        let shared = t.clone();
        t.record(0, addr(1), OutcomeKind::BadTag, Instant::now());
        assert_eq!(shared.snapshot().len(), 1, "a clone is the same table");
        shared.begin_epoch(1);
        assert!(t.snapshot().is_empty());
    }

    #[test]
    fn a_bare_denial_never_hides_the_last_verdict() {
        let t = LinkOutcomes::new();
        let now = Instant::now();
        t.record(0, addr(1), OutcomeKind::BadTag, now);
        t.record_denial(0, addr(1), OutcomeKind::Paused, now);
        let o = t.snapshot()[0].1;
        assert_eq!(o.verdict, Some(OutcomeKind::BadTag));
        assert_eq!(o.kind, OutcomeKind::Paused);
        assert_eq!(o.failures_in_a_row, 2);
        t.record(0, addr(1), OutcomeKind::Proved, now);
        let o = t.snapshot()[0].1;
        assert_eq!(o.verdict, Some(OutcomeKind::Proved));
        assert_eq!(o.kind, OutcomeKind::Proved);
        assert_eq!(o.failures_in_a_row, 0);
    }

    #[test]
    fn a_denial_keeps_the_time_of_the_verdict() {
        let t = LinkOutcomes::new();
        let t0 = Instant::now();
        t.record(0, addr(1), OutcomeKind::BadTag, t0);
        t.record_denial(0, addr(1), OutcomeKind::Paused, t0 + Duration::from_secs(5));
        let o = t.snapshot()[0].1;
        assert_eq!((o.at, o.verdict_at), (t0 + Duration::from_secs(5), t0));
    }

    #[test]
    fn a_failure_after_a_proof_keeps_the_time_of_the_proof() {
        let t = LinkOutcomes::new();
        let t0 = Instant::now();
        t.record(0, addr(1), OutcomeKind::Proved, t0);
        t.record(0, addr(1), OutcomeKind::Silent, t0 + Duration::from_secs(5));
        t.record_denial(0, addr(1), OutcomeKind::Paused, t0 + Duration::from_secs(6));
        assert_eq!(t.snapshot()[0].1.proved_at, Some(t0));
        assert!(
            t.record(0, addr(1), OutcomeKind::Proved, t0 + Duration::from_secs(8)),
            "a moved proof time is a change"
        );
        assert!(
            t.record(0, addr(1), OutcomeKind::Proved, t0 + Duration::from_secs(9)),
            "a second proof in a row still moves the proof time"
        );
        t.begin_epoch(1);
        t.record(1, addr(1), OutcomeKind::Silent, t0 + Duration::from_secs(7));
        assert_eq!(t.snapshot()[0].1.proved_at, None, "gone with the epoch");
    }

    #[test]
    fn a_denial_alone_has_no_verdict_and_a_handshake_no_budget_is_one() {
        let t = LinkOutcomes::new();
        let now = Instant::now();
        t.record_denial(0, addr(1), OutcomeKind::NoBudget, now);
        assert_eq!(t.snapshot()[0].1.verdict, None);
        t.record(0, addr(2), OutcomeKind::NoBudget, now);
        assert_eq!(
            t.snapshot()
                .iter()
                .find(|(a, _)| *a == addr(2))
                .unwrap()
                .1
                .verdict,
            Some(OutcomeKind::NoBudget)
        );
    }

    #[test]
    fn a_write_of_an_older_epoch_is_dropped_after_begin_epoch() {
        let t = LinkOutcomes::new();
        t.record(4, addr(1), OutcomeKind::BadTag, Instant::now());
        t.begin_epoch(5);
        assert!(t.snapshot().is_empty(), "the old epoch's entries go");
        t.record(4, addr(1), OutcomeKind::BadTag, Instant::now());
        t.record_denial(4, addr(2), OutcomeKind::Paused, Instant::now());
        assert!(
            t.snapshot().is_empty(),
            "a late write of epoch 4 is dropped"
        );
        t.record(5, addr(1), OutcomeKind::Silent, Instant::now());
        assert_eq!(t.snapshot().len(), 1);
        t.begin_epoch(5);
        assert_eq!(
            t.snapshot().len(),
            1,
            "the current epoch again changes nothing"
        );
    }

    #[test]
    fn a_route_refusal_keeps_only_its_reason() {
        let t = LinkOutcomes::new();
        t.record(
            0,
            addr(1),
            OutcomeKind::RouteRefused(RouteError::LeavesTunnel),
            Instant::now(),
        );
        assert_eq!(
            kind_of(&t, addr(1)),
            OutcomeKind::RouteRefused(RouteError::LeavesTunnel)
        );
    }
}
