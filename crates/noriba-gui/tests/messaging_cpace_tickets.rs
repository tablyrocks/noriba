//! Tickets, forged refusals and long mirrors, end to end (#357, spec 5.2 / 5.7, section 4 items 4 / 6 / 8 / 9).
//!
//! A mirror connection leaves a ticket on both sides; a reconnect or a `msg send` offers it and then needs no
//! guess of either budget. A type 0x03 refusal is not authenticated, so a peer on the path or a squatter on a
//! peer's old address can forge one: it may only move one attempt on to the next ticket, never settle a guess,
//! pause an address or cost a ticket. Several `MessagingHost`s of one process (a guard, directory and
//! loopback-only `NetView` of their own each), `FakeClock` for the 24 h cases, raw peers for what a host cannot
//! be made to do. Ephemeral ports (loopback; the flood test also uses another IP of this PC), every helper
//! listener and thread of a test stopped and joined when it drops (a host's own threads end on its cleanup
//! thread). The "empty budgets" cases prove a ticket was used by the fact that the connection came at all: a
//! bare try needs a guess.

#[path = "messaging_cpace_tickets/harness.rs"]
mod harness;
mod messaging_cpace_common;
#[path = "messaging_cpace_common/mirror.rs"]
mod mirror;
#[path = "messaging_cpace_common/second_ip.rs"]
mod second_ip;
#[path = "messaging_cpace_common/settle.rs"]
mod settle;

use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

use harness::*;
use messaging_cpace_common::*;
use noriba_gui::messaging::admission::AdmissionLimits;
use noriba_gui::messaging::guard::FakeClock;
use noriba_messaging::net::{NotSentReason, SendOutcome};
use second_ip::{connect_from, other_local_ip};
use settle::*;

/// Cuts `a`'s connections `times` times, each time waiting until the mirror of each direction has come back and
/// made its ticket on both sides (so each side ends with up to 4 tickets of the other).
fn grow_tickets(
    a: &noriba_gui::messaging::MessagingHost,
    b: &noriba_gui::messaging::MessagingHost,
    times: usize,
) {
    for _ in 0..times {
        // The pair is settled (`mirror_up` / the previous round), so the baselines are complete.
        let (before_a, before_b) = (tickets(a), tickets(b));
        let expected = tickets_after_cut(before_a.len());
        cut(a);
        // Each direction's mirror comes back and makes one ticket on each side.
        wait_for_new_tickets("A to make its tickets again", a, &before_a, 2);
        wait_for_new_tickets("B to make its tickets again", b, &before_b, 2);
        wait_mirrors(a, b, &before_a, &before_b, expected);
    }
}

#[test]
fn two_forged_refusals_inside_one_send_then_the_next_send_is_ticketed() {
    let (b, id) = receiver("worker");
    let a = host();
    mirror_up(&a, &b, &id);
    grow_tickets(&a, &b, 3);
    assert!(
        tickets(&a).len() >= 3,
        "A holds at least three tickets of B"
    );
    a.guard().drain_send_budget();
    let held = tickets(&a);
    let (a_before, b_before) = (a.guard().budget_counts(), b.guard().budget_counts());
    let backoffs_before = a.guard().status().address_backoffs;
    assert_eq!(a_before.0, (0, 0), "A's send budget is empty");

    // The first two connections of the send are answered with a forged refusal; the third reaches b's tables.
    let forger = Forger::start(&b, Forge::First(2));
    let dest = destination(&b, forger.addr(), &id);
    assert_eq!(send(&a, &dest, "first"), SendOutcome::Written);
    let served = forger.next_served();
    assert!(
        served.ticketed && served.body,
        "the third offer was b's own, a ticket"
    );
    wait_until(
        "both forged refusals to be counted",
        Duration::from_secs(10),
        || forger.forged() == 2,
    );
    assert_eq!(
        a.guard().status().address_backoffs,
        backoffs_before,
        "a refusal leaves no address backoff"
    );
    assert_eq!(tickets(&a), held, "a refusal costs A no ticket");
    assert_eq!(
        a.guard().budget_counts(),
        a_before,
        "no guess of A was used or held"
    );
    assert_eq!(
        b.guard().budget_counts(),
        b_before,
        "no guess of B was used or held"
    );
    assert!(!paused(&a, forger.addr()), "a refusal pauses no address");

    // The next send is ticketed again (the empty budget leaves no other way in) and makes one connection: no
    // refused or extra attempt came before the ticketed one.
    let accepted_before = forger.accepted();
    assert_eq!(send(&a, &dest, "second"), SendOutcome::Written);
    let served = forger.next_served();
    assert!(served.ticketed && served.body);
    assert_eq!(forger.accepted(), accepted_before + 1, "one connection");
    assert_eq!(forger.forged(), 2, "nothing more was forged");
    assert_eq!(a.guard().budget_counts(), a_before);
    assert!(!paused(&a, forger.addr()));
}

