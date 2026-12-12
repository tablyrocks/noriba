//! Tests of one destination's send: the offer sequence, the registry, the settlement (spec 5.2, 5.4, 5.7).

use std::net::SocketAddrV4;
use std::sync::Arc;
use std::time::Duration;

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::handshake::{
    HandshakeError, HandshakeFailure, InstanceId, Stage, TicketPolicy,
};
use noriba_messaging::net::{NotSentReason, SendOutcome};
use noriba_messaging::route::RouteError;

use super::fake::*;
use super::{Destination, SendKit, send_to};
use crate::messaging::guard::{FakeClock, ProjectGuard};

/// The deadline of a `send` and the longest a test waits for a condition. A wait ends as soon as its condition
/// holds, so a long one costs nothing on a quiet machine and keeps a loaded one (Argon2id derivations, hundreds of
/// test threads) from failing a handshake or a wait that only needed longer.
const WAIT: Duration = Duration::from_secs(30);

fn send(kit: &SendKit, dest: &Destination, content: &str) -> SendOutcome {
    send_to(dest, &kit.env(&key(), OWN, 1), &payload(content), WAIT)
}

fn bare_bad_tag(guard: &ProjectGuard, addr: SocketAddrV4) {
    let f = HandshakeFailure {
        error: HandshakeError::BadTag,
        ticketed: false,
        stage: Stage::AfterMsg1,
        tags_verified: false,
    };
    guard.on_initiator_end(guard.epoch(), addr, Err(f), false);
    assert!(guard.address_paused(addr).is_some(), "the stop is set");
}

fn other_passcode() -> MasterKey {
    static KEY: std::sync::OnceLock<MasterKey> = std::sync::OnceLock::new();
    KEY.get_or_init(|| MasterKey::derive("p", "another passcode"))
        .clone()
}

// ---- 5.2 the offer sequence ----

#[test]
fn the_offer_sequence_is_newest_used_first_then_newest_first_four_at_most_then_one_bare() {
    let peer = fake(PEER);
    let k = kit();
    // Five tickets of the peer; the peer holds none of them, so each offer is refused.
    give_tickets(k.guard(), PEER, &[1, 2, 3, 4, 5]);
    k.guard().mark_used(&[2; 16], k.guard().epoch());
    let outcome = send(&k, &peer.dest(true), "hello");
    assert_eq!(outcome, SendOutcome::Written);
    assert_eq!(
        peer.offered(),
        vec![[2; 16], [5; 16], [4; 16], [3; 16]],
        "the used one first, then newest first, four at most"
    );
    // The peer marks a connection `ok` on its own thread, a moment after the sender has its answer.
    wait_until("the bare try is recorded", Duration::from_secs(5), || {
        peer.conns().get(4).is_some_and(|c| c.ok)
    });
    let conns = peer.conns();
    assert_eq!(conns.len(), 5, "four tickets and one bare try: {conns:?}");
    assert!(
        conns[4].offered.is_none() && conns[4].ok,
        "the fifth is the bare try"
    );
    wait_until("the body", WAIT, || peer.bodies().len() == 1);
    assert_eq!(peer.bodies()[0].content, "hello");
}

#[test]
fn every_refusal_is_followed_by_a_fresh_connection() {
    let peer = fake(PEER);
    let k = kit();
    give_tickets(k.guard(), PEER, &[1, 2]);
    assert_eq!(send(&k, &peer.dest(true), "x"), SendOutcome::Written);
    let conns = peer.conns();
    assert_eq!(conns.len(), 3, "two refused tickets and a bare try");
    assert!(
        conns[0].offered.is_some() && !conns[0].ok && conns[1].offered.is_some() && !conns[1].ok,
        "each refused offer ended on its own connection: {conns:?}"
    );
}

#[test]
fn an_accepted_ticket_needs_no_bare_try_and_no_budget() {
    let peer = fake(PEER);
    let k = kit();
    give_tickets(k.guard(), PEER, &[1, 2]);
    give_tickets(&peer.guard, OWN, &[2]);
    let before = k.guard().budgets().0;
    assert_eq!(send(&k, &peer.dest(true), "x"), SendOutcome::Written);
    assert_eq!(
        peer.offered(),
        vec![[2; 16]],
        "the newest ticket is offered first"
    );
    assert_eq!(
        peer.conns().len(),
        1,
        "it was accepted: no second connection"
    );
    assert_eq!(k.guard().budgets().0, before, "no send budget is used");
}

