//! Receiver source backoff, sender address backoff, the attempt stop and the hourly retry (spec 5.7).

use super::backoff::FREE_WINDOW;
use super::*;
use noriba_messaging::handshake::{HandshakeError, HandshakeFailure, Stage};
use noriba_messaging::route::RouteError;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;

pub(super) const SEC: Duration = Duration::from_secs(1);
pub(super) const HOUR: Duration = Duration::from_secs(60 * 60);
const SRC: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 7);

pub(super) fn guard() -> (ProjectGuard, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new());
    (ProjectGuard::new(clock.clone()), clock)
}

fn fail(
    error: HandshakeError,
    ticketed: bool,
    stage: Stage,
    tags_verified: bool,
) -> Result<(), HandshakeFailure> {
    Err(HandshakeFailure {
        error,
        ticketed,
        stage,
        tags_verified,
    })
}

/// A responder failure of a bare connection that got past msg1.
pub(super) fn bare(error: HandshakeError) -> Result<(), HandshakeFailure> {
    fail(error, false, Stage::AfterMsg1, false)
}

/// A responder failure of a connection that was offered a ticket.
pub(super) fn ticketed(error: HandshakeError) -> Result<(), HandshakeFailure> {
    fail(error, true, Stage::AfterMsg1, false)
}

/// An empty close: EOF before the first msg1 byte.
pub(super) fn empty_close() -> Result<(), HandshakeFailure> {
    fail(
        HandshakeError::Io(ErrorKind::UnexpectedEof),
        false,
        Stage::BeforeMsg1Byte,
        false,
    )
}

pub(super) fn addr(port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 20), port)
}

/// How far from now the source backoff of `ip` lasts.
fn source_left(g: &ProjectGuard, clock: &FakeClock, ip: Ipv4Addr) -> Option<Duration> {
    g.source_backoff(ip).map(|u| u - clock.now())
}

fn addr_left(g: &ProjectGuard, clock: &FakeClock, a: SocketAddrV4) -> Option<Duration> {
    g.address_backoff(a).map(|u| u - clock.now())
}

/// Starts a stall backoff on `SRC`.
fn stall_once(g: &ProjectGuard) {
    g.on_responder_end(g.epoch(), SRC, bare(HandshakeError::Abandoned));
}

// ---------- responder ----------

#[test]
fn a_bare_bad_tag_or_abandon_doubles_the_source_backoff_to_ten_minutes() {
    for error in [HandshakeError::BadTag, HandshakeError::Abandoned] {
        let (g, clock) = guard();
        for k in 0..12u32 {
            g.on_responder_end(g.epoch(), SRC, bare(error));
            let want = Duration::from_secs(1 << k).min(Duration::from_secs(600));
            assert_eq!(
                source_left(&g, &clock, SRC),
                Some(want),
                "{error:?} step {k}"
            );
        }
    }
}

#[test]
fn a_stall_backoff_ends_by_itself_and_belongs_to_one_ip() {
    let (g, clock) = guard();
    stall_once(&g);
    assert_eq!(source_left(&g, &clock, Ipv4Addr::new(192, 168, 1, 8)), None);
    clock.advance(SEC);
    assert_eq!(g.source_backoff(SRC), None, "the backoff has run out");
}

#[test]
fn a_ticketed_abandon_or_bad_tag_adds_nothing() {
    let (g, clock) = guard();
    g.on_responder_end(g.epoch(), SRC, ticketed(HandshakeError::Abandoned));
    g.on_responder_end(g.epoch(), SRC, ticketed(HandshakeError::BadTag));
    assert_eq!(g.source_backoff(SRC), None);
    // And it does not make a running backoff longer either.
    stall_once(&g);
    g.on_responder_end(g.epoch(), SRC, ticketed(HandshakeError::Abandoned));
    assert_eq!(source_left(&g, &clock, SRC), Some(SEC));
}

#[test]
fn a_refused_offer_adds_nothing() {
    let (g, clock) = guard();
    g.on_responder_end(g.epoch(), SRC, ticketed(HandshakeError::Rejected));
    g.on_responder_end(g.epoch(), SRC, bare(HandshakeError::Rejected));
    assert_eq!(g.source_backoff(SRC), None);
    stall_once(&g);
    g.on_responder_end(g.epoch(), SRC, ticketed(HandshakeError::Rejected));
    assert_eq!(
        source_left(&g, &clock, SRC),
        Some(SEC),
        "a refusal neither extends nor clears"
    );
}

