//! Reserve hints, dial hints, route refusals and the status view (spec 5.4, 5.7).

use super::backoff_tests::{HOUR, SEC, ip_n};
use super::*;
use noriba_messaging::handshake::{HandshakeError, HandshakeFailure, PendingTicket, Stage};
use noriba_messaging::route::{IfaceV4, RouteError};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;
use zeroize::Zeroizing;

const OWN: InstanceId = [0x0F; 16];
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const IP: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 20);

fn guard() -> (ProjectGuard, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new());
    let g = ProjectGuard::new(clock.clone());
    g.set_own_instance(OWN);
    (g, clock)
}

fn peer(n: u8) -> InstanceId {
    [n; 16]
}

fn ifaces() -> Vec<IfaceV4> {
    vec![IfaceV4 {
        ip: Ipv4Addr::new(192, 168, 1, 10),
        prefix: 24,
    }]
}

fn cpace(g: &ProjectGuard, ip: Ipv4Addr) {
    g.on_responder_end(g.epoch(), ip, Ok(()));
}

fn mirror(g: &ProjectGuard, p: u8, ip: Ipv4Addr, alive: bool) {
    g.mirror_alive(g.epoch(), peer(p), ip, alive);
}

// ---------- reserve hints ----------

#[test]
fn a_hint_lives_while_a_mirror_with_that_ip_is_alive_and_a_day_after_its_end() {
    let (g, clock) = guard();
    cpace(&g, IP);
    mirror(&g, 2, IP, true);
    clock.advance(3 * DAY);
    assert!(
        g.is_reserve_hinted(IP),
        "a long-running mirror keeps its hint"
    );
    mirror(&g, 2, IP, false);
    clock.advance(DAY - SEC);
    assert!(g.is_reserve_hinted(IP), "24 h run from the mirror's end");
    clock.advance(SEC);
    assert!(!g.is_reserve_hinted(IP));
}

#[test]
fn a_hint_without_a_mirror_ends_a_day_after_its_cpace_and_a_new_cpace_renews_it() {
    let (g, clock) = guard();
    cpace(&g, IP);
    clock.advance(20 * HOUR);
    cpace(&g, IP);
    clock.advance(DAY - SEC);
    assert!(g.is_reserve_hinted(IP), "24 h after the later CPace");
    clock.advance(SEC);
    assert!(!g.is_reserve_hinted(IP));
}

#[test]
fn the_later_of_the_last_mirror_end_and_the_last_cpace_decides() {
    // The mirror ends after the CPace: its end counts.
    let (g, clock) = guard();
    cpace(&g, IP);
    mirror(&g, 2, IP, true);
    clock.advance(10 * HOUR);
    mirror(&g, 2, IP, false);
    clock.advance(DAY - SEC);
    assert!(g.is_reserve_hinted(IP));
    clock.advance(SEC);
    assert!(!g.is_reserve_hinted(IP));

    // The CPace is after the mirror's end: the CPace counts.
    let (g, clock) = guard();
    cpace(&g, IP);
    mirror(&g, 2, IP, true);
    clock.advance(HOUR);
    mirror(&g, 2, IP, false);
    clock.advance(20 * HOUR);
    cpace(&g, IP);
    clock.advance(DAY - SEC);
    assert!(g.is_reserve_hinted(IP));
    clock.advance(SEC);
    assert!(!g.is_reserve_hinted(IP));
}

#[test]
fn the_hint_stays_while_any_of_several_mirrors_with_the_ip_lives() {
    let (g, clock) = guard();
    cpace(&g, IP);
    mirror(&g, 2, IP, true);
    mirror(&g, 3, IP, true);
    mirror(&g, 2, IP, false);
    clock.advance(2 * DAY);
    assert!(g.is_reserve_hinted(IP), "the second mirror is still alive");
    mirror(&g, 3, IP, false);
    clock.advance(DAY);
    assert!(!g.is_reserve_hinted(IP));
}

#[test]
fn an_expired_hint_is_never_revived_by_a_mirror() {
    let (g, clock) = guard();
    cpace(&g, IP);
    clock.advance(DAY + SEC);
    // A mirror starts after the hint ran out: only a new CPace makes a new hint.
    mirror(&g, 2, IP, true);
    assert!(g.mirror_alive_ip(IP));
    assert!(
        !g.is_reserve_hinted(IP),
        "a mirror start does not bring an expired hint back"
    );
    mirror(&g, 2, IP, false);
    assert!(!g.is_reserve_hinted(IP));
    cpace(&g, IP);
    assert!(g.is_reserve_hinted(IP), "a new CPace makes a new one");
}

