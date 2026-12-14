//! Tests of how the watcher dials a candidate (spec 5.2 offer plan, 5.7 sender side).

use super::fake::*;
use super::mirror_watch_dial::{DialEnd, classify_failure};
use super::*;
use crate::messaging::guard::{ProjectGuard, SystemClock};
use crate::messaging::watch_targets::WatchTargets;
use noriba_messaging::handshake::{HandshakeError, HandshakeFailure, Stage, TicketPolicy};
use std::net::{Ipv4Addr, SocketAddrV4};

use crate::messaging::link_outcomes::{LinkOutcome, OutcomeKind};

/// The recorded outcome of `addr`, once the watcher has recorded one.
fn outcome_of(r: &Rig, addr: SocketAddrV4) -> LinkOutcome {
    r.parts
        .outcomes
        .snapshot()
        .into_iter()
        .find(|(a, _)| *a == addr)
        .expect("an outcome")
        .1
}

// ---- 5.2 the offer plan ----

#[test]
fn four_tickets_newest_used_first_then_one_bare_inside_one_deadline() {
    let f = fake(PEER);
    let r = rig();
    let ids = give_tickets(&r.parts.guard, PEER, 4);
    // The second ticket was used, so it goes first; the rest newest first.
    r.parts.guard.mark_used(&ids[1], r.parts.guard.epoch());
    verified(&r.parts.guard, PEER, f.addr());
    let begun = Instant::now();
    wait_until(
        "the bare try that finally passes",
        Duration::from_secs(5),
        || has_hello_of(&r.inbox, PEER),
    );
    assert_eq!(
        f.offered(),
        vec![ids[1], ids[3], ids[2], ids[0]],
        "four offers, newest used first"
    );
    let conns = f.conns();
    assert_eq!(conns.len(), 5, "four tickets and one bare try: {conns:?}");
    assert!(
        conns[4].offered.is_none() && conns[4].ok,
        "the fifth is bare"
    );
    assert!(begun.elapsed() < Duration::from_secs(6));
}

#[test]
fn the_plan_is_fixed_before_dialing() {
    // The first connection stalls, and meanwhile every ticket leaves the guard: the planned copies still go out.
    let f = fake_with(PEER, Mode::Normal, Duration::from_millis(400), key());
    let r = rig();
    let ids = give_tickets(&r.parts.guard, PEER, 4);
    verified(&r.parts.guard, PEER, f.addr());
    wait_until("the first connection", Duration::from_secs(3), || {
        !f.conns().is_empty()
    });
    r.parts.guard.set_own_instance([0x99; 16]); // drops every ticket
    assert!(!r.parts.guard.has_tickets(&PEER));
    wait_until("the bare try", Duration::from_secs(5), || {
        has_hello_of(&r.inbox, PEER)
    });
    let mut offered = f.offered();
    offered.sort_unstable();
    let mut want = ids;
    want.sort_unstable();
    assert_eq!(offered, want, "all four planned copies were still offered");
}

#[test]
fn a_non_refusal_ending_stops_the_tickets_at_that_address_and_moves_on() {
    let dead = fake_with(PEER, Mode::CloseAtOnce, Duration::ZERO, key());
    let live = fake(PEER);
    let r = rig();
    give_tickets(&r.parts.guard, PEER, 4);
    // The dead address is the freshest claim, so it is tried first.
    verified(&r.parts.guard, PEER, live.addr());
    verified(&r.parts.guard, PEER, dead.addr());
    wait_until("the other address", Duration::from_secs(8), || {
        !live.conns().is_empty()
    });
    assert_eq!(
        dead.conns().len(),
        1,
        "an EOF is no refusal: no second ticket is tried there"
    );
}

#[test]
fn the_bare_fallback_without_expect_learns_a_restarted_peer() {
    let restarted: [u8; 16] = [0xC2; 16];
    let f = fake(restarted);
    let r = rig();
    give_tickets(&r.parts.guard, PEER, 2);
    verified(&r.parts.guard, PEER, f.addr());
    wait_until("the restarted peer's Hello", Duration::from_secs(5), || {
        has_hello_of(&r.inbox, restarted)
    });
    assert!(!has_hello_of(&r.inbox, PEER));
}