#[test]
fn refused_reaches_one_second_from_now_and_is_never_additive() {
    let (g, clock) = guard();
    let refused = || bare(HandshakeError::Refused);
    g.on_responder_end(g.epoch(), SRC, refused());
    assert_eq!(source_left(&g, &clock, SRC), Some(SEC));
    // A second one at once: still 1 s from now, not 2 s.
    g.on_responder_end(g.epoch(), SRC, refused());
    assert_eq!(source_left(&g, &clock, SRC), Some(SEC));
    // Half a second later it is again "now + 1 s", i.e. longer than what was left.
    clock.advance(SEC / 2);
    g.on_responder_end(g.epoch(), SRC, refused());
    assert_eq!(source_left(&g, &clock, SRC), Some(SEC));
}

#[test]
fn refused_never_shortens_a_longer_backoff() {
    let (g, clock) = guard();
    for _ in 0..4 {
        stall_once(&g); // 1, 2, 4, 8 s
    }
    g.on_responder_end(g.epoch(), SRC, bare(HandshakeError::Refused));
    assert_eq!(source_left(&g, &clock, SRC), Some(8 * SEC));
}

#[test]
fn refused_does_not_start_the_doubling() {
    let (g, clock) = guard();
    g.on_responder_end(g.epoch(), SRC, bare(HandshakeError::Refused));
    clock.advance(SEC);
    // The first stall after refusals is still the first step, 1 s.
    stall_once(&g);
    assert_eq!(source_left(&g, &clock, SRC), Some(SEC));
}

#[test]
fn a_refused_ticketed_connection_adds_nothing() {
    // Handshake slots full for a ticketed connection: spec 5.7 puts no backoff on its source.
    let (g, _clock) = guard();
    g.on_responder_end(g.epoch(), SRC, ticketed(HandshakeError::Refused));
    assert_eq!(g.source_backoff(SRC), None);
}

#[test]
fn four_empty_closes_in_ten_seconds_are_free_and_the_fifth_is_a_stall() {
    let (g, clock) = guard();
    for k in 0..4 {
        g.on_responder_end(g.epoch(), SRC, empty_close());
        assert_eq!(g.source_backoff(SRC), None, "empty close {k} is free");
        clock.advance(SEC);
    }
    g.on_responder_end(g.epoch(), SRC, empty_close());
    assert_eq!(
        source_left(&g, &clock, SRC),
        Some(SEC),
        "the 5th inside 10 s starts the stall backoff"
    );
    // The next one doubles it.
    g.on_responder_end(g.epoch(), SRC, empty_close());
    assert_eq!(source_left(&g, &clock, SRC), Some(2 * SEC));
}

#[test]
fn empty_closes_spread_over_more_than_ten_seconds_stay_free() {
    let (g, clock) = guard();
    for _ in 0..20 {
        g.on_responder_end(g.epoch(), SRC, empty_close());
        clock.advance(3 * SEC); // at most 4 inside any 10 s
    }
    assert_eq!(g.source_backoff(SRC), None);
}

#[test]
fn the_empty_close_counter_belongs_to_one_ip() {
    let (g, _clock) = guard();
    let other = Ipv4Addr::new(192, 168, 1, 9);
    for _ in 0..4 {
        g.on_responder_end(g.epoch(), SRC, empty_close());
    }
    g.on_responder_end(g.epoch(), other, empty_close());
    assert_eq!(
        g.source_backoff(other),
        None,
        "the other IP has its own four"
    );
}

#[test]
fn a_connection_reset_before_msg1_counts_as_an_empty_close() {
    let (g, _clock) = guard();
    let reset = || {
        fail(
            HandshakeError::Io(ErrorKind::ConnectionReset),
            false,
            Stage::BeforeMsg1Byte,
            false,
        )
    };
    for _ in 0..4 {
        g.on_responder_end(g.epoch(), SRC, reset());
    }
    assert_eq!(g.source_backoff(SRC), None);
    g.on_responder_end(g.epoch(), SRC, reset());
    assert!(g.source_backoff(SRC).is_some());
}