#[test]
fn the_bare_try_keeps_expect_so_a_restarted_peer_is_not_taken_for_the_row() {
    // The row says PEER; the process at that address is another instance.
    let other: InstanceId = [0xC2; 16];
    let peer = fake(other);
    let k = kit();
    let mut d = peer.dest(true);
    d.instance = PEER;
    assert_eq!(
        send(&k, &d, "x"),
        SendOutcome::NotSent(NotSentReason::Handshake(HandshakeError::WrongPeer))
    );
    assert!(peer.bodies().is_empty(), "no body went to the wrong peer");
}

#[test]
fn the_ticketed_offer_expects_the_rows_instance_too() {
    let other: InstanceId = [0xC2; 16];
    let peer = fake(other);
    let k = kit();
    give_tickets(k.guard(), PEER, &[1]);
    give_tickets(&peer.guard, OWN, &[1]);
    let mut d = peer.dest(true);
    d.instance = PEER;
    let outcome = send(&k, &d, "x");
    assert_eq!(
        outcome,
        SendOutcome::NotSent(NotSentReason::Handshake(HandshakeError::WrongPeer))
    );
    assert_eq!(
        peer.conns().len(),
        1,
        "the one ticketed offer, no bare try after it"
    );
    assert!(peer.bodies().is_empty());
}

#[test]
fn an_empty_budget_makes_no_bare_connection_and_answers_no_budget() {
    let peer = fake(PEER);
    let k = kit();
    give_tickets(k.guard(), PEER, &[1, 2]);
    k.guard().drain_send_budget();
    assert_eq!(
        send(&k, &peer.dest(true), "x"),
        SendOutcome::NotSent(NotSentReason::NoBudget)
    );
    assert_eq!(
        peer.conns().len(),
        2,
        "only the two ticketed offers were dialled"
    );
}

#[test]
fn no_ticket_and_no_budget_dials_nothing() {
    let peer = fake(PEER);
    let k = kit();
    k.guard().drain_send_budget();
    assert_eq!(
        send(&k, &peer.dest(true), "x"),
        SendOutcome::NotSent(NotSentReason::NoBudget)
    );
    assert!(peer.conns().is_empty());
}

#[test]
fn the_first_non_refusal_end_stops_the_tickets_at_that_address() {
    let peer = fake_peer(PEER, Mode::CloseAtOnce, key(), Duration::ZERO);
    let k = kit();
    give_tickets(k.guard(), PEER, &[1, 2, 3, 4]);
    let before = k.guard().budgets().0;
    let outcome = send(&k, &peer.dest(true), "x");
    assert!(matches!(outcome, SendOutcome::NotSent(_)), "{outcome:?}");
    assert_eq!(peer.conns().len(), 1, "an EOF is no refusal");
    assert_eq!(k.guard().budgets().0, before, "and no bare try follows");
}

#[test]
fn refusals_are_not_remembered_by_the_next_send() {
    let peer = fake(PEER);
    let k = kit();
    give_tickets(k.guard(), PEER, &[1, 2]);
    assert_eq!(send(&k, &peer.dest(true), "one"), SendOutcome::Written);
    assert_eq!(send(&k, &peer.dest(true), "two"), SendOutcome::Written);
    assert_eq!(
        peer.offered(),
        vec![[2; 16], [1; 16], [2; 16], [1; 16]],
        "the second send offers the same tickets again"
    );
    wait_until("both bodies", WAIT, || peer.bodies().len() == 2);
}

// ---- 5.7 the attempt stop and the shared hourly retry ----

#[test]
fn a_live_directory_entry_ignores_the_attempt_stop() {
    let peer = fake(PEER);
    let k = kit();
    bare_bad_tag(k.guard(), peer.addr());
    assert_eq!(send(&k, &peer.dest(true), "x"), SendOutcome::Written);
    assert_eq!(peer.conns().len(), 1);
}

#[test]
fn a_stale_entry_respects_the_attempt_stop_but_still_offers_tickets() {
    let peer = fake(PEER);
    let k = kit();
    bare_bad_tag(k.guard(), peer.addr());
    let before = k.guard().budgets().0;
    assert_eq!(
        send(&k, &peer.dest(false), "x"),
        SendOutcome::NotSent(NotSentReason::Paused)
    );
    assert!(peer.conns().is_empty(), "no bare dial at a stopped address");
    assert_eq!(k.guard().budgets().0, before, "the lease came back");
    // A ticket the peer accepts still goes out at the stopped address.
    give_tickets(k.guard(), PEER, &[1]);
    give_tickets(&peer.guard, OWN, &[1]);
    assert_eq!(send(&k, &peer.dest(false), "y"), SendOutcome::Written);
    assert_eq!(peer.offered(), vec![[1; 16]]);
}

