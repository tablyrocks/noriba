//! Tickets, replay windows, used marks, mirror-bound expiry and verified listeners (spec 5.2 "合い鍵", 5.7).

use super::*;
use noriba_messaging::handshake::PendingTicket;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;
use zeroize::Zeroizing;

const OWN: InstanceId = [0x0F; 16];
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

fn guard() -> (ProjectGuard, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new());
    let g = ProjectGuard::new(clock.clone());
    g.set_own_instance(OWN);
    (g, clock)
}

fn peer(n: u8) -> InstanceId {
    [n; 16]
}

/// A ticket id from two numbers, so tests can name them (`tid(peer, k)`).
fn tid(p: u8, k: u8) -> [u8; 16] {
    let mut id = [0u8; 16];
    id[0] = p;
    id[1] = k;
    id
}

/// Never zero and distinct per ticket, so a copy that lost or zeroed its secret is visible.
fn secret_of(p: u8, k: u8) -> [u8; 32] {
    [p.wrapping_mul(16) | k | 0x80; 32]
}

fn pending(g: &ProjectGuard, p: u8, k: u8) -> PendingTicket {
    PendingTicket {
        id: tid(p, k),
        secret: Zeroizing::new(secret_of(p, k)),
        peer: peer(p),
        epoch: g.epoch(),
    }
}

fn install(g: &ProjectGuard, p: u8, k: u8) {
    g.install_ticket(pending(g, p, k));
}

fn used(g: &ProjectGuard, p: u8, k: u8) {
    g.mark_used(&tid(p, k), g.epoch());
}

fn live(g: &ProjectGuard, p: u8, alive: bool) {
    g.mirror_alive(g.epoch(), peer(p), Ipv4Addr::new(10, 0, 0, p), alive);
}

fn has(g: &ProjectGuard, p: u8, k: u8) -> bool {
    g.ticket_ids().contains(&tid(p, k))
}

fn addr(port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 5), port)
}

// ---- install ----

#[test]
fn a_ticket_installs_only_for_the_current_epoch_and_with_an_owner() {
    let (g, _) = guard();
    let stale = pending(&g, 1, 1);
    g.advance_epoch();
    g.install_ticket(stale);
    assert!(g.ticket_ids().is_empty(), "an old-epoch ticket is dropped");
    install(&g, 1, 2);
    assert!(has(&g, 1, 2));

    let clock = Arc::new(FakeClock::new());
    let ownerless = ProjectGuard::new(clock);
    ownerless.install_ticket(pending(&ownerless, 1, 1));
    assert!(ownerless.ticket_ids().is_empty(), "no owner, no ticket");
}

#[test]
fn installing_the_same_id_twice_keeps_one_ticket() {
    let (g, _) = guard();
    install(&g, 1, 1);
    install(&g, 1, 1);
    assert_eq!(g.ticket_ids(), vec![tid(1, 1)]);
}

// ---- per-peer limit ----

#[test]
fn the_fifth_ticket_of_a_peer_evicts_its_oldest_unused_one_not_its_oldest() {
    let (g, _) = guard();
    for k in 1..=4 {
        install(&g, 1, k);
    }
    used(&g, 1, 1); // the oldest is used, the second is the oldest without a mark
    install(&g, 1, 5);
    assert_eq!(
        g.ticket_ids(),
        vec![tid(1, 1), tid(1, 3), tid(1, 4), tid(1, 5)]
    );
}

#[test]
fn an_unused_ticket_goes_before_an_older_used_one_that_is_not_the_newest_used() {
    let (g, _) = guard();
    for k in 1..=4 {
        install(&g, 1, k);
    }
    used(&g, 1, 1); // used, oldest, but not the newest used ...
    used(&g, 1, 2); // ... (1, 2) is, so (1, 1) is evictable and still must outlive the unused ones
    install(&g, 1, 5);
    assert_eq!(
        g.ticket_ids(),
        vec![tid(1, 1), tid(1, 2), tid(1, 4), tid(1, 5)]
    );
}