#[test]
fn a_msg1_deadline_timeout_is_a_stall_at_once() {
    for kind in [ErrorKind::TimedOut, ErrorKind::WouldBlock] {
        let (g, clock) = guard();
        g.on_responder_end(
            g.epoch(),
            SRC,
            fail(
                HandshakeError::Io(kind),
                false,
                Stage::BeforeMsg1Byte,
                false,
            ),
        );
        assert_eq!(
            source_left(&g, &clock, SRC),
            Some(SEC),
            "{kind:?} before any byte"
        );
    }
}

#[test]
fn a_partial_msg1_is_always_a_stall() {
    for error in [
        HandshakeError::Io(ErrorKind::UnexpectedEof),
        HandshakeError::Io(ErrorKind::TimedOut),
        HandshakeError::Protocol,
    ] {
        let (g, clock) = guard();
        g.on_responder_end(
            g.epoch(),
            SRC,
            fail(error, false, Stage::PartialMsg1, false),
        );
        assert_eq!(source_left(&g, &clock, SRC), Some(SEC), "{error:?}");
        g.on_responder_end(
            g.epoch(),
            SRC,
            fail(error, false, Stage::PartialMsg1, false),
        );
        assert_eq!(
            source_left(&g, &clock, SRC),
            Some(2 * SEC),
            "{error:?} doubles"
        );
    }
}

#[test]
fn errors_after_a_complete_msg1_that_are_no_guess_add_nothing() {
    // `Protocol` after msg1 (a malformed message is no guess; spec 5.7 lists only BadTag, Abandoned and a
    // msg1 that does not arrive), a vanished peer, a wrong peer, no budget.
    let (g, _clock) = guard();
    for error in [
        HandshakeError::Protocol,
        HandshakeError::Io(ErrorKind::UnexpectedEof),
        HandshakeError::Io(ErrorKind::TimedOut),
        HandshakeError::WrongPeer,
        HandshakeError::NoBudget,
    ] {
        g.on_responder_end(g.epoch(), SRC, bare(error));
        assert_eq!(g.source_backoff(SRC), None, "{error:?}");
    }
}

#[test]
fn a_full_cpace_clears_the_source_backoff_and_makes_a_reserve_hint() {
    let (g, clock) = guard();
    for _ in 0..3 {
        stall_once(&g);
    }
    assert!(g.source_backoff(SRC).is_some());
    assert!(!g.is_reserve_hinted(SRC));
    g.on_responder_end(g.epoch(), SRC, Ok(()));
    assert_eq!(g.source_backoff(SRC), None);
    assert!(g.is_reserve_hinted(SRC));
    // The doubling starts over.
    stall_once(&g);
    assert_eq!(source_left(&g, &clock, SRC), Some(SEC));
}

#[test]
fn a_self_peer_after_a_valid_ta_counts_as_a_full_cpace() {
    let (g, _clock) = guard();
    stall_once(&g);
    g.on_responder_end(
        g.epoch(),
        SRC,
        fail(HandshakeError::SelfPeer, false, Stage::AfterMsg1, true),
    );
    assert_eq!(g.source_backoff(SRC), None);
    assert!(g.is_reserve_hinted(SRC));
}

#[test]
fn a_self_peer_without_a_valid_ta_clears_and_hints_nothing() {
    let (g, _clock) = guard();
    stall_once(&g);
    g.on_responder_end(g.epoch(), SRC, bare(HandshakeError::SelfPeer));
    assert!(g.source_backoff(SRC).is_some());
    assert!(!g.is_reserve_hinted(SRC));
}

#[test]
fn a_valid_offer_proof_alone_never_clears_the_backoff() {
    // A ticketed connection proved the offer but never a full CPace (a copied msg1 looks the same).
    let (g, _clock) = guard();
    stall_once(&g);
    let until = g.source_backoff(SRC);
    for error in [
        HandshakeError::Abandoned,
        HandshakeError::BadTag,
        HandshakeError::Rejected,
        HandshakeError::Io(ErrorKind::UnexpectedEof),
    ] {
        g.on_responder_end(g.epoch(), SRC, ticketed(error));
    }
    assert_eq!(g.source_backoff(SRC), until);
    assert!(!g.is_reserve_hinted(SRC));
}

// ---------- initiator ----------