#[test]
fn a_mirror_with_an_ip_that_never_had_a_cpace_makes_no_hint() {
    let (g, _clock) = guard();
    mirror(&g, 2, IP, true);
    mirror(&g, 2, IP, false);
    assert!(!g.is_reserve_hinted(IP));
}

#[test]
fn a_hint_belongs_to_one_ip() {
    let (g, clock) = guard();
    let other = Ipv4Addr::new(192, 168, 1, 21);
    cpace(&g, IP);
    mirror(&g, 3, other, true);
    clock.advance(2 * DAY);
    assert!(
        !g.is_reserve_hinted(IP),
        "a mirror with another IP keeps nothing"
    );
    assert!(!g.is_reserve_hinted(other));
}

#[test]
fn a_full_hint_table_drops_the_oldest_hint_without_a_live_mirror() {
    let (g, clock) = guard();
    for n in 0..128 {
        cpace(&g, ip_n(n));
        clock.advance(SEC);
    }
    mirror(&g, 2, ip_n(0), true); // the oldest hint has a live mirror
    cpace(&g, ip_n(1000));
    assert!(g.is_reserve_hinted(ip_n(1000)));
    assert!(
        g.is_reserve_hinted(ip_n(0)),
        "a live mirror's hint is not dropped"
    );
    assert!(
        !g.is_reserve_hinted(ip_n(1)),
        "the oldest one without a live mirror goes"
    );
    assert!(g.is_reserve_hinted(ip_n(2)));
    assert_eq!(g.status().reserve_hints, 128);
}

#[test]
fn expired_hints_leave_a_full_table_before_a_live_one_does() {
    let (g, clock) = guard();
    for n in 0..128 {
        cpace(&g, ip_n(n));
    }
    clock.advance(DAY - SEC);
    cpace(&g, ip_n(5)); // renewed
    clock.advance(SEC); // the other 127 run out now
    cpace(&g, ip_n(1000));
    assert!(g.is_reserve_hinted(ip_n(5)));
    assert!(g.is_reserve_hinted(ip_n(1000)));
    assert_eq!(g.status().reserve_hints, 2);
}

#[test]
fn a_sweep_removes_expired_hints() {
    let (g, clock) = guard();
    cpace(&g, IP);
    clock.advance(DAY);
    // `status` expires hints itself, so the raw count is what tells the sweep's work.
    assert_eq!(g.reserve_hints_unexpired(), 1, "expired but not yet swept");
    g.sweep();
    assert_eq!(g.reserve_hints_unexpired(), 0);
}

// ---------- dial hints ----------

#[test]
fn a_dial_hint_is_kept_for_an_in_scope_ip_and_a_real_port() {
    let (g, _clock) = guard();
    g.add_dial_hint(g.epoch(), peer(2), IP, 5000, &ifaces());
    assert_eq!(g.dial_hints(), vec![(peer(2), SocketAddrV4::new(IP, 5000))]);
}

#[test]
fn a_dial_hint_with_port_zero_is_ignored() {
    let (g, _clock) = guard();
    g.add_dial_hint(g.epoch(), peer(2), IP, 0, &ifaces());
    assert!(g.dial_hints().is_empty());
}

#[test]
fn a_dial_hint_outside_the_dial_scope_is_ignored() {
    let (g, _clock) = guard();
    for ip in [
        Ipv4Addr::new(8, 8, 8, 8),
        Ipv4Addr::new(10, 1, 1, 1),
        Ipv4Addr::new(192, 168, 1, 255), // the subnet's broadcast address
        Ipv4Addr::new(224, 0, 0, 251),
        Ipv4Addr::new(0, 0, 0, 5),
    ] {
        g.add_dial_hint(g.epoch(), peer(2), ip, 5000, &ifaces());
    }
    assert!(g.dial_hints().is_empty());
    // With no interface at all, nothing but the own PC is in scope.
    g.add_dial_hint(g.epoch(), peer(2), IP, 5000, &[]);
    assert!(g.dial_hints().is_empty());
}

#[test]
fn a_dial_hint_of_a_stale_epoch_is_ignored() {
    let (g, _clock) = guard();
    let old = g.epoch();
    g.advance_epoch();
    g.add_dial_hint(old, peer(2), IP, 5000, &ifaces());
    assert!(g.dial_hints().is_empty());
}