#[test]
fn when_all_are_used_the_oldest_goes_and_the_newest_used_stays() {
    let (g, _) = guard();
    for k in 1..=4 {
        install(&g, 1, k);
        used(&g, 1, k);
    }
    install(&g, 1, 5);
    assert_eq!(
        g.ticket_ids(),
        vec![tid(1, 2), tid(1, 3), tid(1, 4), tid(1, 5)]
    );
}

#[test]
fn the_newest_used_ticket_survives_even_when_unused_ones_are_newer() {
    let (g, _) = guard();
    for k in 1..=4 {
        install(&g, 1, k);
    }
    used(&g, 1, 1);
    install(&g, 1, 5);
    install(&g, 1, 6);
    install(&g, 1, 7);
    install(&g, 1, 8);
    assert!(
        has(&g, 1, 1),
        "the only used ticket outlives four newer unused ones"
    );
    assert_eq!(g.ticket_ids().len(), 4);
}

#[test]
fn another_peers_tickets_do_not_count_against_the_per_peer_limit() {
    let (g, _) = guard();
    for k in 1..=4 {
        install(&g, 1, k);
    }
    install(&g, 2, 1);
    assert_eq!(g.ticket_ids().len(), 5);
    assert!(has(&g, 1, 1));
}

// ---- project limit ----

/// 32 live peers then 32 not-live peers, two tickets each, oldest first: 128 tickets.
fn full_project() -> ProjectGuard {
    let (g, _) = guard();
    for p in 0..64u8 {
        for k in 1..=2 {
            install(&g, p, k);
        }
        if p < 32 {
            live(&g, p, true);
        }
    }
    assert_eq!(g.ticket_ids().len(), 128);
    g
}

#[test]
fn the_project_limit_evicts_the_oldest_of_a_not_live_peer_first() {
    let g = full_project();
    install(&g, 100, 1);
    assert!(has(&g, 100, 1));
    assert!(!has(&g, 32, 1), "the oldest ticket of a not-live peer went");
    assert!(
        has(&g, 0, 1),
        "the globally oldest ticket (a live peer's) stayed"
    );
    assert_eq!(g.ticket_ids().len(), 128);
}

#[test]
fn the_project_limit_never_takes_a_peers_newest_used_ticket() {
    let g = full_project();
    used(&g, 32, 1); // the oldest not-live ticket is now that peer's newest used one
    install(&g, 100, 1);
    assert!(has(&g, 32, 1), "protected");
    assert!(
        !has(&g, 32, 2),
        "the next oldest not-live ticket went instead"
    );
}

#[test]
fn with_only_live_peers_the_project_limit_takes_the_oldest_unused_ticket() {
    let (g, _) = guard();
    for p in 0..64u8 {
        for k in 1..=2 {
            install(&g, p, k);
        }
        live(&g, p, true);
    }
    used(&g, 0, 1);
    used(&g, 0, 2); // both used: (0,1) is the oldest ticket but not unused
    install(&g, 100, 1);
    assert!(
        has(&g, 0, 1),
        "a live peer's used ticket is not taken in step (2)"
    );
    assert!(has(&g, 0, 2));
    assert!(
        !has(&g, 1, 1),
        "the oldest unused ticket of a live peer went"
    );
}

#[test]
fn when_nothing_can_be_evicted_the_new_ticket_is_dropped() {
    let (g, _) = guard();
    for p in 0..64u8 {
        for k in 1..=2 {
            install(&g, p, k);
            used(&g, p, k);
        }
        live(&g, p, true);
    }
    let before = g.ticket_ids();
    install(&g, 100, 1);
    assert_eq!(
        g.ticket_ids(),
        before,
        "nothing evictable: the new ticket is the one dropped"
    );
}

// ---- expiry ----

#[test]
fn no_expiry_while_a_mirror_is_alive_and_24_hours_after_the_last_one_ends() {
    let (g, clock) = guard();
    install(&g, 1, 1);
    live(&g, 1, true);
    clock.advance(DAY * 3);
    g.sweep();
    assert!(has(&g, 1, 1), "alive: never expires");
    live(&g, 1, false);
    clock.advance(DAY - Duration::from_secs(1));
    assert!(g.ticket_for_offer(&tid(1, 1), &peer(1)).is_some());
    clock.advance(Duration::from_secs(1));
    assert!(
        g.ticket_for_offer(&tid(1, 1), &peer(1)).is_none(),
        "checked on lookup"
    );
    assert!(g.ticket_ids().is_empty(), "removed at once");
}

