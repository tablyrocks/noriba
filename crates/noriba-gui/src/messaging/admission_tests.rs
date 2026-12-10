//! Admission limits, the reserve, the two-tier swap and every settlement path (spec 5.7 "受け付け").

use super::*;
use crate::messaging::guard::{FakeClock, ProjectGuard};
use noriba_messaging::handshake::HandshakeError;
use noriba_messaging::handshake::{HandshakeFailure, Stage};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const SEC: Duration = Duration::from_secs(1);

fn limits() -> AdmissionLimits {
    AdmissionLimits {
        normal: 4,
        per_ip: 2,
        reserve: 2,
        handshake: 4,
        handshake_ticketed: 2,
        threads: 64,
        msg1_deadline: SEC,
    }
}

fn ip(n: u8) -> Ipv4Addr {
    Ipv4Addr::new(192, 168, 1, n)
}

fn guard() -> (ProjectGuard, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new());
    (ProjectGuard::new(clock.clone()), clock)
}

/// A full CPace with `ip`: it becomes reserve-hinted.
fn hint(g: &ProjectGuard, ip: Ipv4Addr) {
    g.on_responder_end(g.epoch(), ip, Ok(()));
    assert!(g.is_reserve_hinted(ip));
}

fn stall(g: &ProjectGuard, ip: Ipv4Addr) {
    g.on_responder_end(
        g.epoch(),
        ip,
        Err(HandshakeFailure {
            error: HandshakeError::Abandoned,
            ticketed: false,
            stage: Stage::AfterMsg1,
            tags_verified: false,
        }),
    );
    assert!(g.source_backoff_is_stall(ip));
}

fn refuse(g: &ProjectGuard, ip: Ipv4Addr) {
    g.on_responder_end(
        g.epoch(),
        ip,
        Err(HandshakeFailure {
            error: HandshakeError::Refused,
            ticketed: false,
            stage: Stage::AfterMsg1,
            tags_verified: false,
        }),
    );
    assert!(g.source_backoff(ip).is_some() && !g.source_backoff_is_stall(ip));
}

fn mirror(g: &ProjectGuard, ip: Ipv4Addr) {
    g.mirror_alive(g.epoch(), [9; 16], ip, true);
    assert!(g.mirror_alive_ip(ip));
}

/// (normal, reserve, handshake, threads) now.
fn now(a: &Admission) -> (usize, usize, usize, usize) {
    let c = a.counts();
    (c.normal, c.reserve, c.handshake, c.threads)
}

#[test]
fn two_per_ip_and_the_normal_total() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let g1 = a.admit(ip(1), &g).expect("first");
    let _g2 = a.admit(ip(1), &g).expect("second");
    assert!(a.admit(ip(1), &g).is_none(), "a third from one IP");
    assert_eq!(now(&a), (2, 0, 0, 2));
    let _g3 = a.admit(ip(2), &g).expect("another IP");
    let _g4 = a.admit(ip(3), &g).expect("another IP");
    assert!(a.admit(ip(4), &g).is_none(), "normal tier of 4 is full");
    drop(g1);
    assert!(
        a.admit(ip(1), &g).is_some(),
        "a dropped gate frees its slot"
    );
}

#[test]
fn the_reserve_is_for_hinted_ips_one_each() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    hint(&g, ip(50));
    hint(&g, ip(51));
    hint(&g, ip(52));
    let normal: Vec<_> = (1..=4).map(|n| a.admit(ip(n), &g).unwrap()).collect();
    assert!(a.admit(ip(60), &g).is_none(), "not hinted: no reserve");
    let r1 = a.admit(ip(50), &g).expect("hinted, normal full");
    assert_eq!(now(&a), (4, 1, 0, 5));
    assert!(a.admit(ip(50), &g).is_none(), "1 reserve slot per IP");
    let _r2 = a.admit(ip(51), &g).expect("second reserve slot");
    assert!(a.admit(ip(52), &g).is_none(), "reserve of 2 is full");
    assert_eq!(now(&a), (4, 2, 0, 6));
    drop(r1);
    assert_eq!(now(&a), (4, 1, 0, 5));
    drop(normal);
}