#[test]
fn a_squatter_refusing_forever_on_bs_old_address_does_not_stop_a_from_reaching_b_ticketed() {
    let (b, id) = receiver("worker");
    let a = host();
    mirror_up(&a, &b, &id);
    grow_tickets(&a, &b, 2);
    a.guard().drain_send_budget();
    let held = tickets(&a);
    let offers = held.len().min(4);
    let (a_before, b_before) = (a.guard().budget_counts(), b.guard().budget_counts());
    let backoffs_before = a.guard().status().address_backoffs;

    let squatter = Forger::start(&b, Forge::All);
    let outcome = send(
        &a,
        &destination(&b, squatter.addr(), &id),
        "to the squatter",
    );
    // Every ticket was refused and the bare try had no guess to take: no connection was left to make.
    assert_eq!(outcome, SendOutcome::NotSent(NotSentReason::NoBudget));
    wait_until(
        "the squatter to have refused every offer",
        Duration::from_secs(10),
        || squatter.forged() == offers,
    );
    assert_eq!(tickets(&a), held, "forged refusals cost A no ticket");
    assert_eq!(
        a.guard().budget_counts(),
        a_before,
        "no guess of A was used or held"
    );
    assert_eq!(b.guard().budget_counts(), b_before);
    assert!(!paused(&a, squatter.addr()), "a refusal pauses no address");
    assert_eq!(
        a.guard().status().address_backoffs,
        backoffs_before,
        "refusals that never ended in a session leave no address backoff"
    );

    // B's current address: still ticketed, with the budget still empty.
    let outcome = send(
        &a,
        &destination(&b, loopback(b.listener_port()), &id),
        "to b",
    );
    assert_eq!(outcome, SendOutcome::Written);
    assert_eq!(
        incoming(&b, Duration::from_secs(3)),
        vec!["to b".to_string()]
    );
    assert_eq!(a.guard().budget_counts(), a_before);
    assert_eq!(b.guard().budget_counts(), b_before);
}

#[test]
fn simultaneous_reconnects_both_ways_then_empty_budgets_still_reconnect_with_tickets() {
    let (a_host, id_a) = receiver("worker");
    let (b_host, id_b) = receiver("worker");
    let (a, b) = (&a_host, &b_host);
    mirror_pair(a, b, &id_a, &id_b);

    // Cutting A's connections ends both mirrors at once, so A→B and B→A are dialled again at the same time.
    for round in 0..2 {
        if round == 1 {
            empty_budgets(a);
            empty_budgets(b);
        }
        let (before_a, before_b) = (tickets(a), tickets(b));
        let expected = tickets_after_cut(before_a.len());
        cut(a);
        // Each direction makes one ticket on each side.
        wait_for_new_tickets("A to hold both new tickets", a, &before_a, 2);
        wait_for_new_tickets("B to hold both new tickets", b, &before_b, 2);
        wait_mirrors(a, b, &before_a, &before_b, expected);
    }
    // The second round ran with every budget empty: only tickets can have brought the mirrors back.
    assert_eq!(a.guard().budgets(), (0, 0));
    assert_eq!(b.guard().budgets(), (0, 0));
    assert_eq!(
        a.guard().budget_counts(),
        ((0, 0), (0, 0)),
        "nothing is held"
    );
    assert_eq!(
        b.guard().budget_counts(),
        ((0, 0), (0, 0)),
        "nothing is held"
    );

    // A message goes the same way, on a ticket.
    let outcome = send(
        a,
        &destination(b, loopback(b.listener_port()), &id_b),
        "after",
    );
    assert_eq!(outcome, SendOutcome::Written);
    assert_eq!(
        incoming(b, Duration::from_secs(3)),
        vec!["after".to_string()]
    );
}