#[test]
fn the_hourly_retry_is_shared_so_there_is_never_a_second_concurrent_one() {
    let clock = Arc::new(FakeClock::new());
    let peer = fake(PEER);
    let k = kit_on(clock.clone());
    bare_bad_tag(k.guard(), peer.addr());
    clock.advance(Duration::from_secs(3601));
    // The watcher took the one right of this hour.
    assert!(k.guard().take_hourly_retry(peer.addr()));
    assert_eq!(
        send(&k, &peer.dest(false), "x"),
        SendOutcome::NotSent(NotSentReason::Paused)
    );
    assert!(peer.conns().is_empty(), "the send did not retry as well");
}

#[test]
fn a_send_that_takes_the_hourly_retry_leaves_none_for_the_watcher() {
    let clock = Arc::new(FakeClock::new());
    let peer = fake(PEER);
    let k = kit_on(clock.clone());
    bare_bad_tag(k.guard(), peer.addr());
    clock.advance(Duration::from_secs(3601));
    assert_eq!(send(&k, &peer.dest(false), "x"), SendOutcome::Written);
    assert!(
        !k.guard().take_hourly_retry(peer.addr()),
        "the right was used by the send"
    );
}

#[test]
fn the_bad_tag_of_an_hourly_retry_is_marked_as_such() {
    let clock = Arc::new(FakeClock::new());
    let peer = fake_peer(PEER, Mode::Normal, other_passcode(), Duration::ZERO);
    let k = kit_on(clock.clone());
    bare_bad_tag(k.guard(), peer.addr());
    clock.advance(Duration::from_secs(3601));
    assert_eq!(
        send(&k, &peer.dest(false), "x"),
        SendOutcome::NotSent(NotSentReason::Handshake(HandshakeError::BadTag))
    );
    assert_eq!(k.guard().status().hourly_retry_bad_tags, 1);
}

// ---- 5.4 the route check ----

#[test]
fn a_route_refusal_reaches_record_route_refusal_and_opens_no_connection() {
    let peer = fake(PEER);
    let guard = ProjectGuard::new(Arc::new(crate::messaging::guard::SystemClock));
    guard.set_own_instance(OWN);
    let k = SendKit::with_net(guard, Arc::new(LeakyNet));
    assert_eq!(
        send(&k, &peer.dest(true), "x"),
        SendOutcome::NotSent(NotSentReason::Route(RouteError::LeavesLan))
    );
    assert_eq!(
        k.guard().status().route_refusals,
        vec![(peer.addr(), RouteError::LeavesLan)]
    );
    assert!(peer.conns().is_empty());
}

// ---- 5.7 the registry ----

#[test]
fn a_cutover_between_the_handshake_and_the_body_gives_not_sent_and_writes_no_body() {
    let peer = fake(PEER);
    let k = kit();
    let registry = k.registry().clone();
    let k = k.after_handshake(move || registry.cutover());
    let outcome = send(&k, &peer.dest(true), "x");
    assert_eq!(outcome, SendOutcome::NotSent(NotSentReason::Cutover));
    std::thread::sleep(Duration::from_millis(300));
    assert!(peer.bodies().is_empty(), "no body was written");
}

#[test]
fn a_registry_cut_over_before_the_dial_gives_not_sent_and_no_body() {
    let peer = fake(PEER);
    let k = kit();
    k.registry().cutover();
    let outcome = send(&k, &peer.dest(true), "x");
    assert_eq!(outcome, SendOutcome::NotSent(NotSentReason::Cutover));
    assert!(peer.bodies().is_empty());
}

#[test]
fn a_stream_registers_before_its_first_io_and_is_released_after_the_send() {
    // A bare listener sees the first byte of the handshake without consuming it and reads the registry then:
    // registering after `initiate` would show 0 here (the sender is still waiting for msg2).
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = match listener.local_addr().unwrap() {
        std::net::SocketAddr::V4(a) => a,
        other => panic!("{other}"),
    };
    let k = kit();
    let registry = k.registry().clone();
    let at_first_byte = Arc::new(std::sync::atomic::AtomicUsize::new(usize::MAX));
    let out = at_first_byte.clone();
    let reader = std::thread::spawn(move || {
        if let Ok((s, _)) = listener.accept() {
            let mut b = [0u8; 1];
            let _ = s.peek(&mut b);
            out.store(registry.registered(), std::sync::atomic::Ordering::SeqCst);
        }
    });
    let outcome = send(&k, &Destination::at(addr, PEER), "x");
    reader.join().unwrap();
    assert!(matches!(outcome, SendOutcome::NotSent(_)), "{outcome:?}");
    assert_eq!(
        at_first_byte.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "registered before the first byte left"
    );
    assert_eq!(k.registry().registered(), 0, "the registration is dropped");
    // And a send that completes releases it too.
    let peer = fake(PEER);
    assert_eq!(send(&k, &peer.dest(true), "x"), SendOutcome::Written);
    assert_eq!(k.registry().registered(), 0, "the registration is dropped");
}