#[test]
fn a_bare_bad_tag_stops_that_address_only() {
    let (g, clock) = guard();
    let wall = clock.wall();
    g.on_initiator_end(g.epoch(), addr(5000), bare(HandshakeError::BadTag), false);
    assert_eq!(g.address_paused(addr(5000)), Some(wall + HOUR));
    assert_eq!(
        g.address_paused(addr(5001)),
        None,
        "another port of the same IP"
    );
    assert_eq!(
        g.address_backoff(addr(5000)),
        None,
        "a stop is not an address backoff"
    );
}

#[test]
fn a_stop_keeps_its_resume_time_when_another_bad_tag_arrives() {
    // A msg send that ignores the stop for a live roster entry can fail again; that must not push the retry.
    let (g, clock) = guard();
    let wall = clock.wall();
    g.on_initiator_end(g.epoch(), addr(5000), bare(HandshakeError::BadTag), false);
    clock.advance(HOUR / 2);
    g.on_initiator_end(g.epoch(), addr(5000), bare(HandshakeError::BadTag), false);
    assert_eq!(g.address_paused(addr(5000)), Some(wall + HOUR));
}

#[test]
fn a_ticketed_bad_tag_is_an_address_backoff_of_five_seconds_doubling_to_ten_minutes() {
    let (g, clock) = guard();
    let a = addr(5000);
    for (k, want) in [5, 10, 20, 40, 80, 160, 320, 600, 600]
        .into_iter()
        .enumerate()
    {
        g.on_initiator_end(g.epoch(), a, ticketed(HandshakeError::BadTag), false);
        assert_eq!(
            addr_left(&g, &clock, a),
            Some(Duration::from_secs(want)),
            "step {k}"
        );
    }
    assert_eq!(
        g.address_paused(a),
        None,
        "a ticketed BadTag never stops the address"
    );
    assert_eq!(addr_left(&g, &clock, addr(5001)), None);
}

#[test]
fn a_bad_ack_on_a_ticketed_try_is_an_address_backoff() {
    let (g, clock) = guard();
    g.on_initiator_end(
        g.epoch(),
        addr(5000),
        ticketed(HandshakeError::Protocol),
        false,
    );
    assert_eq!(addr_left(&g, &clock, addr(5000)), Some(5 * SEC));
    assert_eq!(g.address_paused(addr(5000)), None);
}

#[test]
fn a_bare_protocol_error_io_and_other_failures_add_nothing_on_the_initiator() {
    let (g, _clock) = guard();
    let a = addr(5000);
    g.on_initiator_end(g.epoch(), a, bare(HandshakeError::Protocol), false);
    for error in [
        HandshakeError::Io(ErrorKind::ConnectionRefused),
        HandshakeError::WrongPeer,
        HandshakeError::Abandoned,
        HandshakeError::Rejected,
        HandshakeError::Refused,
        HandshakeError::NoBudget,
    ] {
        g.on_initiator_end(g.epoch(), a, bare(error), false);
        g.on_initiator_end(g.epoch(), a, ticketed(error), false);
    }
    g.on_initiator_end(
        g.epoch(),
        a,
        ticketed(HandshakeError::Io(ErrorKind::TimedOut)),
        false,
    );
    assert_eq!(g.address_backoff(a), None);
    assert_eq!(g.address_paused(a), None);
    assert_eq!(g.status().address_backoffs, 0);
}

#[test]
fn an_address_backoff_ends_by_itself() {
    let (g, clock) = guard();
    g.on_initiator_end(
        g.epoch(),
        addr(5000),
        ticketed(HandshakeError::BadTag),
        false,
    );
    clock.advance(5 * SEC);
    assert_eq!(g.address_backoff(addr(5000)), None);
}

#[test]
fn an_initiator_ok_clears_the_source_backoff_and_makes_a_reserve_hint() {
    let (g, _clock) = guard();
    let a = addr(5000);
    g.on_responder_end(g.epoch(), *a.ip(), bare(HandshakeError::BadTag));
    assert!(g.source_backoff(*a.ip()).is_some());
    g.on_initiator_end(g.epoch(), a, Ok(()), false);
    assert_eq!(g.source_backoff(*a.ip()), None);
    assert!(g.is_reserve_hinted(*a.ip()));
}

#[test]
fn tags_verified_on_an_initiator_failure_is_a_full_cpace() {
    let (g, _clock) = guard();
    let a = addr(5000);
    g.on_responder_end(g.epoch(), *a.ip(), bare(HandshakeError::BadTag));
    g.on_initiator_end(
        g.epoch(),
        a,
        fail(
            HandshakeError::Io(ErrorKind::UnexpectedEof),
            false,
            Stage::AfterMsg1,
            true,
        ),
        false,
    );
    assert_eq!(g.source_backoff(*a.ip()), None);
    assert!(g.is_reserve_hinted(*a.ip()));
}

