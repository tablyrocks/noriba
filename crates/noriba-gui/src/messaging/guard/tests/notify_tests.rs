//! What is counted for the mismatch notice, when it is shown and what clears it (spec 5.7 "通知").

use super::backoff_tests::{HOUR, SEC, addr, bare, guard, ticketed};
use super::notify::{ABANDONED_NOTICE_COUNT, MismatchNotice, NOTICE_INTERVAL};
use super::*;
use noriba_messaging::handshake::HandshakeError;
use std::net::Ipv4Addr;

const SRC: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 7);
const OTHER: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 8);

fn verified(count: u32) -> Option<MismatchNotice> {
    Some(MismatchNotice::Verified { ip: SRC, count })
}

fn unverified(count: u32) -> Option<MismatchNotice> {
    Some(MismatchNotice::Unverified { ip: SRC, count })
}

// ---------- what is counted ----------

#[test]
fn one_bare_responder_bad_tag_is_a_verified_notice() {
    let (g, _) = guard();
    g.on_responder_end(0, SRC, bare(HandshakeError::BadTag));
    assert_eq!(g.take_notice(), verified(1));
}

#[test]
fn one_bare_initiator_bad_tag_is_a_verified_notice() {
    let (g, _) = guard();
    g.on_initiator_end(0, addr(7000), bare(HandshakeError::BadTag), false);
    assert_eq!(
        g.take_notice(),
        Some(MismatchNotice::Verified {
            ip: *addr(7000).ip(),
            count: 1
        })
    );
}

#[test]
fn a_ticketed_bad_tag_is_counted_on_both_sides() {
    let (g, _) = guard();
    g.on_responder_end(0, SRC, ticketed(HandshakeError::BadTag));
    assert_eq!(g.take_notice(), verified(1), "responder");
    let (g, _) = guard();
    g.on_initiator_end(0, addr(7000), ticketed(HandshakeError::BadTag), false);
    assert!(g.take_notice().is_some(), "initiator");
}

#[test]
fn an_hourly_retry_bad_tag_is_not_counted() {
    let (g, _) = guard();
    g.on_initiator_end(0, addr(7000), bare(HandshakeError::BadTag), true);
    assert_eq!(g.take_notice(), None);
    assert!(!g.has_notice());
}

#[test]
fn a_ticketed_abandoned_is_not_counted() {
    let (g, _) = guard();
    for _ in 0..5 {
        g.on_responder_end(0, SRC, ticketed(HandshakeError::Abandoned));
    }
    assert_eq!(g.take_notice(), None);
}

#[test]
fn an_initiator_abandoned_is_not_counted() {
    let (g, _) = guard();
    for _ in 0..5 {
        g.on_initiator_end(0, addr(7000), bare(HandshakeError::Abandoned), false);
    }
    assert_eq!(g.take_notice(), None);
}

#[test]
fn nothing_else_is_counted() {
    let (g, _) = guard();
    for error in [
        HandshakeError::Protocol,
        HandshakeError::Rejected,
        HandshakeError::Refused,
        HandshakeError::Io(std::io::ErrorKind::TimedOut),
    ] {
        for _ in 0..4 {
            g.on_responder_end(0, SRC, bare(error));
            g.on_initiator_end(0, addr(7000), bare(error), false);
            g.on_responder_end(0, SRC, ticketed(error));
            g.on_initiator_end(0, addr(7000), ticketed(error), false);
        }
    }
    g.on_responder_end(0, SRC, Ok(()));
    g.on_initiator_end(0, addr(7000), Ok(()), false);
    assert_eq!(g.take_notice(), None);
}

#[test]
fn a_stale_epoch_end_is_not_counted() {
    let (g, _) = guard();
    g.advance_epoch();
    g.on_responder_end(0, SRC, bare(HandshakeError::BadTag));
    assert_eq!(g.take_notice(), None);
}

// ---------- Abandoned needs three ----------

#[test]
fn two_abandoned_are_not_enough_and_three_are_unverified() {
    let (g, _) = guard();
    assert_eq!(ABANDONED_NOTICE_COUNT, 3);
    g.on_responder_end(0, SRC, bare(HandshakeError::Abandoned));
    g.on_responder_end(0, SRC, bare(HandshakeError::Abandoned));
    assert_eq!(g.take_notice(), None, "two");
    g.on_responder_end(0, OTHER, bare(HandshakeError::Abandoned));
    assert_eq!(
        g.take_notice(),
        unverified(3),
        "three; the first IP is named"
    );
}

#[test]
fn a_bad_tag_among_abandoned_makes_it_verified_and_counts_all() {
    let (g, _) = guard();
    g.on_responder_end(0, SRC, bare(HandshakeError::Abandoned));
    g.on_responder_end(0, OTHER, bare(HandshakeError::BadTag));
    assert_eq!(g.take_notice(), verified(2));
}

#[test]
fn abandoned_ends_far_apart_do_not_add_up() {
    let (g, clock) = guard();
    for _ in 0..3 {
        g.on_responder_end(0, SRC, bare(HandshakeError::Abandoned));
        clock.advance(NOTICE_INTERVAL + SEC);
    }
    assert_eq!(g.take_notice(), None, "one in each window");
}