#[test]
fn the_reserve_also_serves_an_ip_at_its_per_ip_limit() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    hint(&g, ip(50));
    let _n1 = a.admit(ip(50), &g).unwrap();
    let _n2 = a.admit(ip(50), &g).unwrap();
    let _r = a.admit(ip(50), &g).expect("third goes to the reserve");
    assert_eq!(now(&a), (2, 1, 0, 3));
}

#[test]
fn in_a_stall_backoff_the_reserve_needs_a_live_mirror() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    hint(&g, ip(50));
    stall(&g, ip(50));
    assert!(
        a.admit(ip(50), &g).is_none(),
        "stall backoff without a live mirror"
    );
    mirror(&g, ip(50));
    let r = a.admit(ip(50), &g).expect("a live mirror vouches");
    assert_eq!(
        now(&a),
        (0, 1, 0, 1),
        "it is a reserve slot, not a normal one"
    );
    assert!(a.admit(ip(50), &g).is_none(), "still 1 per IP");
    drop(r);
}

#[test]
fn a_refused_backoff_of_a_hinted_ip_uses_the_reserve_without_a_mirror() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    hint(&g, ip(50));
    refuse(&g, ip(50));
    let _r = a.admit(ip(50), &g).expect("hinted IP in a Refused backoff");
    assert_eq!(now(&a), (0, 1, 0, 1));
}

#[test]
fn a_not_hinted_ip_in_backoff_is_closed() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    refuse(&g, ip(60));
    assert!(a.admit(ip(60), &g).is_none());
    stall(&g, ip(61));
    mirror(&g, ip(61)); // a live mirror alone is not a hint
    assert!(!g.is_reserve_hinted(ip(61)));
    assert!(a.admit(ip(61), &g).is_none());
    assert_eq!(now(&a), (0, 0, 0, 0));
}

#[test]
fn a_backoff_that_ended_admits_normally_again() {
    let (g, clock) = guard();
    let a = Admission::new(limits());
    hint(&g, ip(50));
    stall(&g, ip(50));
    clock.advance(2 * SEC);
    let _n = a.admit(ip(50), &g).expect("backoff over");
    assert_eq!(now(&a), (1, 0, 0, 1));
}

/// Two bare begins fill the 2 handshake slots left for them; ticketed ones may use all 4.
#[test]
fn eight_of_the_thirty_two_handshake_slots_are_for_ticketed_connections() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let mut gates: Vec<_> = (1..=4).map(|n| a.admit(ip(n), &g).unwrap()).collect();
    let l1 = gates[0].begin(false).expect("bare 1");
    let l2 = gates[1].begin(false).expect("bare 2");
    assert!(gates[2].begin(false).is_err(), "bare may only use 4 - 2");
    assert_eq!(now(&a), (2, 0, 2, 4), "the refused begin changed nothing");
    let l3 = gates[2].begin(true).expect("ticketed 1");
    let l4 = gates[3].begin(true).expect("ticketed 2");
    assert_eq!(now(&a), (0, 0, 4, 4));
    let mut late = a.admit(ip(5), &g).unwrap();
    assert!(late.begin(true).is_err(), "all 4 in use");
    drop((l1, l2, l3, l4));
    assert_eq!(now(&a), (1, 0, 0, 1));
}

#[test]
fn begin_swaps_the_pre_msg1_slot_for_a_handshake_slot_and_a_receive_hold() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let mut gate = a.admit(ip(1), &g).unwrap();
    assert_eq!(g.budget_counts().1, (5, 0));
    let lease = gate.begin(false).unwrap();
    assert_eq!(now(&a), (0, 0, 1, 1), "one slot, not two");
    assert_eq!(g.budget_counts().1, (4, 1), "the hold is taken");
    drop(lease);
    assert_eq!(now(&a), (0, 0, 0, 0));
    assert_eq!(g.budget_counts().1, (5, 0));
}