// ---- 5 Task 5: the frame cap ----

#[test]
fn an_oversized_message_is_a_local_not_sent_before_any_connection() {
    let peer = fake(PEER);
    let k = kit();
    give_tickets(k.guard(), PEER, &[1]);
    let before = k.guard().budgets().0;
    let big = "x".repeat(300 * 1024);
    assert_eq!(
        send(&k, &peer.dest(true), &big),
        SendOutcome::NotSent(NotSentReason::TooLarge)
    );
    assert!(
        peer.conns().is_empty(),
        "no connection for a message that cannot fit"
    );
    assert_eq!(k.guard().budgets().0, before);
}

// ---- 5.7 the settlement ----

#[test]
fn a_full_cpace_lifts_the_stops_on_the_peers_verified_listeners() {
    let peer = fake(PEER);
    let k = kit();
    // The peer has another address we verified earlier, and a forger there stopped it afterwards.
    let elsewhere: SocketAddrV4 = "127.0.0.1:9".parse().unwrap();
    give_tickets(k.guard(), PEER, &[1]);
    k.guard()
        .record_verified_listener(k.guard().epoch(), PEER, elsewhere);
    bare_bad_tag(k.guard(), elsewhere);
    assert_eq!(send(&k, &peer.dest(true), "x"), SendOutcome::Written);
    assert!(
        k.guard().address_paused(elsewhere).is_none(),
        "a full CPace with the peer lifted the stop on its verified listener"
    );
}

#[test]
fn a_message_connection_installs_no_ticket_and_records_no_verified_listener() {
    // No ticket: spec 5.2 "作るのはミラーの接続だけ". No hint and no verified listener: spec 5.4 (~296)
    // "メッセージの接続 (hello がない) からは覚えない". Only a mirror session (Hello and first list) makes them.
    let peer = fake(PEER);
    let k = kit();
    let tickets = k.guard().ticket_ids();
    assert_eq!(send(&k, &peer.dest(true), "x"), SendOutcome::Written);
    assert_eq!(k.guard().ticket_ids(), tickets);
    assert!(k.guard().verified_listeners().is_empty());
    assert!(k.guard().dial_hints().is_empty());
}

#[test]
fn the_settlement_uses_the_epoch_captured_when_the_dial_started() {
    // A bare BadTag ends the send; the epoch advanced while the peer was still answering, so the settled end is
    // a stale one and sets no stop.
    let peer = fake_peer(
        PEER,
        Mode::Normal,
        other_passcode(),
        Duration::from_millis(1500),
    );
    let k = kit();
    let guard = k.guard().clone();
    let connections = peer.connection_count();
    // The epoch advances once the dial is in flight (the peer has accepted it and is still stalling).
    let advancer = std::thread::spawn(move || {
        wait_until("the dial", WAIT, || connections() == 1);
        guard.advance_epoch();
    });
    let outcome = send(&k, &peer.dest(true), "x");
    advancer.join().unwrap();
    assert_eq!(
        outcome,
        SendOutcome::NotSent(NotSentReason::Handshake(HandshakeError::BadTag))
    );
    assert!(
        k.guard().address_paused(peer.addr()).is_none(),
        "an end of an older epoch changes nothing"
    );
    // The same end in the current epoch does stop the address.
    let peer = fake_peer(PEER, Mode::Normal, other_passcode(), Duration::ZERO);
    let k = kit();
    assert_eq!(
        send(&k, &peer.dest(false), "x"),
        SendOutcome::NotSent(NotSentReason::Handshake(HandshakeError::BadTag))
    );
    assert!(k.guard().address_paused(peer.addr()).is_some());
}

/// #357 M4: the step deadline ran out between the handshake and the body. Nothing was written, so the outcome is
/// `NotSent` (the send goes on to its next candidate), not `Unknown` (which would stop it).
#[test]
fn a_deadline_that_ran_out_after_the_handshake_gives_not_sent_and_writes_no_body() {
    let peer = fake(PEER);
    // The hook sleeps the whole deadline, so the deadline has run out after the handshake however long the
    // handshake took; the deadline is long enough for a handshake on a loaded machine.
    let deadline = Duration::from_secs(4);
    let k = kit().after_handshake(move || std::thread::sleep(deadline));
    let outcome = send_to(
        &peer.dest(true),
        &k.env(&key(), OWN, 1),
        &payload("x"),
        deadline,
    );
    assert_eq!(outcome, SendOutcome::NotSent(NotSentReason::Connect));
    std::thread::sleep(Duration::from_millis(300));
    assert!(peer.bodies().is_empty(), "no body was written");
}
