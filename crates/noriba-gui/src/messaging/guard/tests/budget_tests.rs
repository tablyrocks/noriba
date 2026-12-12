//! Budget settlement, regeneration, the cap and the credential epoch (spec 5.7 "枠" / "枠の精算" / "資格の世代").

use super::budget::{BUDGET_CAP, REGEN_INTERVAL};
use super::*;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

fn guard() -> (ProjectGuard, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new());
    (ProjectGuard::new(clock.clone()), clock)
}

#[test]
fn both_budgets_start_full() {
    let (g, _) = guard();
    assert_eq!(g.budgets(), (BUDGET_CAP, BUDGET_CAP));
    assert_eq!(BUDGET_CAP, 5);
}

/// (available, held) of the send budget and of the receive budget.
fn counts(g: &ProjectGuard) -> ((u32, u32), (u32, u32)) {
    g.budget_counts()
}

/// A second lease of the same budget stays outstanding in every settlement test below, so a lease that
/// settled twice would take the other lease's held unit and show up in (available, held).
#[test]
fn a_send_lease_dropped_refunds_once() {
    let (g, _) = guard();
    let other = g.try_send_lease().expect("budget");
    let lease = g.try_send_lease().expect("budget");
    assert_eq!(counts(&g).0, (3, 2));
    drop(lease);
    assert_eq!(counts(&g).0, (4, 1));
    drop(other);
    assert_eq!(counts(&g).0, (5, 0));
}

#[test]
fn a_spent_send_lease_is_spent_once_and_not_refunded() {
    let (g, _) = guard();
    let other = g.try_send_lease().expect("budget");
    g.try_send_lease().expect("budget").spend();
    assert_eq!(counts(&g).0, (3, 1));
    drop(other);
    assert_eq!(counts(&g).0, (4, 0));
}

#[test]
fn a_receive_hold_dropped_before_msg2_refunds_once() {
    // The real (non-fake) responder lease of Tasks 9a / 9b: a drop before msg2 costs nothing.
    let (g, _) = guard();
    let other = g.hold_receive(g.epoch()).expect("budget");
    let hold = g.hold_receive(g.epoch()).expect("budget");
    assert_eq!(counts(&g).1, (3, 2));
    drop(hold);
    assert_eq!(counts(&g).1, (4, 1));
    drop(other);
    assert_eq!(counts(&g).1, (5, 0));
}

#[test]
fn a_receive_hold_dropped_after_msg2_started_spends_once() {
    let (g, _) = guard();
    let other = g.hold_receive(g.epoch()).expect("budget");
    let mut hold = g.hold_receive(g.epoch()).expect("budget");
    hold.msg2_write_started();
    drop(hold);
    assert_eq!(counts(&g).1, (3, 1));
    drop(other);
    assert_eq!(counts(&g).1, (4, 0));
}

#[test]
fn a_succeeded_receive_hold_refunds_once() {
    let (g, _) = guard();
    let other = g.hold_receive(g.epoch()).expect("budget");
    let mut hold: Box<dyn ResponderLease> = Box::new(g.hold_receive(g.epoch()).expect("budget"));
    hold.msg2_write_started();
    hold.succeed();
    assert_eq!(counts(&g).1, (4, 1));
    drop(other);
    assert_eq!(counts(&g).1, (5, 0));
}

#[test]
fn a_receive_hold_succeeded_without_msg2_started_refunds_once() {
    let (g, _) = guard();
    let other = g.hold_receive(g.epoch()).expect("budget");
    let hold = g.hold_receive(g.epoch()).expect("budget");
    Box::new(hold).succeed();
    assert_eq!(counts(&g).1, (4, 1));
    drop(other);
    assert_eq!(counts(&g).1, (5, 0));
}

#[test]
fn a_panic_drops_a_send_lease_and_refunds_once() {
    let (g, _) = guard();
    let other = g.try_send_lease().expect("budget");
    let lease = g.try_send_lease().expect("budget");
    let r = catch_unwind(AssertUnwindSafe(move || {
        let _held = lease;
        panic!("cancelled mid-handshake");
    }));
    assert!(r.is_err());
    assert_eq!(counts(&g).0, (4, 1));
    drop(other);
    assert_eq!(counts(&g).0, (5, 0));
}

#[test]
fn a_panic_after_msg2_started_spends_once() {
    let (g, _) = guard();
    let other = g.hold_receive(g.epoch()).expect("budget");
    let mut hold = g.hold_receive(g.epoch()).expect("budget");
    let r = catch_unwind(AssertUnwindSafe(move || {
        hold.msg2_write_started();
        panic!("peer gone during msg2");
    }));
    assert!(r.is_err());
    assert_eq!(counts(&g).1, (3, 1));
    drop(other);
    assert_eq!(counts(&g).1, (4, 0));
}