#[test]
fn a_ticketed_begin_takes_no_receive_hold() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let mut gate = a.admit(ip(1), &g).unwrap();
    let _lease = gate.begin(true).unwrap();
    assert_eq!(g.budget_counts().1, (5, 0));
}

#[test]
fn a_reserve_slot_is_returned_by_begin_too() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    hint(&g, ip(50));
    let _normal: Vec<_> = (1..=4).map(|n| a.admit(ip(n), &g).unwrap()).collect();
    let mut r = a.admit(ip(50), &g).unwrap();
    assert_eq!(now(&a), (4, 1, 0, 5));
    let _l = r.begin(false).unwrap();
    assert_eq!(now(&a), (4, 0, 1, 5), "the reserve slot went back");
}

#[test]
fn a_failed_begin_keeps_nothing_and_leaves_the_hold_untaken() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let mut gates: Vec<_> = (1..=3).map(|n| a.admit(ip(n), &g).unwrap()).collect();
    let _l1 = gates[0].begin(false).unwrap();
    let _l2 = gates[1].begin(false).unwrap();
    let before = (now(&a), g.budget_counts());
    assert_eq!(before.1.1, (3, 2));
    assert!(
        gates[2].begin(false).is_err(),
        "no handshake slot for a bare one"
    );
    assert_eq!((now(&a), g.budget_counts()), before);
    // The gate still owns its pre-msg1 slot and goes back when it drops.
    drop(gates);
    assert_eq!(now(&a), (0, 0, 2, 2));
}

#[test]
fn a_drained_receive_budget_fails_a_bare_begin_without_touching_the_counts() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let holds: Vec<_> = (0..5).map(|_| g.hold_receive(g.epoch()).unwrap()).collect();
    let mut gate = a.admit(ip(1), &g).unwrap();
    assert!(gate.begin(false).is_err());
    assert_eq!(
        now(&a),
        (1, 0, 0, 1),
        "the pre-msg1 slot stays with the gate"
    );
    assert_eq!(g.budget_counts().1, (0, 5));
    // A ticketed connection needs no guess.
    assert!(gate.begin(true).is_ok());
    drop(holds);
}

#[test]
fn a_stale_epoch_gate_cannot_begin_bare_but_a_ticketed_one_can() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let mut gate = a.admit(ip(1), &g).unwrap();
    g.advance_epoch();
    assert!(gate.begin(false).is_err(), "the hold is of an old epoch");
    assert_eq!(now(&a), (1, 0, 0, 1));
    assert_eq!(g.budget_counts().1, (5, 0));
    assert!(gate.begin(true).is_ok());
}

#[test]
fn a_second_begin_on_a_gate_that_began_is_an_error() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let mut gate = a.admit(ip(1), &g).unwrap();
    let _first = gate.begin(true).unwrap();
    let mut other = a.admit(ip(2), &g).unwrap();
    let _other = other.begin(true).unwrap();
    assert!(gate.begin(true).is_err());
    assert!(gate.begin(false).is_err());
    assert_eq!(now(&a), (0, 0, 2, 2), "no slot was taken a second time");
}

#[test]
fn a_lease_dropped_before_msg2_write_started_refunds_the_receive_budget() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let mut gate = a.admit(ip(1), &g).unwrap();
    drop(gate.begin(false).unwrap());
    assert_eq!(g.budget_counts().1, (5, 0), "refunded");

    let mut gate = a.admit(ip(1), &g).unwrap();
    let mut lease = gate.begin(false).unwrap();
    lease.msg2_write_started();
    drop(lease);
    assert_eq!(g.budget_counts().1, (4, 0), "spent after msg2 started");

    let mut gate = a.admit(ip(1), &g).unwrap();
    let mut lease = gate.begin(false).unwrap();
    lease.msg2_write_started();
    lease.succeed();
    assert_eq!(g.budget_counts().1, (4, 0), "succeed refunds its hold");
    assert_eq!(
        now(&a),
        (0, 0, 1, 1),
        "the handshake slot stays with the gate"
    );
    drop(gate);
    assert_eq!(now(&a), (0, 0, 0, 0), "and goes back with it");
}