#[test]
fn an_initiator_failure_without_verified_tags_clears_nothing() {
    let (g, _clock) = guard();
    let a = addr(5000);
    g.on_responder_end(g.epoch(), *a.ip(), bare(HandshakeError::BadTag));
    let until = g.source_backoff(*a.ip());
    g.on_initiator_end(g.epoch(), a, ticketed(HandshakeError::Abandoned), false);
    g.on_initiator_end(
        g.epoch(),
        a,
        bare(HandshakeError::Io(ErrorKind::UnexpectedEof)),
        false,
    );
    assert_eq!(g.source_backoff(*a.ip()), until);
    assert!(!g.is_reserve_hinted(*a.ip()));
}

#[test]
fn a_full_cpace_also_ends_the_address_backoff() {
    let (g, _clock) = guard();
    let a = addr(5000);
    g.on_initiator_end(g.epoch(), a, ticketed(HandshakeError::BadTag), false);
    g.on_initiator_end(g.epoch(), a, Ok(()), false);
    assert_eq!(g.address_backoff(a), None);
}

// ---------- epoch ----------

#[test]
fn an_epoch_advance_clears_every_backoff_and_stop() {
    let (g, _clock) = guard();
    let a = addr(5000);
    stall_once(&g);
    g.on_initiator_end(g.epoch(), a, bare(HandshakeError::BadTag), false);
    g.on_initiator_end(
        g.epoch(),
        addr(5001),
        ticketed(HandshakeError::BadTag),
        false,
    );
    g.on_responder_end(g.epoch(), Ipv4Addr::new(192, 168, 1, 50), Ok(()));
    g.record_route_refusal(g.epoch(), a, RouteError::LeavesLan);
    g.advance_epoch();
    let s = g.status();
    assert_eq!(g.source_backoff(SRC), None);
    assert_eq!(
        g.address_paused(a),
        None,
        "the stop is lifted by an epoch advance"
    );
    assert_eq!(g.address_backoff(addr(5001)), None);
    assert_eq!(
        (
            s.source_backoffs,
            s.address_backoffs,
            s.reserve_hints,
            s.dial_hints
        ),
        (0, 0, 0, 0)
    );
    assert!(s.paused.is_empty());
    assert!(s.route_refusals.is_empty());
    assert!(!g.is_reserve_hinted(Ipv4Addr::new(192, 168, 1, 50)));
}

#[test]
fn reports_of_a_stale_epoch_change_nothing() {
    let (g, _clock) = guard();
    let old = g.epoch();
    g.advance_epoch();
    let a = addr(5000);
    g.on_responder_end(old, SRC, bare(HandshakeError::BadTag));
    g.on_responder_end(old, SRC, Ok(()));
    g.on_initiator_end(old, a, bare(HandshakeError::BadTag), false);
    g.on_initiator_end(old, a, ticketed(HandshakeError::BadTag), false);
    g.on_initiator_end(old, a, Ok(()), false);
    g.record_route_refusal(old, a, RouteError::LeavesLan);
    assert_eq!(g.source_backoff(SRC), None);
    assert!(!g.is_reserve_hinted(SRC));
    assert!(!g.is_reserve_hinted(*a.ip()));
    assert_eq!(g.address_paused(a), None);
    assert_eq!(g.address_backoff(a), None);
    assert_eq!(g.status().route_refusals, vec![]);
}

#[test]
fn a_stale_full_cpace_does_not_clear_a_current_backoff() {
    let (g, _clock) = guard();
    let old = g.epoch();
    g.advance_epoch();
    stall_once(&g);
    g.on_responder_end(old, SRC, Ok(()));
    g.on_initiator_end(old, SocketAddrV4::new(SRC, 5000), Ok(()), false);
    assert!(g.source_backoff(SRC).is_some());
}

// ---------- caps ----------

pub(super) fn ip_n(n: u32) -> Ipv4Addr {
    Ipv4Addr::from(0x0a00_0000 + n)
}