#[test]
fn the_sweep_removes_an_expired_ticket() {
    let (g, clock) = guard();
    install(&g, 1, 1);
    clock.advance(DAY);
    g.sweep();
    assert!(
        g.ticket_ids().is_empty(),
        "no mirror ever: 24 h from install"
    );
}

#[test]
fn a_clock_moved_back_after_removal_does_not_revive_a_ticket() {
    let (g, clock) = guard();
    install(&g, 1, 1);
    clock.advance(DAY);
    g.sweep();
    clock.rewind_wall(DAY * 2);
    assert!(g.ticket_for_offer(&tid(1, 1), &peer(1)).is_none());
    g.sweep();
    assert!(g.ticket_ids().is_empty());
}

#[test]
fn a_clock_moved_back_before_removal_only_lets_a_ticket_live_longer() {
    let (g, clock) = guard();
    install(&g, 1, 1);
    clock.advance(Duration::from_secs(20 * 3600));
    clock.rewind_wall(Duration::from_secs(10 * 3600));
    clock.advance(Duration::from_secs(13 * 3600)); // wall: 23 h after the start
    assert!(g.ticket_for_offer(&tid(1, 1), &peer(1)).is_some());
    clock.advance(Duration::from_secs(3600));
    assert!(g.ticket_for_offer(&tid(1, 1), &peer(1)).is_none());
}

#[test]
fn a_new_mirror_restarts_the_clock_and_the_count_is_per_connection() {
    let (g, clock) = guard();
    install(&g, 1, 1);
    g.mirror_alive(g.epoch(), peer(1), Ipv4Addr::new(10, 0, 0, 1), true);
    g.mirror_alive(g.epoch(), peer(1), Ipv4Addr::new(10, 0, 0, 2), true);
    g.mirror_alive(g.epoch(), peer(1), Ipv4Addr::new(10, 0, 0, 1), false);
    clock.advance(DAY * 2);
    assert!(has(&g, 1, 1), "one connection is still alive");
    g.mirror_alive(g.epoch(), peer(1), Ipv4Addr::new(10, 0, 0, 2), false);
    clock.advance(DAY - Duration::from_secs(1));
    g.sweep();
    assert!(has(&g, 1, 1));
    live(&g, 1, true); // back before the deadline: no deadline any more
    clock.advance(DAY * 5);
    g.sweep();
    assert!(has(&g, 1, 1));
}

#[test]
fn an_expired_ticket_is_not_accepted() {
    let (g, clock) = guard();
    install(&g, 1, 1);
    clock.advance(DAY);
    assert!(!g.accept_offer(&tid(1, 1), g.epoch(), 1));
}

#[test]
fn mirror_counts_per_ip_are_kept_and_stale_epochs_ignored() {
    let (g, _) = guard();
    let ip = Ipv4Addr::new(10, 1, 1, 1);
    assert!(!g.mirror_alive_ip(ip));
    g.mirror_alive(g.epoch(), peer(1), ip, true);
    g.mirror_alive(g.epoch(), peer(2), ip, true);
    g.mirror_alive(g.epoch(), peer(1), ip, false);
    assert!(g.mirror_alive_ip(ip));
    g.mirror_alive(g.epoch(), peer(2), ip, false);
    assert!(!g.mirror_alive_ip(ip));
    g.mirror_alive(g.epoch() + 1, peer(1), ip, true);
    assert!(!g.mirror_alive_ip(ip), "a stale epoch changes nothing");
    g.mirror_alive(g.epoch(), peer(1), ip, false);
    g.mirror_alive(g.epoch(), peer(1), ip, true);
    assert!(
        g.mirror_alive_ip(ip),
        "an unmatched end does not push the count below zero"
    );
}