#[test]
fn a_gate_drop_returns_its_slot_exactly_once() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let keep = a.admit(ip(1), &g).unwrap();
    let gone = a.admit(ip(1), &g).unwrap();
    drop(gone);
    assert_eq!(now(&a), (1, 0, 0, 1), "a double return would show 0");
    assert!(a.admit(ip(1), &g).is_some());
    drop(keep);
}

#[test]
fn a_reserve_gate_drop_returns_its_slot_exactly_once() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    hint(&g, ip(50));
    hint(&g, ip(51));
    let _normal: Vec<_> = (1..=4).map(|n| a.admit(ip(n), &g).unwrap()).collect();
    let _keep = a.admit(ip(50), &g).unwrap();
    let gone = a.admit(ip(51), &g).unwrap();
    drop(gone);
    assert_eq!(now(&a), (4, 1, 0, 5));
    assert!(
        a.admit(ip(51), &g).is_some(),
        "its reserve slot is free again"
    );
}

#[test]
fn a_lease_drop_returns_its_slot_exactly_once() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let mut g1 = a.admit(ip(1), &g).unwrap();
    let mut g2 = a.admit(ip(2), &g).unwrap();
    let keep = g1.begin(true).unwrap();
    let gone = g2.begin(true).unwrap();
    drop(gone);
    assert_eq!(now(&a), (0, 0, 1, 1));
    drop(keep);
    assert_eq!(now(&a), (0, 0, 0, 0));
}

#[test]
fn a_panic_while_holding_a_gate_or_a_lease_returns_the_counts() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let _keep = a.admit(ip(9), &g).unwrap();
    let r = catch_unwind(AssertUnwindSafe(|| {
        let _gate = a.admit(ip(1), &g).unwrap();
        panic!("in the middle of a connection");
    }));
    assert!(r.is_err());
    assert_eq!(now(&a), (1, 0, 0, 1));
    let r = catch_unwind(AssertUnwindSafe(|| {
        let mut gate = a.admit(ip(1), &g).unwrap();
        let _lease = gate.begin(false).unwrap();
        panic!("in the middle of a handshake");
    }));
    assert!(r.is_err());
    assert_eq!(now(&a), (1, 0, 0, 1));
    assert_eq!(g.budget_counts().1, (5, 0));
    assert!(a.admit(ip(1), &g).is_some(), "the lock is still usable");
}

#[test]
fn the_thread_count_covers_gates_and_leases() {
    let (g, _) = guard();
    let a = Admission::new(AdmissionLimits {
        threads: 3,
        ..limits()
    });
    let mut g1 = a.admit(ip(1), &g).unwrap();
    let _g2 = a.admit(ip(2), &g).unwrap();
    let _g3 = a.admit(ip(3), &g).unwrap();
    assert!(
        a.admit(ip(4), &g).is_none(),
        "3 threads, normal tier has room"
    );
    let _l = g1.begin(true).unwrap();
    assert_eq!(now(&a).3, 3, "the swap does not add a thread");
    assert!(a.admit(ip(4), &g).is_none(), "a lease still counts");
}

#[test]
fn the_default_limits_are_the_spec_numbers() {
    let l = AdmissionLimits::default();
    assert_eq!(
        (
            l.normal,
            l.per_ip,
            l.reserve,
            l.handshake,
            l.handshake_ticketed,
            l.threads
        ),
        (24, 2, 8, 32, 8, 64)
    );
    assert_eq!(l.msg1_deadline, SEC);
    assert_eq!(l.normal + l.reserve + l.handshake, l.threads);
}