#[test]
fn twenty_ticketed_sends_in_a_row_see_no_refusal() {
    let (b, id) = receiver("worker");
    let a = host();
    mirror_up(&a, &b, &id);
    empty_budgets(&a);
    empty_budgets(&b);
    let held = tickets(&a);
    assert_eq!(held.len(), 2, "a mirror each way, a ticket each");
    let used = |h: &noriba_gui::messaging::MessagingHost| {
        held.iter()
            .filter(|t| h.guard().ticket_used(t) == Some(true))
            .count()
    };
    let first: Vec<u64> = held
        .iter()
        .map(|t| a.guard().send_counter(t).expect("the ticket's counter"))
        .collect();
    let dest = destination(&b, loopback(b.listener_port()), &id);
    for n in 0..20 {
        let text = format!("message {n}");
        assert_eq!(send(&a, &dest, &text), SendOutcome::Written, "send {n}");
        assert_eq!(incoming(&b, Duration::from_secs(3)), vec![text], "send {n}");
    }
    // The first copy of every plan was accepted, so one ticket carried all 20 sends and only it is marked used
    // (on both sides; a mirror dialled the other way before the first send may have used it already): a refusal
    // would have sent the second copy of that plan and marked it used as well. A plan takes a counter for each
    // of its copies, so both counters advanced by one per send.
    assert_eq!(
        (used(&a), used(&b)),
        (1, 1),
        "one ticket carried all 20 sends"
    );
    for (t, before) in held.iter().zip(first) {
        assert_eq!(a.guard().send_counter(t), Some(before + 20));
    }
    assert_eq!(tickets(&a), held);
    assert_eq!(a.guard().budget_counts(), ((0, 0), (0, 0)));
    assert_eq!(b.guard().budget_counts(), ((0, 0), (0, 0)));
}

#[test]
fn tickets_only_the_publisher_made_do_not_push_out_the_one_both_sides_hold() {
    let (b, _id) = receiver("worker");
    let ghost = Subscriber::new([0xA7; 16]);
    // The first connection is bare and both sides hold its ticket.
    let shared = ghost.connect_bare(&b);
    wait_until("B to hold the ticket", Duration::from_secs(10), || {
        tickets(&b).contains(&shared.id)
    });
    // Four reconnects that offer it and then end before the subscriber keeps what they made: B holds the new
    // tickets alone. The first offer marks the shared ticket used, which keeps it.
    let mut alone = Vec::new();
    for counter in 1..=4u64 {
        let (ticketed, made) = ghost
            .connect_ticketed(&b, &shared, counter)
            .unwrap_or_else(|e| panic!("offer {counter}: {e:?}"));
        assert!(ticketed, "offer {counter} was a ticketed connection");
        let made = made.expect("a mirror connection makes a ticket");
        wait_until("B to hold the new ticket", Duration::from_secs(10), || {
            tickets(&b).contains(&made.id)
        });
        alone.push(made.id);
    }
    let held = tickets(&b);
    assert_eq!(held.len(), 4, "four tickets of the peer at most");
    assert!(held.contains(&shared.id), "the used ticket stayed");
    assert_eq!(b.guard().ticket_used(&shared.id), Some(true));
    assert!(
        !held.contains(&alone[0]),
        "the oldest ticket nobody used went"
    );

    // The next connection offers it again (the subscriber knows no other) and gets in with every budget empty.
    empty_budgets(&b);
    let (ticketed, made) = ghost
        .connect_ticketed(&b, &shared, 5)
        .expect("a ticketed connect");
    assert!(ticketed);
    assert!(made.is_some());
    assert_eq!(b.guard().budget_counts(), ((0, 0), (0, 0)));
}