#[test]
fn at_most_four_dial_hints_per_peer_and_the_oldest_goes() {
    let (g, _clock) = guard();
    for port in 5000..5006 {
        g.add_dial_hint(g.epoch(), peer(2), IP, port, &ifaces());
    }
    g.add_dial_hint(g.epoch(), peer(3), IP, 6000, &ifaces());
    let hints = g.dial_hints();
    let ports: Vec<u16> = hints
        .iter()
        .filter(|(p, _)| *p == peer(2))
        .map(|(_, a)| a.port())
        .collect();
    assert_eq!(
        ports,
        vec![5005, 5004, 5003, 5002],
        "newest first, 5000 and 5001 are gone"
    );
    assert_eq!(hints.len(), 5, "the other peer's hint is untouched");
}

#[test]
fn a_repeated_dial_hint_is_one_entry_and_counts_as_the_newest() {
    let (g, _clock) = guard();
    for port in 5000..5004 {
        g.add_dial_hint(g.epoch(), peer(2), IP, port, &ifaces());
    }
    g.add_dial_hint(g.epoch(), peer(2), IP, 5000, &ifaces()); // renewed, not a 5th entry
    g.add_dial_hint(g.epoch(), peer(2), IP, 5004, &ifaces()); // now the oldest (5001) goes
    let ports: Vec<u16> = g.dial_hints().iter().map(|(_, a)| a.port()).collect();
    assert_eq!(ports, vec![5004, 5000, 5003, 5002]);
}

#[test]
fn the_dial_hint_table_is_capped_per_project() {
    let (g, _clock) = guard();
    for n in 0..129u8 {
        g.add_dial_hint(g.epoch(), peer(n), IP, 5000, &ifaces());
    }
    let hints = g.dial_hints();
    assert_eq!(hints.len(), 128);
    assert!(!hints.iter().any(|(p, _)| *p == peer(0)), "the oldest goes");
}

fn install(g: &ProjectGuard, p: u8) {
    g.install_ticket(PendingTicket {
        id: [p; 16],
        secret: Zeroizing::new([p | 0x80; 32]),
        peer: peer(p),
        epoch: g.epoch(),
    });
}

#[test]
fn a_dial_hint_never_overwrites_another_peers_verified_listener() {
    let (g, _clock) = guard();
    let x = SocketAddrV4::new(IP, 5000);
    install(&g, 2);
    g.record_verified_listener(g.epoch(), peer(2), x);
    g.add_dial_hint(g.epoch(), peer(3), IP, 5000, &ifaces());
    assert!(
        g.dial_hints().is_empty(),
        "peer 3 cannot claim peer 2's verified address"
    );
    // The verified peer itself, and other addresses, are fine.
    g.add_dial_hint(g.epoch(), peer(2), IP, 5000, &ifaces());
    g.add_dial_hint(g.epoch(), peer(3), IP, 5001, &ifaces());
    assert_eq!(g.dial_hints().len(), 2);
}

#[test]
fn a_peer_verified_at_an_address_may_hint_it_although_an_older_peer_is_listed_first() {
    let (g, _clock) = guard();
    let x = SocketAddrV4::new(IP, 5000);
    install(&g, 2);
    install(&g, 3);
    install(&g, 4);
    g.record_verified_listener(g.epoch(), peer(2), x);
    g.record_verified_listener(g.epoch(), peer(3), x);
    g.add_dial_hint(g.epoch(), peer(3), IP, 5000, &ifaces());
    assert_eq!(
        g.dial_hints(),
        vec![(peer(3), x)],
        "peer 3 is itself listed at x"
    );
    g.add_dial_hint(g.epoch(), peer(4), IP, 5000, &ifaces());
    assert_eq!(g.dial_hints().len(), 1, "peer 4 is not, and others are");
}

#[test]
fn a_new_instance_proving_an_address_drops_older_hints_there() {
    let (g, _clock) = guard();
    let x = SocketAddrV4::new(IP, 5000);
    let y = SocketAddrV4::new(IP, 5001);
    g.add_dial_hint(g.epoch(), peer(2), IP, 5000, &ifaces());
    g.add_dial_hint(g.epoch(), peer(3), IP, 5000, &ifaces());
    g.add_dial_hint(g.epoch(), peer(2), IP, 5001, &ifaces());
    g.add_dial_hint(g.epoch(), peer(4), IP, 5000, &ifaces());
    install(&g, 4);
    g.record_verified_listener(g.epoch(), peer(4), x);
    let mut hints = g.dial_hints();
    hints.sort();
    assert_eq!(
        hints,
        vec![(peer(2), y), (peer(4), x)],
        "peers 2 and 3 lose x; y and peer 4's own stay"
    );
}