#[test]
fn the_bare_try_needs_a_lease() {
    let f = fake(PEER);
    let r = rig();
    give_tickets(&r.parts.guard, PEER, 4);
    verified(&r.parts.guard, PEER, f.addr());
    r.parts.guard.drain_send_budget();
    wait_until("four offers", Duration::from_secs(3), || {
        f.conns().len() >= 4
    });
    thread::sleep(Duration::from_millis(1500));
    let conns = f.conns();
    assert_eq!(
        conns.len(),
        4,
        "no bare connection without a lease: {conns:?}"
    );
    assert!(conns.iter().all(|c| c.offered.is_some() && !c.ok));
    let o = outcome_of(&r, f.addr());
    assert_eq!(o.kind, OutcomeKind::NoBudget, "the denied bare try");
    assert_eq!(o.verdict, None, "ticket refusals are no verdict");
    assert_eq!(o.failures_in_a_row, 1, "one reconnect counts once");
}

#[test]
fn the_bare_try_respects_an_attempt_stop() {
    let f = fake(PEER);
    let r = rig();
    give_tickets(&r.parts.guard, PEER, 4);
    verified(&r.parts.guard, PEER, f.addr());
    // A bare BadTag earlier stopped bare tries at this address (tickets are still offered).
    let epoch = r.parts.guard.epoch();
    r.parts.guard.on_initiator_end(
        epoch,
        f.addr(),
        Err(HandshakeFailure {
            error: HandshakeError::BadTag,
            ticketed: false,
            stage: Stage::AfterMsg1,
            tags_verified: false,
        }),
        false,
    );
    assert!(r.parts.guard.address_paused(f.addr()).is_some());
    wait_until("four offers", Duration::from_secs(3), || {
        f.conns().len() >= 4
    });
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(f.conns().len(), 4, "the stop holds back the bare try");
    let o = outcome_of(&r, f.addr());
    assert_eq!(o.kind, OutcomeKind::Paused, "the denied bare try");
    assert_eq!(o.verdict, None, "ticket refusals are no verdict");
    assert_eq!(o.failures_in_a_row, 1, "one reconnect counts once");
}

#[test]
fn a_dial_hint_does_not_lift_the_attempt_stop() {
    let g = ProjectGuard::new(Arc::new(SystemClock));
    g.set_own_instance(OWN);
    let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 4000);
    g.on_initiator_end(
        g.epoch(),
        addr,
        Err(HandshakeFailure {
            error: HandshakeError::BadTag,
            ticketed: false,
            stage: Stage::AfterMsg1,
            tags_verified: false,
        }),
        false,
    );
    assert!(g.address_paused(addr).is_some());
    // The peer itself announces this very address (inbound mirror IP + Hello.listen_port).
    g.add_dial_hint(g.epoch(), PEER, Ipv4Addr::LOCALHOST, 4000, &local_ifaces());
    assert_eq!(g.dial_hints(), vec![(PEER, addr)], "the hint is kept");
    assert!(
        g.address_paused(addr).is_some(),
        "an unverified claim never lifts the stop"
    );
    let mut targets = WatchTargets::new();
    targets.refresh(&[], &g, &[], &[]);
    let dials = targets.next_dials(Instant::now(), &g, 0);
    assert!(dials.is_empty(), "no bare dial at a stopped address");
    assert!(g.address_paused(addr).is_some());
}

fn local_ifaces() -> Vec<noriba_messaging::route::IfaceV4> {
    vec![noriba_messaging::route::IfaceV4 {
        ip: Ipv4Addr::new(127, 0, 0, 1),
        prefix: 8,
    }]
}

#[test]
fn a_bare_bad_tag_stops_the_address_and_is_settled_through_the_guard() {
    // The fake holds another passcode: the initiator's tag check fails (a bare BadTag).
    let f = fake_with(
        PEER,
        Mode::Normal,
        Duration::ZERO,
        MasterKey::derive("p", "other"),
    );
    let r = rig();
    r.see("odd", f.port);
    wait_until("the attempt stop", Duration::from_secs(5), || {
        r.parts.guard.address_paused(f.addr()).is_some()
    });
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(
        f.conns().len(),
        1,
        "no second bare try at a stopped address"
    );
    assert_eq!(r.parts.guard.budgets().0, 63, "the guess was spent");
}