#[test]
fn a_mirror_that_lasted_over_24_hours_and_was_then_dropped_reconnects_with_tickets_and_the_reserve()
{
    let clock = Arc::new(FakeClock::new());
    let (mut a_host, mut b_host) = (
        host_on(&net_on(clock.clone(), wide_limits())),
        host_on(&net_on(clock.clone(), wide_limits())),
    );
    let (id_a, id_b) = (
        join_terminal(&mut a_host, "worker"),
        join_terminal(&mut b_host, "worker"),
    );
    let (a, b) = (&a_host, &b_host);
    mirror_pair(a, b, &id_a, &id_b);
    let (before_a, before_b) = (tickets(a), tickets(b));
    assert!(a.guard().is_reserve_hinted(std::net::Ipv4Addr::LOCALHOST));

    // 25 hours of a live mirror: nothing expires while it lives, whatever the sweep or a read finds.
    clock.advance(Duration::from_secs(25 * 3600));
    a.guard().sweep();
    b.guard().sweep();
    assert_eq!(
        tickets(a),
        before_a,
        "A's tickets outlive 24 h of a live mirror"
    );
    assert_eq!(
        tickets(b),
        before_b,
        "B's tickets outlive 24 h of a live mirror"
    );
    assert!(a.guard().has_tickets(&b.instance()) && b.guard().has_tickets(&a.instance()));
    assert!(a.guard().is_reserve_hinted(std::net::Ipv4Addr::LOCALHOST));
    assert!(b.guard().is_reserve_hinted(std::net::Ipv4Addr::LOCALHOST));
    for h in [a, b] {
        empty_budgets(h);
    }

    // The mirrors drop. The 24 hours start now, so the reconnect finds its tickets and the reserve intact,
    // and the budgets (empty) leave it no other way in.
    cut(a);
    wait_for_new_tickets("A to make tickets again", a, &before_a, 2);
    wait_for_new_tickets("B to make tickets again", b, &before_b, 2);
    wait_mirrors(
        a,
        b,
        &before_a,
        &before_b,
        tickets_after_cut(before_a.len()),
    );
    assert!(a.guard().is_reserve_hinted(std::net::Ipv4Addr::LOCALHOST));
    assert!(b.guard().is_reserve_hinted(std::net::Ipv4Addr::LOCALHOST));
    for h in [a, b] {
        assert_eq!(h.guard().budget_counts(), ((0, 0), (0, 0)));
    }
}

#[test]
fn a_ticketed_mirror_reconnect_gets_in_under_a_flood_of_bare_attempts_with_the_receive_budget_empty()
 {
    let Some(flood_ip) = other_local_ip() else {
        return;
    };
    // B's normal tier holds two connections and its msg1 wait is long, so two silent connections from another
    // source fill it for the whole test. Its reserve is the only way in left to a hinted IP.
    let b_limits = AdmissionLimits {
        normal: 2,
        per_ip: 2,
        msg1_deadline: Duration::from_secs(120),
        ..wide_limits()
    };
    let mut b = host_on(&net_on(
        Arc::new(noriba_gui::messaging::guard::SystemClock),
        b_limits,
    ));
    let id = join_terminal(&mut b, "worker");
    let a = host();
    mirror_up(&a, &b, &id);
    let (before_a, before_b) = (tickets(&a), tickets(&b));
    assert!(b.guard().is_reserve_hinted(std::net::Ipv4Addr::LOCALHOST));
    empty_budgets(&a);
    empty_budgets(&b);

    let flood: Vec<TcpStream> = (0..2)
        .map(|_| {
            connect_from(loopback(b.listener_port()), Some(flood_ip)).expect("a flood connection")
        })
        .collect();
    wait_until(
        "the flood to fill B's normal tier",
        Duration::from_secs(10),
        || b.admission().counts().normal == 2,
    );
    let peak_before = b.admission().counts().peak_reserve;

    cut(&a);
    // Both directions must be back (two new tickets each side, both rows live): the B->A reconnect alone makes
    // one ticket on each side, and only the A->B one goes through B's flooded admission.
    wait_for_new_tickets("A to make its tickets again", &a, &before_a, 2);
    wait_for_new_tickets("B to make its tickets again", &b, &before_b, 2);
    wait_mirrors(
        &a,
        &b,
        &before_a,
        &before_b,
        tickets_after_cut(before_a.len()),
    );
    let counts = b.admission().counts();
    assert!(
        counts.peak_reserve > peak_before,
        "the reconnect came in by the reserve"
    );
    assert_eq!(counts.normal, 2, "the flood still holds the normal tier");
    assert_eq!(
        b.guard().budget_counts().1,
        (0, 0),
        "no guess of B's was used or held"
    );
    assert_eq!(
        a.guard().budget_counts().0,
        (0, 0),
        "no guess of A's was used or held"
    );
    // Held until here: the flood fills B's normal tier for the whole test.
    drop(flood);
}