#[test]
fn a_full_source_table_never_drops_an_entry_in_backoff() {
    let (g, clock) = guard();
    // 128 sources stalled twice (2 s), 128 once (1 s).
    for n in 0..256 {
        let times = if n < 128 { 2 } else { 1 };
        for _ in 0..times {
            g.on_responder_end(g.epoch(), ip_n(n), bare(HandshakeError::BadTag));
        }
    }
    // Every entry is in backoff: a new source is not inserted; the others stay.
    g.on_responder_end(g.epoch(), ip_n(1000), bare(HandshakeError::BadTag));
    assert_eq!(
        g.source_backoff(ip_n(1000)),
        None,
        "no room: the budgets alone handle it"
    );
    assert!(
        (0..256).all(|n| g.source_backoff(ip_n(n)).is_some()),
        "nothing was dropped"
    );
    // The 1 s ones expire: a new source takes a free place, and the 128 still running stay.
    clock.advance(SEC);
    g.on_responder_end(g.epoch(), ip_n(1000), bare(HandshakeError::BadTag));
    assert!(g.source_backoff(ip_n(1000)).is_some());
    assert!(
        (0..128).all(|n| g.source_backoff(ip_n(n)).is_some()),
        "the running ones survive"
    );
}

#[test]
fn a_full_source_table_still_lets_a_full_cpace_clear_and_a_free_close_pass() {
    let (g, _clock) = guard();
    for n in 0..256 {
        g.on_responder_end(g.epoch(), ip_n(n), bare(HandshakeError::BadTag));
    }
    g.on_responder_end(g.epoch(), ip_n(3), Ok(()));
    assert_eq!(g.source_backoff(ip_n(3)), None);
    // That freed a place for a new source.
    g.on_responder_end(g.epoch(), ip_n(2000), bare(HandshakeError::BadTag));
    assert!(g.source_backoff(ip_n(2000)).is_some());
    // The table is full again; empty closes of a new IP get no entry, so no N3 count: five of them in a
    // row stay free (with an entry, the fifth would be a stall).
    for _ in 0..5 {
        g.on_responder_end(g.epoch(), ip_n(2001), empty_close());
    }
    assert_eq!(g.source_backoff(ip_n(2001)), None);
    assert_eq!(g.status().source_backoffs, 256);
}

#[test]
fn a_full_address_table_never_drops_an_entry_in_backoff() {
    let (g, clock) = guard();
    let a = |n: u16| addr(10_000 + n);
    // 128 addresses backed off twice (10 s), 128 once (5 s).
    for n in 0..256u16 {
        let times = if n < 128 { 2 } else { 1 };
        for _ in 0..times {
            g.on_initiator_end(g.epoch(), a(n), ticketed(HandshakeError::BadTag), false);
        }
    }
    g.on_initiator_end(g.epoch(), a(1000), ticketed(HandshakeError::BadTag), false);
    g.on_initiator_end(g.epoch(), a(1001), bare(HandshakeError::BadTag), false);
    assert_eq!(g.address_backoff(a(1000)), None);
    assert_eq!(
        g.address_paused(a(1001)),
        None,
        "a new address cannot be stopped in a full table"
    );
    assert!(
        (0..256).all(|n| g.address_backoff(a(n)).is_some()),
        "nothing was dropped"
    );
    clock.advance(5 * SEC);
    g.on_initiator_end(g.epoch(), a(1001), bare(HandshakeError::BadTag), false);
    assert!(g.address_paused(a(1001)).is_some());
    assert!(
        (0..128).all(|n| g.address_backoff(a(n)).is_some()),
        "the running ones survive"
    );
}

#[test]
fn a_stopped_address_counts_as_in_backoff_for_the_cap() {
    let (g, clock) = guard();
    let a = |n: u16| addr(20_000 + n);
    for n in 0..256 {
        g.on_initiator_end(g.epoch(), a(n), bare(HandshakeError::BadTag), false);
    }
    clock.advance(HOUR / 2);
    g.on_initiator_end(g.epoch(), a(1000), bare(HandshakeError::BadTag), false);
    assert_eq!(g.address_paused(a(1000)), None);
    assert_eq!(g.status().paused.len(), 256);
}