#[test]
fn a_panic_before_msg2_refunds_once() {
    let (g, _) = guard();
    let other = g.hold_receive(g.epoch()).expect("budget");
    let hold = g.hold_receive(g.epoch()).expect("budget");
    let r = catch_unwind(AssertUnwindSafe(move || {
        let _held = hold;
        panic!("cancelled before msg2");
    }));
    assert!(r.is_err());
    assert_eq!(counts(&g).1, (4, 1));
    drop(other);
    assert_eq!(counts(&g).1, (5, 0));
}

#[test]
fn an_empty_budget_gives_no_lease() {
    let (g, _) = guard();
    let held: Vec<_> = (0..5)
        .map(|_| g.try_send_lease().expect("budget"))
        .collect();
    assert!(g.try_send_lease().is_none());
    let holds: Vec<_> = (0..5)
        .map(|_| g.hold_receive(g.epoch()).expect("budget"))
        .collect();
    assert!(g.hold_receive(g.epoch()).is_none());
    drop(held);
    drop(holds);
    assert_eq!(g.budgets(), (5, 5));
}

#[test]
fn ten_minutes_give_one_and_an_hour_still_caps_at_five() {
    let (g, clock) = guard();
    g.drain_send_budget();
    assert_eq!(g.budgets().0, 0);
    clock.advance(REGEN_INTERVAL - Duration::from_secs(1));
    assert_eq!(
        g.budgets().0,
        0,
        "one second short of ten minutes gives nothing"
    );
    clock.advance(Duration::from_secs(1));
    assert_eq!(g.budgets().0, 1);
    clock.advance(Duration::from_secs(60 * 60));
    assert_eq!(g.budgets().0, 5);
}

#[test]
fn regeneration_does_not_bank_time_spent_at_the_cap() {
    let (g, clock) = guard();
    clock.advance(Duration::from_secs(60 * 60));
    assert_eq!(g.budgets().0, 5);
    g.try_send_lease().expect("budget").spend();
    assert_eq!(g.budgets().0, 4);
    // The hour at the cap must not have been saved up: one more spend and a short wait give nothing.
    g.try_send_lease().expect("budget").spend();
    clock.advance(Duration::from_secs(60));
    assert_eq!(g.budgets().0, 3);
}

#[test]
fn the_cap_holds_with_an_outstanding_hold() {
    let (g, clock) = guard();
    let hold = g.try_send_lease().expect("budget available");
    assert_eq!(g.budgets().0, 4);
    clock.advance(REGEN_INTERVAL);
    assert_eq!(g.budgets().0, 4, "available + held is already 5");
    drop(hold);
    assert_eq!(g.budgets().0, 5, "a refund never yields 6");
}

#[test]
fn a_spent_hold_frees_room_for_regeneration() {
    let (g, clock) = guard();
    let hold = g.try_send_lease().expect("budget available");
    clock.advance(REGEN_INTERVAL);
    hold.spend();
    assert_eq!(g.budgets().0, 4);
    clock.advance(REGEN_INTERVAL);
    assert_eq!(g.budgets().0, 5);
}

#[test]
fn advance_epoch_refills_both_budgets() {
    let (g, _) = guard();
    let e = g.epoch();
    g.drain_send_budget();
    let _hold = g.hold_receive(e).expect("budget");
    assert_eq!(g.budgets(), (0, 4));
    assert_eq!(g.advance_epoch(), e + 1);
    assert_eq!(g.epoch(), e + 1);
    assert_eq!(g.budgets(), (5, 5));
}

#[test]
fn a_stale_send_lease_changes_nothing_in_the_new_epoch() {
    let (g, _) = guard();
    let refunded = g.try_send_lease().expect("budget");
    let spent = g.try_send_lease().expect("budget");
    g.advance_epoch();
    // A lease of the new epoch is outstanding, so a stale settlement that leaked in would show.
    let fresh = g.try_send_lease().expect("budget");
    assert_eq!(counts(&g).0, (4, 1));
    drop(refunded);
    assert_eq!(counts(&g).0, (4, 1), "a stale refund adds nothing");
    spent.spend();
    assert_eq!(counts(&g).0, (4, 1), "a stale spend takes nothing");
    fresh.spend();
    assert_eq!(
        counts(&g).0,
        (4, 0),
        "the new lease's spend is still counted"
    );
}

