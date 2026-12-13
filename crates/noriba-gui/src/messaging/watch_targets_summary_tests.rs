//! `WatchTargets::unauthenticated_summary`: the candidate counts behind the footer of `msg list`.

use super::*;
use crate::messaging::guard::{Clock, FakeClock};
use noriba_messaging::handshake::{HandshakeError, HandshakeFailure, PendingTicket, Stage};
use std::net::IpAddr;
use zeroize::Zeroizing;

fn guard() -> (ProjectGuard, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new());
    let g = ProjectGuard::new(clock.clone());
    g.set_own_instance([0x0F; 16]);
    (g, clock)
}

fn a(host: u8, port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, host), port)
}

fn mdns(host: u8, port: u16) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: format!("t_{host}_{port}._noriba._tcp.local."),
        project_tag: "h".into(),
        terminal_id: "t".into(),
        role: "dev".into(),
        host: "host".into(),
        desc: None,
        port,
        addresses: vec![IpAddr::V4(Ipv4Addr::new(192, 168, 1, host))],
    }
}

fn none(_: SocketAddrV4) -> bool {
    false
}

fn stop(g: &ProjectGuard, addr: SocketAddrV4) {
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
}

#[test]
fn candidates_are_counted_once_each_in_the_bucket_that_explains_them() {
    let (g, clock) = guard();
    let mut t = WatchTargets::new();
    let recs: Vec<_> = (1..=4).map(|h| mdns(h, 4000)).collect();
    t.refresh(&[], &g, &recs, &[]);
    assert_eq!(
        t.unauthenticated_summary(&g, &none),
        CandidateSummary {
            total: 4,
            ..Default::default()
        },
        "found but not yet tried: only in the total"
    );

    stop(&g, a(1, 4000));
    let dials = t.next_dials(clock.now(), &g, 0);
    let dialled: Vec<_> = dials.iter().map(|d| d.addr).collect();
    assert!(
        !dialled.contains(&a(1, 4000)),
        "the stopped address is not dialled"
    );
    let s = t.unauthenticated_summary(&g, &none);
    assert_eq!(s.total, 4);
    assert_eq!(s.attempt_stop, 1);
    assert_eq!(s.connecting, dials.len(), "{s:?}");
    assert!(s.connecting >= 1);
    assert_eq!(s.budget_wait, 0, "the budget is not empty");

    drop(dials);
    assert_eq!(
        t.unauthenticated_summary(&g, &none).connecting,
        0,
        "a dial that ended is no longer connecting"
    );
}

#[test]
fn an_empty_send_budget_puts_the_untried_candidates_in_budget_wait() {
    let (g, _clock) = guard();
    g.drain_send_budget();
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[mdns(1, 4000), mdns(2, 4000)], &[]);
    stop(&g, a(2, 4000));
    let s = t.unauthenticated_summary(&g, &none);
    assert_eq!(
        s,
        CandidateSummary {
            total: 2,
            attempt_stop: 1,
            budget_wait: 1,
            connecting: 0
        }
    );
}

#[test]
fn the_summary_takes_no_lease_no_slot_and_no_hourly_right() {
    let (g, clock) = guard();
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[mdns(1, 4000), mdns(2, 4000)], &[]);
    stop(&g, a(1, 4000));
    let before = g.budgets().0;
    for _ in 0..10 {
        let _ = t.unauthenticated_summary(&g, &none);
    }
    assert_eq!(g.budgets().0, before);
    assert_eq!(t.connecting(), 0);
    clock.advance(Duration::from_secs(60 * 60 + 1));
    assert!(
        g.take_hourly_retry(a(1, 4000)),
        "the hourly right is still there"
    );
}

#[test]
fn proven_and_skipped_candidates_are_not_unauthenticated() {
    let (g, _clock) = guard();
    g.install_ticket(PendingTicket {
        id: [1; 16],
        secret: Zeroizing::new([0x81; 32]),
        peer: [1; 16],
        epoch: g.epoch(),
    });
    g.record_verified_listener(g.epoch(), [1; 16], a(5, 4000));
    let row = DirectoryRow {
        instance: [2; 16],
        session: 1,
        live: true,
        host: "h".into(),
        addr: a(6, 4000),
        terminals: vec![],
    };
    let mut t = WatchTargets::new();
    t.refresh(
        &[row],
        &g,
        &[mdns(5, 4000), mdns(6, 4000), mdns(7, 4000), mdns(8, 4000)],
        &[],
    );
    let own = a(8, 4000);
    let s = t.unauthenticated_summary(&g, &|addr| addr == own);
    assert_eq!(
        s.total, 1,
        "only 192.168.1.7 is neither proven, in the roster nor skipped: {s:?}"
    );
}

#[test]
fn the_total_counts_every_candidate_so_the_caller_can_cap_it() {
    let (g, _clock) = guard();
    let mut t = WatchTargets::new();
    let recs: Vec<_> = (0..150u16)
        .map(|k| {
            let mut p = mdns(1, 4000 + k);
            p.instance_name = format!("t_{k}._noriba._tcp.local.");
            p
        })
        .collect();
    t.refresh(&[], &g, &recs, &[]);
    assert_eq!(t.unauthenticated_summary(&g, &none).total, 150);
}

#[test]
fn every_dial_in_flight_counts_for_the_wait_whoever_claims_its_address() {
    let (g, clock) = guard();
    // A ticketed redial of a verified listener: not an unauthenticated candidate, but a dial in flight.
    g.install_ticket(PendingTicket {
        id: [1; 16],
        secret: Zeroizing::new([0x81; 32]),
        peer: [1; 16],
        epoch: g.epoch(),
    });
    let verified = a(5, 4000);
    g.record_verified_listener(g.epoch(), [1; 16], verified);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    let dials = t.next_dials(clock.now(), &g, 0);
    assert_eq!(dials.len(), 1);
    assert_eq!(t.unauthenticated_summary(&g, &none).connecting, 0);
    assert_eq!(
        t.dials_in_flight(&none),
        1,
        "a ticketed redial still counts"
    );
    // The directory holding the address (the dial is past its claim) changes nothing for the wait.
    assert_eq!(t.dials_in_flight(&|x| x != verified && false), 1);
    // Only the host's own listener is left out.
    assert_eq!(t.dials_in_flight(&|x| x == verified), 0);
    drop(dials);
    assert_eq!(t.dials_in_flight(&none), 0);
}