/// A bare `Kind::Message` handshake to `b` that passes Ta and then sends no frame, so `b` keeps its handshake
/// slot through the frame read (the R1 bound); the stream is returned to hold it.
fn held_bare_message(b: &noriba_gui::messaging::MessagingHost) -> TcpStream {
    use noriba_gui::messaging::guard::{ProjectGuard, SystemClock};
    use noriba_messaging::handshake::{Endpoints, Kind, OfferPlan, initiate};
    let mut raw = TcpStream::connect(loopback(b.listener_port())).expect("connect");
    let ends = Endpoints::of_initiator(&raw).expect("endpoints");
    let sender = ProjectGuard::new(Arc::new(SystemClock));
    let lease = sender.try_send_lease().expect("a fresh guard has budget");
    initiate(
        &mut raw,
        ends,
        &key(),
        noriba_messaging::cpace::CI_LAN,
        Kind::Message,
        [0xC3; 16],
        None,
        OfferPlan::Bare(lease),
        &sender,
    )
    .map(|_| raw)
    .unwrap_or_else(|f| panic!("a bare handshake with the passcode failed: {}", f.error))
}

#[test]
fn a_ticketed_mirror_reconnect_gets_in_while_held_bare_message_connections_fill_the_bare_handshake_slots()
 {
    // B has 4 handshake slots, 1 of them for ticketed connections only: 3 bare ones fill the rest.
    let b_limits = AdmissionLimits {
        handshake: 4,
        handshake_ticketed: 1,
        ..wide_limits()
    };
    let mut b = host_on(&net_on(
        Arc::new(noriba_gui::messaging::guard::SystemClock),
        b_limits,
    ));
    let id = join_terminal(&mut b, "worker");
    let a = host();
    mirror_up(&a, &b, &id);
    let (before_a, before_b) = (tickets(&a), tickets(&b));

    let held: Vec<TcpStream> = (0..3).map(|_| held_bare_message(&b)).collect();
    wait_until(
        "the bare handshake slots to fill",
        Duration::from_secs(5),
        || b.admission().counts().handshake == 3,
    );

    cut(&a);
    // The A->B mirror reconnect needs one of B's handshake slots; only the ticketed one is left, so it comes
    // back only by its ticket. Both directions must be back, as in the flood case.
    wait_for_new_tickets("A to make its tickets again", &a, &before_a, 2);
    wait_for_new_tickets("B to make its tickets again", &b, &before_b, 2);
    wait_mirrors(
        &a,
        &b,
        &before_a,
        &before_b,
        tickets_after_cut(before_a.len()),
    );
    assert_eq!(
        b.admission().counts().handshake,
        3,
        "the held bare connections kept their slots for the whole reconnect"
    );
    // Held until here: the bare slots stay full for the whole test.
    drop(held);
}