#[test]
fn a_stale_receive_hold_changes_nothing_in_the_new_epoch() {
    let (g, _) = guard();
    let e = g.epoch();
    let refunded = g.hold_receive(e).expect("budget");
    let mut spent = g.hold_receive(e).expect("budget");
    g.advance_epoch();
    let mut fresh = g.hold_receive(g.epoch()).expect("budget");
    assert_eq!(counts(&g).1, (4, 1));
    drop(refunded);
    assert_eq!(counts(&g).1, (4, 1), "a stale refund adds nothing");
    spent.msg2_write_started();
    drop(spent);
    assert_eq!(counts(&g).1, (4, 1), "a stale spend takes nothing");
    fresh.msg2_write_started();
    drop(fresh);
    assert_eq!(
        counts(&g).1,
        (4, 0),
        "the new hold's spend is still counted"
    );
}

#[test]
fn a_hold_of_a_stale_epoch_is_refused() {
    let (g, _) = guard();
    let old = g.epoch();
    g.advance_epoch();
    assert!(g.hold_receive(old).is_none());
    assert_eq!(g.budgets().1, 5);
    assert!(g.hold_receive(g.epoch()).is_some());
}

#[test]
fn eight_threads_taking_both_budgets_never_hold_more_than_five_of_either() {
    let (g, _) = guard();
    let (send_now, send_max) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
    let (recv_now, recv_max) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let g = g.clone();
            let (sn, sm, rn, rm) = (
                send_now.clone(),
                send_max.clone(),
                recv_now.clone(),
                recv_max.clone(),
            );
            std::thread::spawn(move || {
                for _ in 0..2000 {
                    let send = g.try_send_lease();
                    let recv = g.hold_receive(g.epoch());
                    if send.is_some() {
                        sm.fetch_max(sn.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    }
                    if recv.is_some() {
                        rm.fetch_max(rn.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    }
                    std::thread::yield_now();
                    if send.is_some() {
                        sn.fetch_sub(1, Ordering::SeqCst);
                    }
                    if recv.is_some() {
                        rn.fetch_sub(1, Ordering::SeqCst);
                    }
                    drop((send, recv));
                }
            })
        })
        .collect();
    for h in handles {
        h.join().expect("worker");
    }
    assert!(
        send_max.load(Ordering::SeqCst) <= 5,
        "at most 5 send leases at once"
    );
    assert!(
        recv_max.load(Ordering::SeqCst) <= 5,
        "at most 5 receive holds at once"
    );
    assert_eq!(
        counts(&g),
        ((5, 0), (5, 0)),
        "every lease settled exactly once"
    );
}

#[test]
fn eight_threads_on_one_budget_never_exceed_five_holds() {
    let (g, _) = guard();
    let now = Arc::new(AtomicU32::new(0));
    let max = Arc::new(AtomicU32::new(0));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let (g, now, max) = (g.clone(), now.clone(), max.clone());
            std::thread::spawn(move || {
                for _ in 0..2000 {
                    if let Some(l) = g.hold_receive(g.epoch()) {
                        let c = now.fetch_add(1, Ordering::SeqCst) + 1;
                        max.fetch_max(c, Ordering::SeqCst);
                        std::thread::yield_now();
                        now.fetch_sub(1, Ordering::SeqCst);
                        drop(l);
                    }
                }
            })
        })
        .collect();
    for h in handles {
        h.join().expect("worker");
    }
    assert!(max.load(Ordering::SeqCst) <= 5);
    assert_eq!(g.budgets().1, 5);
}

#[test]
fn dropping_the_last_guard_frees_the_state_and_a_late_lease_settles_into_nothing() {
    let (g, _) = guard();
    let weak = Arc::downgrade(&g.inner);
    let clone = g.clone();
    let lease = g.try_send_lease().expect("budget");
    let mut hold = g.hold_receive(g.epoch()).expect("budget");
    drop(g);
    assert!(weak.upgrade().is_some(), "a clone keeps the state");
    drop(clone);
    assert!(
        weak.upgrade().is_none(),
        "leases do not keep a deleted project's state alive"
    );
    // Settling after deletion goes nowhere and must not panic.
    hold.msg2_write_started();
    drop(hold);
    lease.spend();
}

#[test]
fn a_poisoned_lock_does_not_make_a_drop_panic() {
    let (g, _) = guard();
    let lease = g.try_send_lease().expect("budget");
    let inner = g.inner.clone();
    let _ = catch_unwind(AssertUnwindSafe(move || {
        let _lock = inner.lock().unwrap();
        panic!("poison the guard lock");
    }));
    assert!(g.inner.is_poisoned());
    drop(lease);
    assert_eq!(g.budgets().0, 5);
}
