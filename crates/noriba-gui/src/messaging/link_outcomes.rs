//! The last handshake outcome of each dialled address, kept per project (#375, spec 5.5 "project layer").
//!
//! The mirror watcher records how its dial to an address ended before the dial's result is folded into a
//! `DialEnd`, so the App can tell a passcode mismatch from a peer that waits for budget or is simply gone. The
//! table holds only enums, an `Instant` and a counter: never bytes, keys, names or tags. It belongs to the
//! project's `ProjectNet` and is cleared when the project's credentials change (an old `BadTag` means nothing
//! under a new passcode).

use std::collections::HashMap;
use std::net::SocketAddrV4;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use noriba_messaging::handshake::HandshakeError;
use noriba_messaging::route::RouteError;

/// How many addresses the table keeps; recording a new one beyond this evicts the oldest outcome.
pub const MAX_OUTCOMES: usize = 256;

/// How the last dial to an address ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutcomeKind {
    /// A full handshake: the peer holds this project's passcode.
    Proved,
    /// The peer answered but its confirmation tag did not match: another passcode.
    BadTag,
    /// No send budget could be held, so nothing was dialled.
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
    /// The scope or the route check refused the dial; no connection was opened.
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
    /// Failures since the last `Proved` (0 after a success), for "2 in a row".
    pub failures_in_a_row: u32,
}

/// The per-project table of outcomes by address. Clone = the same table. Locks are short and never held across
/// I/O.
#[derive(Clone, Default)]
pub struct LinkOutcomes {
    table: Arc<Mutex<HashMap<SocketAddrV4, LinkOutcome>>>,
}

impl LinkOutcomes {
    /// An empty table.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<SocketAddrV4, LinkOutcome>> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes that the dial to `addr` ended as `kind` at `now`, a real handshake or dial result: it is the event
    /// and the verdict. A success resets the failure count, any other result adds one. A new address past
    /// [`MAX_OUTCOMES`] evicts the entry with the oldest `at`.
    pub fn record(&self, addr: SocketAddrV4, kind: OutcomeKind, now: Instant) {
        self.put(addr, kind, true, now);
    }

    /// Notes a bare denial (no budget to dial, or an attempt stop): an event and a failure, but no handshake or
    /// dial result, so the verdict stays as it was.
    pub fn record_denial(&self, addr: SocketAddrV4, kind: OutcomeKind, now: Instant) {
        self.put(addr, kind, false, now);
    }

    fn put(&self, addr: SocketAddrV4, kind: OutcomeKind, verdict: bool, now: Instant) {
        let mut table = self.lock();
        let before = table.get(&addr).copied();
        let failures_in_a_row = if kind == OutcomeKind::Proved {
            0
        } else {
            before.map_or(0, |o| o.failures_in_a_row).saturating_add(1)
        };
        let verdict = if verdict {
            Some(kind)
        } else {
            before.and_then(|o| o.verdict)
        };
        if before.is_none()
            && table.len() >= MAX_OUTCOMES
            && let Some(oldest) = table.iter().min_by_key(|(_, o)| o.at).map(|(a, _)| *a)
        {
            table.remove(&oldest);
        }
        table.insert(
            addr,
            LinkOutcome {
                kind,
                verdict,
                at: now,
                failures_in_a_row,
            },
        );
    }

    /// Every address with its last outcome, in no particular order.
    pub fn snapshot(&self) -> Vec<(SocketAddrV4, LinkOutcome)> {
        self.lock().iter().map(|(a, o)| (*a, *o)).collect()
    }

    /// Forgets everything (the project's credentials changed).
    pub fn clear(&self) {
        self.lock().clear();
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
        t.record(addr(1), OutcomeKind::BadTag, now);
        t.record(addr(2), OutcomeKind::NoBudget, now);
        t.record(addr(3), OutcomeKind::Paused, now);
        assert_eq!(kind_of(&t, addr(1)), OutcomeKind::BadTag);
        assert_eq!(kind_of(&t, addr(2)), OutcomeKind::NoBudget);
        assert_eq!(kind_of(&t, addr(3)), OutcomeKind::Paused);
    }

    #[test]
    fn a_later_success_resets_the_failures_in_a_row() {
        let t = LinkOutcomes::new();
        let now = Instant::now();
        t.record(addr(1), OutcomeKind::Unreachable, now);
        t.record(addr(1), OutcomeKind::Silent, now);
        let o = t.snapshot()[0].1;
        assert_eq!((o.kind, o.failures_in_a_row), (OutcomeKind::Silent, 2));
        t.record(addr(1), OutcomeKind::Proved, now);
        let o = t.snapshot()[0].1;
        assert_eq!((o.kind, o.failures_in_a_row), (OutcomeKind::Proved, 0));
        t.record(addr(1), OutcomeKind::BadTag, now);
        assert_eq!(t.snapshot()[0].1.failures_in_a_row, 1);
    }

    #[test]
    fn the_257th_address_evicts_the_oldest() {
        let t = LinkOutcomes::new();
        let base = Instant::now();
        for n in 0..MAX_OUTCOMES as u16 {
            t.record(
                addr(n),
                OutcomeKind::Silent,
                base + Duration::from_secs(u64::from(n)),
            );
        }
        assert_eq!(t.snapshot().len(), MAX_OUTCOMES);
        t.record(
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
            addr(1),
            OutcomeKind::Proved,
            base + Duration::from_secs(2000),
        );
        assert_eq!(t.snapshot().len(), MAX_OUTCOMES);
    }

    #[test]
    fn clear_forgets_everything_and_a_clone_shares_the_table() {
        let t = LinkOutcomes::new();
        let shared = t.clone();
        t.record(addr(1), OutcomeKind::BadTag, Instant::now());
        assert_eq!(shared.snapshot().len(), 1, "a clone is the same table");
        shared.clear();
        assert!(t.snapshot().is_empty());
    }

    #[test]
    fn a_bare_denial_never_hides_the_last_verdict() {
        let t = LinkOutcomes::new();
        let now = Instant::now();
        t.record(addr(1), OutcomeKind::BadTag, now);
        t.record_denial(addr(1), OutcomeKind::Paused, now);
        let o = t.snapshot()[0].1;
        assert_eq!(o.verdict, Some(OutcomeKind::BadTag));
        assert_eq!(o.kind, OutcomeKind::Paused);
        assert_eq!(o.failures_in_a_row, 2);
        t.record(addr(1), OutcomeKind::Proved, now);
        let o = t.snapshot()[0].1;
        assert_eq!(o.verdict, Some(OutcomeKind::Proved));
        assert_eq!(o.kind, OutcomeKind::Proved);
        assert_eq!(o.failures_in_a_row, 0);
    }

    #[test]
    fn a_denial_alone_has_no_verdict_and_a_handshake_no_budget_is_one() {
        let t = LinkOutcomes::new();
        let now = Instant::now();
        t.record_denial(addr(1), OutcomeKind::NoBudget, now);
        assert_eq!(t.snapshot()[0].1.verdict, None);
        t.record(addr(2), OutcomeKind::NoBudget, now);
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
    fn a_route_refusal_keeps_only_its_reason() {
        let t = LinkOutcomes::new();
        t.record(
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