#[test]
fn a_failed_handshake_records_a_bad_tag_for_that_address() {
    // The fake holds another passcode: the dial ends in a BadTag, which `DialEnd` folds into `Rejected`.
    let f = fake_with(
        PEER,
        Mode::Normal,
        Duration::ZERO,
        MasterKey::derive("p", "other"),
    );
    let r = rig();
    r.see("odd", f.port);
    wait_until("the recorded outcome", Duration::from_secs(5), || {
        !r.parts.outcomes.snapshot().is_empty()
    });
    let snap = r.parts.outcomes.snapshot();
    assert_eq!(snap.len(), 1);
    assert_eq!(snap[0].0, f.addr());
    assert_eq!(snap[0].1.kind, OutcomeKind::BadTag);
    assert_eq!(snap[0].1.failures_in_a_row, 1);
}

/// #375 Task 24: the project's Edit project list reads the outcome table, so a dial that changed it wakes the UI
/// after the write (a wake before it would repaint the old rows).
#[test]
fn a_dial_that_records_an_outcome_wakes_the_ui_after_the_write() {
    let f = fake_with(
        PEER,
        Mode::Normal,
        Duration::ZERO,
        MasterKey::derive("p", "other"),
    );
    let parts = HostParts::many_sessions();
    let outcomes = parts.outcomes.clone();
    let woke_after_write = Arc::new(AtomicBool::new(false));
    let flag = woke_after_write.clone();
    let wake: WakeFn = Arc::new(move || {
        if !outcomes.snapshot().is_empty() {
            flag.store(true, Ordering::SeqCst);
        }
    });
    let r = rig_with_wake(parts, WatchTimings::default(), wake);
    r.see("odd", f.port);
    wait_until("a wake after the outcome", Duration::from_secs(5), || {
        woke_after_write.load(Ordering::SeqCst)
    });
}

#[test]
fn a_proved_dial_records_proved() {
    let f = fake(PEER);
    let r = rig();
    r.see("ok", f.port);
    wait_until("the Hello", Duration::from_secs(5), || {
        has_hello_of(&r.inbox, PEER)
    });
    let snap = r.parts.outcomes.snapshot();
    assert_eq!(snap[0].0, f.addr());
    assert_eq!(snap[0].1.kind, OutcomeKind::Proved);
    assert_eq!(snap[0].1.failures_in_a_row, 0);
}

#[test]
fn refused_tickets_then_a_proved_bare_try_record_proved_with_no_failures() {
    // The fake has no ticket of ours to accept: four refusals, then the bare try passes.
    let f = fake(PEER);
    let r = rig();
    give_tickets(&r.parts.guard, PEER, 4);
    verified(&r.parts.guard, PEER, f.addr());
    wait_until("the Hello", Duration::from_secs(5), || {
        has_hello_of(&r.inbox, PEER)
    });
    let o = outcome_of(&r, f.addr());
    assert_eq!(o.kind, OutcomeKind::Proved);
    assert_eq!(o.verdict, Some(OutcomeKind::Proved));
    assert_eq!(o.failures_in_a_row, 0, "ticket refusals are never recorded");
}

// ---- how a failed dial is told apart ----

#[test]
fn a_silent_connect_and_an_unreachable_one_are_told_apart() {
    let io = |k| HandshakeFailure {
        error: HandshakeError::Io(k),
        ticketed: false,
        stage: Stage::AfterMsg1,
        tags_verified: false,
    };
    assert_eq!(classify_failure(&io(ErrorKind::TimedOut)), DialEnd::Silent);
    assert_eq!(
        classify_failure(&io(ErrorKind::WouldBlock)),
        DialEnd::Silent
    );
    assert_eq!(
        classify_failure(&io(ErrorKind::UnexpectedEof)),
        DialEnd::Unreachable
    );
    let proto = HandshakeFailure {
        error: HandshakeError::Protocol,
        ..io(ErrorKind::Other)
    };
    assert_eq!(classify_failure(&proto), DialEnd::Rejected);
}
#[test]
fn a_silent_address_waits_before_it_is_dialled_again() {
    // Connected, but no msg2 ever comes: the dial ends at its deadline and the address waits 5 s.
    let f = fake_with(PEER, Mode::Silent, Duration::ZERO, key());
    let r = rig_with(
        HostParts::many_sessions(),
        WatchTimings {
            connect_budget: Duration::from_millis(500),
            ..WatchTimings::default()
        },
    );
    r.see("quiet", f.port);
    wait_until("the first connection", Duration::from_secs(3), || {
        !f.conns().is_empty()
    });
    thread::sleep(Duration::from_millis(2500));
    assert_eq!(f.conns().len(), 1, "no second dial inside the silent wait");
    assert!(
        r.parts.guard.address_paused(f.addr()).is_none(),
        "no stop for silence"
    );
    assert_eq!(r.parts.guard.budgets().0, 64, "the lease came back");
}