#[test]
fn a_mirror_that_starts_after_the_deadline_does_not_revive_an_unswept_ticket() {
    let (g, clock) = guard();
    install(&g, 1, 1);
    clock.advance(DAY); // expired, but no lookup or sweep has removed it
    live(&g, 1, true);
    assert!(g.ticket_ids().is_empty(), "removed at once, not revived");
    assert!(g.offer_plan(&peer(1)).is_empty());
    clock.advance(DAY * 5);
    g.sweep();
    assert!(g.ticket_ids().is_empty());
}

#[test]
fn a_ticket_made_on_a_live_mirror_does_not_expire_until_24_hours_after_that_mirror_ends() {
    let (g, clock) = guard();
    live(&g, 1, true);
    install(&g, 1, 1); // the usual path: a mirror connection makes the ticket
    clock.advance(DAY * 3);
    g.sweep();
    assert!(has(&g, 1, 1));
    assert_eq!(g.offer_plan(&peer(1)).len(), 1);
    live(&g, 1, false);
    clock.advance(DAY - Duration::from_secs(1));
    assert!(g.ticket_for_offer(&tid(1, 1), &peer(1)).is_some());
    clock.advance(Duration::from_secs(1));
    assert!(g.ticket_for_offer(&tid(1, 1), &peer(1)).is_none());
    g.sweep();
    assert!(g.ticket_ids().is_empty());
}

// ---- owner and epoch ----

#[test]
fn a_changed_own_instance_drops_every_ticket_and_listener_but_the_same_one_does_not() {
    let (g, _) = guard();
    install(&g, 1, 1);
    g.record_verified_listener(g.epoch(), peer(1), addr(7000));
    g.set_own_instance(OWN);
    assert!(has(&g, 1, 1));
    assert_eq!(g.verified_listeners().len(), 1);
    g.set_own_instance([0x10; 16]);
    assert!(g.ticket_ids().is_empty());
    assert!(g.verified_listeners().is_empty());
    install(&g, 1, 2);
    assert!(has(&g, 1, 2), "the new owner can hold tickets again");
}

#[test]
fn an_epoch_change_drops_tickets_listeners_and_mirror_counts() {
    let (g, _) = guard();
    install(&g, 1, 1);
    live(&g, 1, true);
    g.record_verified_listener(g.epoch(), peer(1), addr(7000));
    g.advance_epoch();
    assert!(g.ticket_ids().is_empty());
    assert!(g.verified_listeners().is_empty());
    assert!(!g.mirror_alive_ip(Ipv4Addr::new(10, 0, 0, 1)));
    install(&g, 1, 1);
    assert!(
        g.ticket_for_offer(&tid(1, 1), &peer(1)).is_some(),
        "the owner survives the epoch"
    );
}

// ---- TicketPolicy ----

#[test]
fn ticket_for_offer_copies_the_ticket_with_its_epoch_and_checks_the_peer() {
    let (g, _) = guard();
    install(&g, 1, 1);
    let (copy, epoch) = g.ticket_for_offer(&tid(1, 1), &peer(1)).expect("ticket");
    assert_eq!((copy.id, copy.peer, epoch), (tid(1, 1), peer(1), g.epoch()));
    assert_eq!(*copy.secret, secret_of(1, 1));
    assert!(
        g.ticket_for_offer(&tid(1, 1), &peer(2)).is_none(),
        "another peer's instance"
    );
    assert!(
        g.ticket_for_offer(&tid(1, 9), &peer(1)).is_none(),
        "unknown id"
    );
}

#[test]
fn a_copy_outlives_the_ticket_it_was_taken_from() {
    let (g, _) = guard();
    install(&g, 1, 1);
    let (copy, _) = g.ticket_for_offer(&tid(1, 1), &peer(1)).expect("ticket");
    for k in 2..=5 {
        install(&g, 1, k); // the fifth evicts (1, 1)
    }
    assert!(!has(&g, 1, 1));
    assert_eq!(
        (copy.id, *copy.secret, copy.peer),
        (tid(1, 1), secret_of(1, 1), peer(1))
    );
}