#[test]
fn the_msg1_deadline_runs_from_acceptance() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let before = Instant::now();
    let gate = a.admit(ip(1), &g).unwrap();
    let after = Instant::now();
    assert!(gate.accepted() >= before && gate.accepted() <= after);
    assert_eq!(gate.msg1_deadline(), gate.accepted() + SEC);
}

#[test]
fn a_stream_of_bare_connections_with_a_drained_budget_stays_inside_the_limits() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let _holds: Vec<_> = (0..5).map(|_| g.hold_receive(g.epoch()).unwrap()).collect();
    let mut live = Vec::new();
    for i in 0..200u32 {
        if let Some(mut gate) = a.admit(ip((i % 7) as u8 + 1), &g) {
            assert!(gate.begin(false).is_err());
            live.push(gate);
        }
        if live.len() > 3 {
            live.remove(0);
        }
        let c = a.counts();
        assert!(c.normal <= 4 && c.handshake == 0 && c.threads <= 4);
    }
    drop(live);
    assert_eq!(now(&a), (0, 0, 0, 0));
    assert_eq!(a.counts().peak_handshake, 0);
}

#[test]
fn a_stream_of_invalid_proof_offers_stays_inside_the_admission_and_handshake_limits() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    for _ in 0..50 {
        // A bare handshake that wrote msg2 and ended without a valid Ta spends its guess.
        if let Some(mut gate) = a.admit(ip(1), &g)
            && let Ok(mut lease) = gate.begin(false)
        {
            lease.msg2_write_started();
        }
    }
    let c = a.counts();
    assert!(c.peak_handshake <= 2 && c.peak_normal <= 1 && c.peak_threads <= 1);
    assert_eq!(g.budget_counts().1, (0, 0), "five spent guesses, then Err");
    assert_eq!(now(&a), (0, 0, 0, 0));
}

#[test]
fn sixteen_threads_never_see_a_tier_above_its_limit() {
    let (g, _) = guard();
    let l = AdmissionLimits {
        normal: 3,
        per_ip: 2,
        reserve: 2,
        handshake: 3,
        handshake_ticketed: 1,
        threads: 6,
        msg1_deadline: SEC,
    };
    for n in 50..54 {
        hint(&g, ip(n));
    }
    let a = Admission::new(l);
    let done = Arc::new(AtomicUsize::new(0));
    std::thread::scope(|s| {
        for t in 0..16u8 {
            let (a, g, done) = (a.clone(), g.clone(), done.clone());
            s.spawn(move || {
                for i in 0..400u32 {
                    let n = if (t as u32 + i).is_multiple_of(2) {
                        50 + t % 4
                    } else {
                        t % 5 + 1
                    };
                    if let Some(mut gate) = a.admit(ip(n), &g) {
                        let ticketed = (i + t as u32).is_multiple_of(3);
                        if let Ok(lease) = gate.begin(ticketed) {
                            std::thread::yield_now();
                            drop(lease);
                        }
                        std::thread::yield_now();
                    }
                }
                done.fetch_add(1, Ordering::SeqCst);
            });
        }
    });
    assert_eq!(done.load(Ordering::SeqCst), 16);
    let c = a.counts();
    assert!(c.peak_normal <= 3, "{c:?}");
    assert!(c.peak_reserve <= 2, "{c:?}");
    assert!(c.peak_handshake <= 3, "{c:?}");
    assert!(c.peak_threads <= 6, "{c:?}");
    assert_eq!((c.normal, c.reserve, c.handshake, c.threads), (0, 0, 0, 0));
    assert_eq!(g.budget_counts().1, (5, 0), "every hold was refunded");
}

#[test]
fn a_reserve_gate_in_a_refused_backoff_cannot_begin_bare() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    hint(&g, ip(50));
    hint(&g, ip(51));
    refuse(&g, ip(50));
    refuse(&g, ip(51));
    let mut bare = a.admit(ip(50), &g).expect("reserve");
    let mut ticketed = a.admit(ip(51), &g).expect("reserve");
    let before = (now(&a), g.budget_counts());
    assert!(bare.begin(false).is_err());
    assert_eq!((now(&a), g.budget_counts()), before, "nothing changed");
    assert_eq!(now(&a), (0, 2, 0, 2));
    assert!(ticketed.begin(true).is_ok(), "the reserve is for tickets");
}