#[test]
fn a_silent_ticketed_address_ends_the_plan_at_the_deadline() {
    // Spec section 6: a silent address holds the one shared deadline, so the next ticket and the bare try
    // are never reached there: one connection, and no stop.
    let f = fake_with(PEER, Mode::Silent, Duration::ZERO, key());
    let r = rig_with(
        HostParts::many_sessions(),
        WatchTimings {
            connect_budget: Duration::from_millis(500),
            ..WatchTimings::default()
        },
    );
    let ids = give_tickets(&r.parts.guard, PEER, 3);
    assert_eq!(ids.len(), 3);
    verified(&r.parts.guard, PEER, f.addr());
    r.see("quiet", f.port);
    wait_until("the first connection", Duration::from_secs(3), || {
        !f.conns().is_empty()
    });
    thread::sleep(Duration::from_millis(2500));
    assert_eq!(f.conns().len(), 1, "{:?}", f.conns());
    assert!(r.parts.guard.address_paused(f.addr()).is_none());
}

/// Spec 5.7 and 5.7's N5: a dial works under the epoch of its host, not under whatever the project's epoch is when a
/// result arrives. A dial that started before the credential changed and ends after it records nothing in the new
/// epoch: no verified listener, no dial hint, no ticket.
#[test]
fn a_dial_that_ends_after_the_epoch_moved_on_records_nothing_in_the_new_epoch() {
    let f = fake_with(PEER, Mode::Normal, Duration::from_millis(600), key());
    // The peer sends no list until the test lets it: the list (the moment a session records its listener and its
    // liveness) can only come after the epoch moved on.
    f.list_gate
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let r = rig();
    // A candidate from the mDNS table: a bare try, whose send lease is taken before the epoch moves on.
    r.see("other-pc", f.addr().port());
    wait_until("the dial is in flight", Duration::from_secs(3), || {
        !f.conns().is_empty()
    });
    // The credential changes while the peer is still answering: the epoch ends, the old host's dial runs on.
    r.parts.guard.advance_epoch();
    assert!(r.parts.guard.is_stale());
    wait_until(
        "the old epoch's session to be established",
        Duration::from_secs(8),
        || has_hello_of(&r.inbox, PEER),
    );
    f.list_gate.store(true, std::sync::atomic::Ordering::SeqCst);
    // A positive signal that the list was processed before the absences are asserted.
    wait_until(
        "the peer's list to be processed",
        Duration::from_secs(8),
        || {
            lock(&r.inbox)
                .events
                .iter()
                .any(|e| matches!(e, InboxEvent::Terminals { .. }))
        },
    );
    let g = &r.parts.guard;
    assert!(
        g.verified_listeners().is_empty(),
        "no listener under the new epoch"
    );
    assert!(
        g.dial_hints().is_empty(),
        "no dial hint under the new epoch"
    );
    assert!(!g.has_tickets(&PEER), "no ticket under the new epoch");
    assert!(
        !g.mirror_alive_ip(std::net::Ipv4Addr::LOCALHOST),
        "a session of the old epoch is not alive in the new one"
    );
}

// ---- #375: lookup answers ----

#[test]
fn a_proved_dial_records_the_instance_for_the_name_and_a_session_end_queues_the_address() {
    let f = fake(PEER);
    let parts = HostParts::many_sessions();
    parts
        .named
        .set_answers(TEST_TAG, vec![(f.addr(), "pc.example.ts.net".to_owned())]);
    let hub = parts.named.clone();
    let r = rig_with(parts, WatchTimings::default());
    wait_until("the proved instance", Duration::from_secs(8), || {
        hub.proved()
            .get("pc.example.ts.net")
            .is_some_and(|set| set.contains(&PEER))
    });
    assert!(hub.take_lost().is_empty(), "the session is still up");
    // Dropping the rig stops the watcher; the session ends and its roster queues the address.
    drop(r);
    let lost = std::cell::RefCell::new(Vec::new());
    wait_until("the lost address", Duration::from_secs(5), || {
        lost.borrow_mut().extend(hub.take_lost());
        lost.borrow().contains(&f.addr())
    });
}