#[test]
fn accept_offer_checks_presence_epoch_and_the_window() {
    let (g, _) = guard();
    install(&g, 1, 1);
    let e = g.epoch();
    assert!(!g.accept_offer(&tid(1, 9), e, 1), "missing id");
    assert!(!g.accept_offer(&tid(1, 1), e + 1, 1), "stale epoch");
    assert!(!g.accept_offer(&tid(1, 1), e, 0), "counter 0");
    assert!(g.accept_offer(&tid(1, 1), e, 100));
    assert!(!g.accept_offer(&tid(1, 1), e, 100), "repeat");
    assert!(!g.accept_offer(&tid(1, 1), e, 36), "older than the window");
    assert!(
        g.accept_offer(&tid(1, 1), e, 37),
        "the oldest number still inside the window"
    );
    assert!(g.accept_offer(&tid(1, 1), e, 101));
}

#[test]
fn a_refused_offer_marks_nothing_used_and_removes_nothing() {
    let (g, _) = guard();
    install(&g, 1, 1);
    install(&g, 1, 2);
    let e = g.epoch();
    assert!(!g.accept_offer(&tid(1, 1), e, 0));
    assert!(!g.accept_offer(&tid(1, 1), e + 1, 5));
    assert!(!g.accept_offer(&tid(1, 7), e, 5));
    assert!(g.ticket_for_offer(&tid(1, 1), &peer(9)).is_none());
    assert_eq!(g.ticket_ids().len(), 2);
    assert!(!g.ticket_used(&tid(1, 1)).expect("present"));
    assert!(!g.ticket_used(&tid(1, 2)).expect("present"));
}

#[test]
fn accept_offer_marks_the_ticket_used_and_that_protects_it() {
    let (g, _) = guard();
    for k in 1..=4 {
        install(&g, 1, k);
    }
    assert!(g.accept_offer(&tid(1, 1), g.epoch(), 1));
    assert_eq!(g.ticket_used(&tid(1, 1)), Some(true));
    install(&g, 1, 5);
    assert!(has(&g, 1, 1), "the responder-side mark protects it as well");
    assert!(!has(&g, 1, 2));
}

#[test]
fn mark_used_is_a_noop_for_an_absent_id_or_a_stale_epoch() {
    let (g, _) = guard();
    install(&g, 1, 1);
    g.mark_used(&tid(1, 9), g.epoch());
    g.mark_used(&tid(1, 1), g.epoch() + 1);
    assert_eq!(g.ticket_ids(), vec![tid(1, 1)]);
    assert_eq!(g.ticket_used(&tid(1, 1)), Some(false));
    g.mark_used(&tid(1, 1), g.epoch());
    assert_eq!(g.ticket_used(&tid(1, 1)), Some(true));
}

#[test]
fn sixteen_threads_racing_one_counter_get_exactly_one_acceptance() {
    let (g, _) = guard();
    install(&g, 1, 1);
    let epoch = g.epoch();
    let barrier = Arc::new(Barrier::new(16));
    let accepted = Arc::new(AtomicUsize::new(0));
    let handles: Vec<_> = (0..16)
        .map(|_| {
            let (g, barrier, accepted) = (g.clone(), barrier.clone(), accepted.clone());
            thread::spawn(move || {
                barrier.wait();
                if g.accept_offer(&tid(1, 1), epoch, 7) {
                    accepted.fetch_add(1, Ordering::SeqCst);
                }
            })
        })
        .collect();
    for h in handles {
        h.join().expect("thread");
    }
    assert_eq!(accepted.load(Ordering::SeqCst), 1);
}

// ---- offer_plan ----

fn plan_ids(g: &ProjectGuard, p: u8) -> Vec<([u8; 16], u64)> {
    g.offer_plan(&peer(p))
        .into_iter()
        .map(|(c, n)| (c.id, n))
        .collect()
}