#[test]
fn a_reserve_gate_in_a_stall_backoff_with_a_live_mirror_cannot_begin_bare() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    hint(&g, ip(50));
    hint(&g, ip(51));
    for n in [50, 51] {
        stall(&g, ip(n));
        mirror(&g, ip(n));
    }
    let mut bare = a.admit(ip(50), &g).expect("reserve");
    let mut ticketed = a.admit(ip(51), &g).expect("reserve");
    let before = (now(&a), g.budget_counts());
    assert!(bare.begin(false).is_err());
    assert_eq!((now(&a), g.budget_counts()), before);
    assert!(ticketed.begin(true).is_ok());
}

#[test]
fn a_normal_gate_whose_ip_entered_backoff_after_admit_cannot_begin_bare() {
    let (g, clock) = guard();
    let a = Admission::new(limits());
    let mut gate = a.admit(ip(1), &g).expect("normal");
    stall(&g, ip(1));
    let before = (now(&a), g.budget_counts());
    assert!(gate.begin(false).is_err());
    assert_eq!((now(&a), g.budget_counts()), before);
    assert_eq!(now(&a), (1, 0, 0, 1));
    clock.advance(2 * SEC);
    assert!(gate.begin(false).is_ok(), "the backoff is over");
}

#[test]
fn a_poisoned_admission_lock_does_not_stop_admitting() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    let mut gate = a.admit(ip(1), &g).unwrap();
    let mut lease_gate = a.admit(ip(2), &g).unwrap();
    let lease = lease_gate.begin(false).unwrap();
    let r = catch_unwind(AssertUnwindSafe(|| {
        let _c = a.counts.lock().unwrap();
        panic!("a panic under the admission lock");
    }));
    assert!(r.is_err());
    assert!(a.counts.is_poisoned());
    assert_eq!(now(&a), (1, 0, 1, 2), "the counts read through the poison");
    let other = a.admit(ip(3), &g).expect("admit after the poison");
    let second = gate.begin(true).expect("begin after the poison");
    assert_eq!(now(&a), (1, 0, 2, 3));
    drop(lease);
    assert_eq!(now(&a), (1, 0, 1, 2), "a lease drop settles");
    drop(lease_gate);
    drop(gate);
    drop(second);
    assert_eq!(now(&a), (1, 0, 0, 1), "a lease drop settles");
    drop(other);
    assert_eq!(now(&a), (0, 0, 0, 0), "a gate drop settles");
}

#[test]
fn a_succeeded_handshake_keeps_its_slot_with_the_gate_and_a_ticketed_one_still_fits() {
    let (g, _) = guard();
    let a = Admission::new(limits());
    // 4 handshake slots, 2 of them ticketed only: 2 bare connections fit.
    let mut gates: Vec<_> = (1..=4).map(|n| a.admit(ip(n), &g).unwrap()).collect();
    let l1 = gates[0].begin(false).unwrap();
    let l2 = gates[1].begin(false).unwrap();
    l1.succeed();
    l2.succeed();
    assert_eq!(now(&a), (2, 0, 2, 4), "both slots are still taken");
    assert!(
        gates[2].begin(false).is_err(),
        "no bare slot past the cap while two authenticated peers hold theirs"
    );
    let l3 = gates[2].begin(true).expect("a ticketed connection fits");
    assert_eq!(now(&a), (1, 0, 3, 4));
    drop(l3);
    let gate1 = gates.remove(0);
    drop(gate1);
    assert_eq!(now(&a).2, 1, "the gate returns the slot, once");
    drop(gates);
    assert_eq!(now(&a), (0, 0, 0, 0));
}