// ---------- once per 30 minutes ----------

#[test]
fn taking_the_notice_empties_the_counts() {
    let (g, _) = guard();
    g.on_responder_end(0, SRC, bare(HandshakeError::BadTag));
    assert!(g.take_notice().is_some());
    assert_eq!(g.take_notice(), None);
    assert!(!g.has_notice());
}

#[test]
fn a_second_notice_waits_for_the_interval() {
    let (g, clock) = guard();
    g.on_responder_end(0, SRC, bare(HandshakeError::BadTag));
    assert!(g.take_notice().is_some());
    clock.advance(NOTICE_INTERVAL - SEC);
    g.on_responder_end(0, SRC, bare(HandshakeError::BadTag));
    assert!(!g.has_notice(), "inside 30 minutes");
    assert_eq!(g.take_notice(), None);
    assert_eq!(
        g.notice_ready_at(),
        Some(clock.now() + SEC),
        "counted, held back until the 30 minutes are over"
    );
    clock.advance(SEC);
    assert!(g.has_notice());
    assert_eq!(g.take_notice(), verified(1), "the held count is shown");
}

#[test]
fn the_interval_holds_across_rebuilt_hosts_that_share_the_guard() {
    let (g, clock) = guard();
    g.on_responder_end(0, SRC, bare(HandshakeError::BadTag));
    assert!(g.take_notice().is_some());
    // A rebuilt host gets a clone of the same guard.
    let rebuilt = g.clone();
    clock.advance(HOUR / 4);
    rebuilt.on_responder_end(0, SRC, bare(HandshakeError::BadTag));
    assert_eq!(rebuilt.take_notice(), None);
    assert_eq!(g.take_notice(), None);
}

#[test]
fn counts_survive_a_rebuilt_host_until_taken() {
    let (g, _) = guard();
    g.on_responder_end(0, SRC, bare(HandshakeError::Abandoned));
    g.on_responder_end(0, SRC, bare(HandshakeError::Abandoned));
    let rebuilt = g.clone();
    rebuilt.on_responder_end(0, SRC, bare(HandshakeError::Abandoned));
    assert_eq!(g.take_notice(), unverified(3));
}

// ---------- the epoch ----------

#[test]
fn an_epoch_bump_clears_the_counts() {
    let (g, _) = guard();
    g.on_responder_end(0, SRC, bare(HandshakeError::BadTag));
    g.on_responder_end(0, SRC, bare(HandshakeError::Abandoned));
    g.advance_epoch();
    assert!(!g.has_notice());
    assert_eq!(g.take_notice(), None);
    assert_eq!(g.notice_ready_at(), None);
    // New counts are the new epoch's.
    g.on_responder_end(1, SRC, bare(HandshakeError::BadTag));
    assert_eq!(g.take_notice(), verified(1));
}

#[test]
fn an_epoch_bump_keeps_the_interval() {
    let (g, clock) = guard();
    g.on_responder_end(0, SRC, bare(HandshakeError::BadTag));
    assert!(g.take_notice().is_some());
    g.advance_epoch();
    clock.advance(SEC);
    g.on_responder_end(1, SRC, bare(HandshakeError::BadTag));
    assert_eq!(g.take_notice(), None, "no spam from repeated epoch changes");
}

// ---------- the wake signal ----------

#[test]
fn an_end_reports_true_only_when_a_notice_becomes_ready() {
    let (g, _) = guard();
    let abandoned = || bare(HandshakeError::Abandoned);
    assert!(!g.on_responder_end(0, SRC, abandoned()));
    assert!(!g.on_responder_end(0, SRC, abandoned()));
    assert!(g.on_responder_end(0, SRC, abandoned()), "the third");
    assert!(
        !g.on_responder_end(0, SRC, abandoned()),
        "already ready: no second wake"
    );
    assert!(!g.on_responder_end(0, SRC, bare(HandshakeError::Protocol)));
    assert!(g.take_notice().is_some());
}

#[test]
fn a_notice_that_becomes_due_inside_the_interval_wakes_once_and_is_shown_after_it() {
    let (g, clock) = guard();
    assert!(g.on_responder_end(0, SRC, bare(HandshakeError::BadTag)));
    let taken_at = clock.now();
    assert!(g.take_notice().is_some());
    clock.advance(10 * SEC);
    assert!(
        g.on_responder_end(0, SRC, bare(HandshakeError::BadTag)),
        "the first qualifying end inside the 30 minutes wakes the UI"
    );
    assert!(!g.has_notice(), "held back");
    assert_eq!(g.notice_ready_at(), Some(taken_at + NOTICE_INTERVAL));
    assert!(
        !g.on_responder_end(0, SRC, bare(HandshakeError::BadTag)),
        "already qualifying: no second wake"
    );
    assert_eq!(g.take_notice(), None);
    clock.advance(NOTICE_INTERVAL);
    assert_eq!(g.take_notice(), verified(2), "the held count is shown");
}