#[test]
fn the_offer_plan_is_the_newest_used_first_then_the_rest_newest_first() {
    let (g, _) = guard();
    for k in 1..=4 {
        install(&g, 1, k);
    }
    install(&g, 2, 1);
    used(&g, 1, 2);
    used(&g, 1, 3); // the newest used is (1, 3); (1, 2) is used but not the newest
    let ids: Vec<_> = plan_ids(&g, 1).into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, vec![tid(1, 3), tid(1, 4), tid(1, 2), tid(1, 1)]);
    assert!(g.offer_plan(&peer(3)).is_empty());
}

#[test]
fn an_offer_plan_copy_carries_the_tickets_secret() {
    let (g, _) = guard();
    install(&g, 1, 1);
    install(&g, 1, 2);
    let plan = g.offer_plan(&peer(1));
    let secrets: Vec<_> = plan.iter().map(|(c, _)| (c.id, *c.secret)).collect();
    assert_eq!(
        secrets,
        vec![(tid(1, 2), secret_of(1, 2)), (tid(1, 1), secret_of(1, 1))]
    );
}

#[test]
fn each_plan_takes_the_next_counter_of_every_ticket_starting_at_one() {
    let (g, _) = guard();
    install(&g, 1, 1);
    install(&g, 1, 2);
    assert_eq!(plan_ids(&g, 1), vec![(tid(1, 2), 1), (tid(1, 1), 1)]);
    assert_eq!(plan_ids(&g, 1), vec![(tid(1, 2), 2), (tid(1, 1), 2)]);
}

#[test]
fn a_ticket_whose_counter_reached_the_maximum_is_never_offered_and_never_wraps() {
    let (g, _) = guard();
    install(&g, 1, 1);
    install(&g, 1, 2);
    g.set_send_counter(&tid(1, 2), u64::MAX - 1);
    assert_eq!(
        plan_ids(&g, 1),
        vec![(tid(1, 2), u64::MAX - 1), (tid(1, 1), 1)]
    );
    assert_eq!(
        plan_ids(&g, 1),
        vec![(tid(1, 1), 2)],
        "the exhausted ticket is skipped"
    );
    assert_eq!(plan_ids(&g, 1), vec![(tid(1, 1), 3)]);
}

#[test]
fn an_expired_ticket_is_left_out_of_the_plan() {
    let (g, clock) = guard();
    install(&g, 1, 1);
    clock.advance(DAY);
    assert!(g.offer_plan(&peer(1)).is_empty());
}

#[test]
fn sixteen_concurrent_plans_never_share_a_counter() {
    let (g, _) = guard();
    install(&g, 1, 1);
    let barrier = Arc::new(Barrier::new(16));
    let handles: Vec<_> = (0..16)
        .map(|_| {
            let (g, barrier) = (g.clone(), barrier.clone());
            thread::spawn(move || {
                barrier.wait();
                plan_ids(&g, 1)
            })
        })
        .collect();
    let mut counters: Vec<u64> = handles
        .into_iter()
        .flat_map(|h| h.join().expect("thread"))
        .map(|(_, n)| n)
        .collect();
    counters.sort_unstable();
    assert_eq!(counters, (1..=16).collect::<Vec<u64>>());
}

// ---- verified listeners ----

#[test]
fn a_verified_listener_needs_the_current_epoch_and_a_ticket_of_that_peer() {
    let (g, _) = guard();
    g.record_verified_listener(g.epoch(), peer(1), addr(7000));
    assert!(g.verified_listeners().is_empty(), "no ticket yet");
    install(&g, 1, 1);
    g.record_verified_listener(g.epoch() + 1, peer(1), addr(7001));
    assert!(g.verified_listeners().is_empty(), "stale epoch");
    g.record_verified_listener(g.epoch(), peer(1), addr(7000));
    g.record_verified_listener(g.epoch(), peer(1), addr(7002));
    g.record_verified_listener(g.epoch(), peer(1), addr(7000));
    assert_eq!(
        g.verified_listeners(),
        vec![(peer(1), addr(7000)), (peer(1), addr(7002))],
        "newest first; a repeat refreshes instead of duplicating"
    );
}