#[test]
fn a_full_backoff_table_leaves_tickets_alone() {
    let (g, _clock) = guard();
    g.set_own_instance([0x0F; 16]);
    for n in 0..256 {
        g.on_responder_end(g.epoch(), ip_n(n), bare(HandshakeError::BadTag));
    }
    g.install_ticket(noriba_messaging::handshake::PendingTicket {
        id: [1; 16],
        secret: zeroize::Zeroizing::new([7; 32]),
        peer: [2; 16],
        epoch: g.epoch(),
    });
    assert_eq!(
        g.offer_plan(&[2; 16]).len(),
        1,
        "a ticketed connection does not use these tables"
    );
}

#[test]
fn a_full_source_table_drops_expired_entries_before_one_with_a_running_n3_window() {
    let (g, clock) = guard();
    // 254 sources in backoff, B with an N3 window that has run out, A with 3 free closes now.
    for n in 0..254 {
        g.on_responder_end(g.epoch(), ip_n(n), bare(HandshakeError::BadTag));
    }
    let (a, b) = (ip_n(5000), ip_n(5001));
    g.on_responder_end(g.epoch(), b, empty_close());
    clock.advance(FREE_WINDOW + SEC); // B's window and the 1 s backoffs run out ...
    for n in 0..254 {
        g.on_responder_end(g.epoch(), ip_n(n), bare(HandshakeError::BadTag)); // ... and are renewed
    }
    for _ in 0..3 {
        g.on_responder_end(g.epoch(), a, empty_close());
    }
    // The table is full (254 + A + B). A new source takes B's place, not A's.
    g.on_responder_end(g.epoch(), ip_n(6000), bare(HandshakeError::BadTag));
    assert!(g.source_backoff(ip_n(6000)).is_some());
    // A kept its 3 closes: the 4th is free, the 5th is a stall.
    g.on_responder_end(g.epoch(), a, empty_close());
    assert_eq!(g.source_backoff(a), None);
    g.on_responder_end(g.epoch(), a, empty_close());
    assert!(g.source_backoff(a).is_some(), "A's N3 count was not reset");
}

#[test]
fn a_full_source_table_with_only_windows_left_drops_the_oldest_window() {
    let (g, clock) = guard();
    for n in 0..254 {
        g.on_responder_end(g.epoch(), ip_n(n), bare(HandshakeError::BadTag));
    }
    let (a, b) = (ip_n(5000), ip_n(5001));
    for _ in 0..3 {
        g.on_responder_end(g.epoch(), a, empty_close());
    }
    clock.advance(SEC / 2);
    for _ in 0..3 {
        g.on_responder_end(g.epoch(), b, empty_close());
    }
    // 254 + A + B fill the table; every entry is running. The oldest window (A) makes room.
    g.on_responder_end(g.epoch(), ip_n(6000), bare(HandshakeError::BadTag));
    assert!(g.source_backoff(ip_n(6000)).is_some());
    g.on_responder_end(g.epoch(), b, empty_close());
    assert_eq!(g.source_backoff(b), None);
    g.on_responder_end(g.epoch(), b, empty_close());
    assert!(g.source_backoff(b).is_some(), "B's window survived");
}

// ---------- the guard keeps working after a panic elsewhere ----------

#[test]
fn a_poisoned_lock_does_not_stop_the_backoff() {
    let (g, _clock) = guard();
    let g2 = g.clone();
    let _ = std::thread::spawn(move || {
        let _held = g2.lock();
        panic!("poison the guard");
    })
    .join();
    stall_once(&g);
    assert!(g.source_backoff(SRC).is_some());
}

#[test]
fn a_stall_backoff_is_told_from_a_refused_one() {
    let (g, clock) = guard();
    assert!(!g.source_backoff_is_stall(SRC), "no entry, no stall");
    g.on_responder_end(g.epoch(), SRC, bare(HandshakeError::Refused));
    assert!(g.source_backoff(SRC).is_some());
    assert!(
        !g.source_backoff_is_stall(SRC),
        "a refused connection is not a stall"
    );
    g.on_responder_end(g.epoch(), SRC, bare(HandshakeError::Abandoned));
    assert!(g.source_backoff_is_stall(SRC));
    clock.advance(10 * SEC);
    assert!(!g.source_backoff_is_stall(SRC), "over with the backoff");
    // A refusal after an old stall must not look like a stall again.
    g.on_responder_end(g.epoch(), SRC, bare(HandshakeError::Refused));
    assert!(g.source_backoff(SRC).is_some());
    assert!(!g.source_backoff_is_stall(SRC));
}