#[test]
fn a_stale_proof_of_an_address_drops_no_hint() {
    let (g, _clock) = guard();
    g.add_dial_hint(g.epoch(), peer(2), IP, 5000, &ifaces());
    let old = g.epoch();
    g.record_verified_listener(old.wrapping_sub(1), peer(4), SocketAddrV4::new(IP, 5000));
    assert_eq!(g.dial_hints().len(), 1);
}

#[test]
fn an_epoch_advance_clears_the_dial_hints() {
    let (g, _clock) = guard();
    g.add_dial_hint(g.epoch(), peer(2), IP, 5000, &ifaces());
    g.advance_epoch();
    assert!(g.dial_hints().is_empty());
}

// ---------- route refusals and the status view ----------

#[test]
fn the_last_route_refusal_per_address_is_kept() {
    let (g, _clock) = guard();
    let a = SocketAddrV4::new(IP, 5000);
    let b = SocketAddrV4::new(IP, 5001);
    g.record_route_refusal(g.epoch(), a, RouteError::LeavesLan);
    g.record_route_refusal(g.epoch(), b, RouteError::InterfacesUnavailable);
    g.record_route_refusal(g.epoch(), a, RouteError::SourceChanged);
    assert_eq!(
        g.status().route_refusals,
        vec![
            (a, RouteError::SourceChanged),
            (b, RouteError::InterfacesUnavailable)
        ]
    );
}

#[test]
fn the_route_refusal_table_is_capped_at_256_and_drops_the_oldest() {
    let (g, _clock) = guard();
    for n in 0..257u16 {
        g.record_route_refusal(
            g.epoch(),
            SocketAddrV4::new(IP, 10_000 + n),
            RouteError::LeavesLan,
        );
    }
    let all = g.status().route_refusals;
    assert_eq!(all.len(), 256);
    assert!(
        !all.iter().any(|(a, _)| a.port() == 10_000),
        "the oldest goes"
    );
    // A refresh of an address already held drops nothing.
    g.record_route_refusal(
        g.epoch(),
        SocketAddrV4::new(IP, 10_001),
        RouteError::SourceChanged,
    );
    assert_eq!(g.status().route_refusals.len(), 256);
}

#[test]
fn epoch_discards_add_up_and_survive_an_epoch_advance() {
    let (g, _clock) = guard();
    assert_eq!(g.status().epoch_discards, 0);
    g.add_epoch_discards(3);
    g.add_epoch_discards(2);
    g.add_epoch_discards(0);
    g.advance_epoch();
    assert_eq!(g.status().epoch_discards, 5);
}

#[test]
fn the_status_shows_counts_and_paused_addresses_with_their_resume_times() {
    let (g, clock) = guard();
    let wall = clock.wall();
    let fail = |error, ticketed| {
        Err(HandshakeFailure {
            error,
            ticketed,
            stage: Stage::AfterMsg1,
            tags_verified: false,
        })
    };
    let b = SocketAddrV4::new(IP, 5001);
    let a = SocketAddrV4::new(IP, 5000);
    g.on_initiator_end(g.epoch(), b, fail(HandshakeError::BadTag, false), false);
    clock.advance(10 * SEC);
    g.on_responder_end(g.epoch(), ip_n(1), fail(HandshakeError::BadTag, false));
    g.on_responder_end(g.epoch(), ip_n(2), fail(HandshakeError::Abandoned, false));
    g.on_responder_end(g.epoch(), ip_n(3), Ok(()));
    g.on_initiator_end(g.epoch(), a, fail(HandshakeError::BadTag, false), false);
    g.on_initiator_end(
        g.epoch(),
        SocketAddrV4::new(IP, 5002),
        fail(HandshakeError::BadTag, true),
        false,
    );
    g.add_dial_hint(g.epoch(), peer(2), IP, 5000, &ifaces());
    let s = g.status();
    assert_eq!(s.epoch, g.epoch());
    assert_eq!(s.source_backoffs, 2);
    assert_eq!(s.address_backoffs, 1);
    assert_eq!(s.reserve_hints, 1);
    assert_eq!(s.dial_hints, 1);
    assert_eq!(
        s.paused,
        vec![(a, wall + 10 * SEC + HOUR), (b, wall + HOUR)]
    );
    // Backoffs that ran out are no longer counted.
    clock.advance(HOUR);
    let s = g.status();
    assert_eq!((s.source_backoffs, s.address_backoffs), (0, 0));
}