#[test]
fn verified_listeners_live_as_long_as_the_peers_tickets_not_the_directory_or_mirrors() {
    let (g, clock) = guard();
    install(&g, 1, 1);
    install(&g, 1, 2);
    live(&g, 1, true);
    g.record_verified_listener(g.epoch(), peer(1), addr(7000));
    live(&g, 1, false); // the last mirror ends: the listener stays (roster / directory removal has no path here)
    assert_eq!(g.verified_listeners().len(), 1);
    clock.advance(DAY - Duration::from_secs(1));
    assert_eq!(g.verified_listeners().len(), 1);
    clock.advance(Duration::from_secs(1));
    assert!(g.verified_listeners().is_empty(), "the last ticket expired");
}

#[test]
fn a_listener_stays_until_the_peers_last_ticket_is_evicted() {
    let (g, _) = guard();
    install(&g, 1, 1);
    g.record_verified_listener(g.epoch(), peer(1), addr(7000));
    install(&g, 2, 1);
    g.record_verified_listener(g.epoch(), peer(2), addr(7100));
    // Fill the project with other peers' unused tickets so peer 1's only ticket is the one evicted.
    live(&g, 2, true);
    for p in 10..137u8 {
        install(&g, p, 1);
        live(&g, p, true);
    }
    assert!(
        !has(&g, 1, 1),
        "peer 1 is not live and its ticket was the oldest of the not-live"
    );
    assert_eq!(g.verified_listeners(), vec![(peer(2), addr(7100))]);
}

#[test]
fn the_verified_listener_cap_evicts_not_live_peers_first_then_the_oldest() {
    let (g, _) = guard();
    for p in 1..=4u8 {
        install(&g, p, 1);
    }
    live(&g, 1, true); // peer 1 holds the oldest entries and is live
    for port in 0..32u16 {
        for p in 1..=4u8 {
            g.record_verified_listener(g.epoch(), peer(p), addr(8000 + u16::from(p) * 100 + port));
        }
    }
    assert_eq!(g.verified_listeners().len(), 128);
    g.record_verified_listener(g.epoch(), peer(1), addr(9999));
    let all = g.verified_listeners();
    assert_eq!(all.len(), 128);
    assert!(
        all.contains(&(peer(1), addr(8100))),
        "the oldest entry is a live peer's: it stays"
    );
    assert!(
        !all.contains(&(peer(2), addr(8200))),
        "the oldest not-live entry went"
    );
    assert!(all.contains(&(peer(1), addr(9999))));
}

#[test]
fn when_every_listener_peer_is_live_the_cap_evicts_the_oldest() {
    let (g, _) = guard();
    for p in 1..=4u8 {
        install(&g, p, 1);
        live(&g, p, true);
    }
    for port in 0..32u16 {
        for p in 1..=4u8 {
            g.record_verified_listener(g.epoch(), peer(p), addr(8000 + u16::from(p) * 100 + port));
        }
    }
    g.record_verified_listener(g.epoch(), peer(4), addr(9999));
    let all = g.verified_listeners();
    assert_eq!(all.len(), 128);
    assert!(!all.contains(&(peer(1), addr(8100))), "the oldest went");
    assert!(all.contains(&(peer(1), addr(8101))));
}

#[test]
fn has_tickets_tells_a_held_peer_without_moving_any_counter() {
    let (g, clock) = guard();
    assert!(!g.has_tickets(&peer(1)));
    install(&g, 1, 1);
    assert!(g.has_tickets(&peer(1)));
    assert!(!g.has_tickets(&peer(2)));
    let before = g.offer_plan(&peer(1)).first().map(|(_, c)| *c);
    for _ in 0..5 {
        assert!(g.has_tickets(&peer(1)));
    }
    let after = g.offer_plan(&peer(1)).first().map(|(_, c)| *c);
    assert_eq!(after, before.map(|c| c + 1), "has_tickets took no counter");
    clock.advance(DAY + Duration::from_secs(1));
    assert!(!g.has_tickets(&peer(1)), "an expired ticket is not held");
    install(&g, 1, 2);
    g.advance_epoch();
    assert!(!g.has_tickets(&peer(1)), "a new epoch clears the tickets");
}
