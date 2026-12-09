//! ReplayWindow and OfferExt behaviour (#357, spec 5.2 "再送の防止").

use super::*;

#[test]
fn offer_ext_round_trips_with_a_big_endian_counter() {
    let e = OfferExt {
        ticket_id: [9; 16],
        counter: 0x0102030405060708,
        proof: [3; 32],
    };
    let b = e.encode();
    assert_eq!(b.len(), OFFER_EXT_LEN);
    assert_eq!(&b[..16], &[9; 16]);
    assert_eq!(&b[16..24], &[1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(&b[24..], &[3; 32]);
    let d = OfferExt::decode(&b);
    assert_eq!(
        (d.ticket_id, d.counter, d.proof),
        (e.ticket_id, e.counter, e.proof)
    );
}

#[test]
fn zero_is_never_accepted() {
    let mut w = ReplayWindow::default();
    assert!(!w.check(0));
    assert!(!w.accept(0));
    assert!(w.accept(1));
    assert!(!w.accept(0));
}

#[test]
fn the_first_64_numbers_are_accepted_once_in_any_order() {
    let mut order: Vec<u64> = (1..=64).collect();
    // A fixed shuffle: stride 37 is coprime with 64, so it visits every number once.
    order = (0..64).map(|i| order[(i * 37) % 64]).collect();
    let mut w = ReplayWindow::default();
    for n in &order {
        assert!(w.check(*n), "{n} fresh");
        assert!(w.accept(*n), "{n} accepted");
    }
    for n in 1..=64 {
        assert!(!w.check(n), "{n} duplicate");
        assert!(!w.accept(n), "{n} duplicate");
    }
}

#[test]
fn a_number_that_fell_out_of_the_window_is_rejected() {
    let mut w = ReplayWindow::default();
    assert!(w.accept(200));
    assert!(!w.accept(136), "200 - 64");
    assert!(!w.check(136));
    assert!(w.check(137), "200 - 63 is the oldest still inside");
    assert!(w.accept(137));
    assert!(!w.accept(137));
    assert!(!w.accept(200));
}

#[test]
fn a_jump_of_64_or_more_clears_every_mark() {
    let mut w = ReplayWindow::default();
    for n in [1, 2, 3, 10] {
        assert!(w.accept(n));
    }
    assert!(w.accept(74), "jump of exactly 64 from 10");
    assert!(!w.check(10), "74 - 64 is outside the window");
    // Every number of the new window except the new high is unmarked (65, 66, 67 are where a wrapped shift
    // of the old marks 1, 2, 3 would land).
    for n in 11..=73 {
        assert!(w.check(n), "{n} must be unmarked after the jump");
    }
    assert!(!w.check(74), "the new high is marked");
    for n in [65, 66, 67] {
        assert!(w.accept(n), "{n}");
        assert!(!w.accept(n), "{n} once");
    }
}

#[test]
fn a_much_larger_jump_clears_every_mark_too() {
    let mut w = ReplayWindow::default();
    for n in [1, 2, 3, 10] {
        assert!(w.accept(n));
    }
    assert!(w.accept(1000));
    for n in 1..937 {
        assert!(!w.check(n), "{n} is far outside the window");
    }
    for n in 937..1000 {
        assert!(w.check(n), "{n} must be unmarked after the jump");
    }
    assert!(!w.check(1000));
    assert_eq!(w.bits, 1);
}

#[test]
fn a_shift_of_exactly_63_keeps_the_old_high_marked() {
    let mut w = ReplayWindow::default();
    assert!(w.accept(1));
    assert!(w.accept(64), "shift of 63");
    assert!(
        !w.check(1),
        "the old high sits at the oldest bit and stays marked"
    );
    for n in 2..64 {
        assert!(w.check(n), "{n}");
    }
    assert!(!w.check(64));
    assert!(w.accept(65), "shift of 1 pushes number 1 out");
    assert!(!w.check(1), "now outside the window");
    assert!(!w.check(64), "still marked");
}

#[test]
fn a_small_jump_keeps_the_marks_shifted() {
    let mut w = ReplayWindow::default();
    assert!(w.accept(5));
    assert!(w.accept(7));
    assert!(!w.check(5));
    assert!(!w.check(7));
    assert!(w.check(6));
}

#[test]
fn check_never_mutates() {
    let mut w = ReplayWindow::default();
    assert!(w.accept(10));
    let before = w.clone();
    for n in [0, 1, 9, 10, 11, 500, u64::MAX] {
        let _ = w.check(n);
        assert_eq!((w.high, w.bits), (before.high, before.bits));
    }
    assert!(w.check(11));
    assert!(w.accept(11));
}

#[test]
fn the_largest_number_is_handled() {
    let mut w = ReplayWindow::default();
    assert!(w.accept(u64::MAX));
    assert!(!w.accept(u64::MAX));
    assert!(w.accept(u64::MAX - 1));
}
