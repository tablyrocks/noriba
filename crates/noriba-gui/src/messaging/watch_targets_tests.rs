//! Mirror dial candidates: sources, caps, slots, budget, backoff and stops (spec 5.4 "MirrorWatcher のつなぎ方", 5.7).

use super::*;
use crate::messaging::guard::{Clock, FakeClock};
use noriba_messaging::handshake::{HandshakeError, HandshakeFailure, PendingTicket, Stage};
use noriba_messaging::route::IfaceV4;
use std::net::IpAddr;
use std::time::Duration;
use zeroize::Zeroizing;

const OWN: InstanceId = [0x0F; 16];
const SEC: Duration = Duration::from_secs(1);
const HOUR: Duration = Duration::from_secs(60 * 60);

fn guard() -> (ProjectGuard, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new());
    let g = ProjectGuard::new(clock.clone());
    g.set_own_instance(OWN);
    (g, clock)
}

fn inst(n: u8) -> InstanceId {
    [n; 16]
}

/// `192.168.1.<host>:<port>`.
fn a(host: u8, port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, host), port)
}

/// Gives peer `n` one ticket (call once per peer).
fn ticket(g: &ProjectGuard, n: u8) {
    g.install_ticket(PendingTicket {
        id: [n; 16],
        secret: Zeroizing::new([n | 0x80; 32]),
        peer: inst(n),
        epoch: g.epoch(),
    });
}

fn verified(g: &ProjectGuard, n: u8, addr: SocketAddrV4) {
    g.record_verified_listener(g.epoch(), inst(n), addr);
}

fn hint(g: &ProjectGuard, n: u8, addr: SocketAddrV4) {
    let ifaces = [IfaceV4 {
        ip: Ipv4Addr::new(192, 168, 1, 250),
        prefix: 24,
    }];
    g.add_dial_hint(g.epoch(), inst(n), *addr.ip(), addr.port(), &ifaces);
}

fn row(n: u8, addr: SocketAddrV4) -> DirectoryRow {
    DirectoryRow {
        instance: inst(n),
        session: 1,
        live: false,
        host: "h".into(),
        addr,
        terminals: vec![],
    }
}

fn mdns(ip: &str, port: u16) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: format!("t_{ip}_{port}._noriba._tcp.local."),
        project_tag: "h".into(),
        terminal_id: "t".into(),
        role: "dev".into(),
        host: "host".into(),
        desc: None,
        port,
        addresses: vec![ip.parse::<IpAddr>().unwrap()],
    }
}

/// `n` mDNS records on distinct addresses `10.9.<k / 200>.<k % 200 + 1>:5000`.
fn many_mdns(n: usize) -> Vec<DiscoveredPeer> {
    (0..n)
        .map(|k| mdns(&format!("10.9.{}.{}", k / 200, k % 200 + 1), 5000))
        .collect()
}

fn bare_fail(g: &ProjectGuard, addr: SocketAddrV4, error: HandshakeError, ticketed: bool) {
    g.on_initiator_end(
        g.epoch(),
        addr,
        Err(HandshakeFailure {
            error,
            ticketed,
            stage: Stage::AfterMsg1,
            tags_verified: false,
        }),
        false,
    );
}

fn addrs(dials: &[Dial]) -> Vec<SocketAddrV4> {
    dials.iter().map(|d| d.addr).collect()
}

fn dial_now(t: &mut WatchTargets, g: &ProjectGuard, clock: &FakeClock, live: usize) -> Vec<Dial> {
    t.next_dials(clock.now(), g, live)
}

// ---------- sources ----------

#[test]
fn the_four_sources_merge_by_socket_addr() {
    let (g, _clock) = guard();
    ticket(&g, 1);
    let x = a(5, 4000);
    verified(&g, 1, x);
    hint(&g, 1, x);
    hint(&g, 1, a(5, 4001));
    let mut t = WatchTargets::new();
    t.refresh(&[row(1, x)], &g, &[mdns("192.168.1.5", 4000)], &[]);
    assert_eq!(t.candidate_count(), 2, "x merged, the other port apart");
    let s = t.sources_of(x).unwrap();
    assert!(s.contains(Sources::DIRECTORY));
    assert!(s.contains(Sources::VERIFIED));
    assert!(s.contains(Sources::HINT));
    assert!(s.contains(Sources::MDNS));
    let other = t.sources_of(a(5, 4001)).unwrap();
    assert!(other.contains(Sources::HINT) && !other.contains(Sources::MDNS));
}

#[test]
fn mdns_records_that_can_never_be_a_peer_are_not_candidates() {
    let (g, _clock) = guard();
    let mut v6 = mdns("192.168.1.9", 4000);
    v6.addresses = vec!["fe80::1".parse().unwrap()];
    let recs = [
        mdns("0.0.0.0", 4000),
        mdns("224.0.0.251", 4000),
        mdns("255.255.255.255", 4000),
        mdns("192.168.1.7", 0),
        v6,
        mdns("192.168.1.8", 4000),
    ];
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &recs, &[]);
    assert_eq!(t.candidate_count(), 1);
    assert!(t.sources_of(a(8, 4000)).is_some());
}

#[test]
fn a_loopback_mdns_record_stays_a_candidate_for_dial_lan_to_judge() {
    let (g, _clock) = guard();
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[mdns("127.0.0.1", 4000)], &[]);
    assert_eq!(t.candidate_count(), 1);
}

#[test]
fn a_source_that_went_away_drops_its_candidate() {
    let (g, _clock) = guard();
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[mdns("192.168.1.8", 4000)], &[]);
    assert_eq!(t.candidate_count(), 1);
    t.refresh(&[], &g, &[], &[]);
    assert_eq!(t.candidate_count(), 0);
}

// ---------- what a dial carries ----------

#[test]
fn a_ticketed_dial_names_its_instance_and_takes_no_lease() {
    let (g, clock) = guard();
    ticket(&g, 1);
    verified(&g, 1, a(5, 4000));
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    let dials = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(dials.len(), 1);
    assert_eq!(dials[0].instance, Some(inst(1)));
    assert!(dials[0].lease.is_none());
    assert!(!dials[0].hourly_retry);
    assert_eq!(g.budgets().0, 5, "a ticketed dial spends no send budget");
}

#[test]
fn a_bare_dial_expects_no_instance_and_holds_one_send_lease() {
    let (g, clock) = guard();
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[mdns("192.168.1.8", 4000)], &[]);
    let dials = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(dials.len(), 1);
    assert_eq!(dials[0].instance, None);
    assert!(dials[0].lease.is_some());
    assert_eq!(g.budgets().0, 4, "the budget is reserved at selection");
    drop(dials);
    assert_eq!(g.budgets().0, 5, "a dropped dial refunds its lease");
}

#[test]
fn a_directory_row_without_a_ticket_is_dialled_bare() {
    let (g, clock) = guard();
    let mut t = WatchTargets::new();
    t.refresh(&[row(1, a(5, 4000))], &g, &[], &[]);
    let dials = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(dials[0].instance, None);
    assert!(dials[0].lease.is_some());
}

// ---------- one dial per address / instance / IP ----------

#[test]
fn never_two_dials_to_one_socket_addr() {
    let (g, clock) = guard();
    ticket(&g, 1);
    ticket(&g, 2);
    let x = a(5, 4000);
    verified(&g, 1, x);
    let mut t = WatchTargets::new();
    // Two instances claim the one address (a new instance answering at an old one).
    t.refresh(
        &[row(1, x), row(2, x)],
        &g,
        &[mdns("192.168.1.5", 4000)],
        &[],
    );
    assert_eq!(t.candidate_count(), 1);
    let first = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(addrs(&first), vec![x]);
    assert!(
        dial_now(&mut t, &g, &clock, 0).is_empty(),
        "x is still in flight"
    );
    drop(first);
    assert_eq!(dial_now(&mut t, &g, &clock, 0).len(), 1, "free again");
}

#[test]
fn a_ticketed_instance_gets_one_dial_newest_verified_address_first() {
    let (g, clock) = guard();
    ticket(&g, 1);
    verified(&g, 1, a(5, 4000)); // older
    verified(&g, 1, a(6, 4000)); // newer
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    let first = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(addrs(&first), vec![a(6, 4000)]);
    assert!(dial_now(&mut t, &g, &clock, 0).is_empty());
    drop(first);
    // The newer address is in backoff (a ticketed BadTag): the older one is tried.
    bare_fail(&g, a(6, 4000), HandshakeError::BadTag, true);
    let next = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(addrs(&next), vec![a(5, 4000)]);
}

#[test]
fn one_dial_per_ip_and_one_more_for_a_ticketed_candidate() {
    let (g, clock) = guard();
    let mut t = WatchTargets::new();
    t.refresh(
        &[],
        &g,
        &[mdns("192.168.1.5", 4000), mdns("192.168.1.5", 4001)],
        &[],
    );
    assert_eq!(dial_now(&mut t, &g, &clock, 0).len(), 1, "two bare, one IP");

    // A bare dial and a ticketed one share an IP.
    ticket(&g, 1);
    verified(&g, 1, a(5, 4002));
    t.refresh(
        &[],
        &g,
        &[mdns("192.168.1.5", 4000), mdns("192.168.1.5", 4001)],
        &[],
    );
    let both = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(both.len(), 2);
    assert_eq!(both.iter().filter(|d| d.instance.is_some()).count(), 1);
    assert!(dial_now(&mut t, &g, &clock, 0).is_empty());
}

#[test]
fn two_ticketed_dials_on_one_ip_are_allowed_but_not_a_third_dial() {
    let (g, clock) = guard();
    for n in 1..=3 {
        ticket(&g, n);
        verified(&g, n, a(5, 4000 + u16::from(n)));
    }
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[mdns("192.168.1.5", 4900)], &[]);
    let dials = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(dials.len(), 2, "the general slot plus the ticketed one");
    assert!(dials.iter().all(|d| d.instance.is_some()));
}

// ---------- connecting slots ----------

/// `n` ticketed peers, each verified at its own IP `192.168.1.<10 + k>`.
fn ticketed_peers(g: &ProjectGuard, n: u8) {
    for k in 0..n {
        ticket(g, k + 1);
        verified(g, k + 1, a(10 + k, 4000));
    }
}

#[test]
fn at_most_sixteen_connecting_and_a_dropped_dial_frees_its_slot() {
    let (g, clock) = guard();
    ticketed_peers(&g, 20);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    let mut held = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(held.len(), MAX_CONNECTING);
    assert!(dial_now(&mut t, &g, &clock, 0).is_empty());
    held.truncate(13);
    let more = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(more.len(), 3);
    assert_eq!(t.connecting(), MAX_CONNECTING);
}

#[test]
fn half_of_the_connecting_slots_are_kept_for_ticketed_candidates() {
    let mut s = Slots::default();
    let mut n = 0u8;
    let mut take = |s: &mut Slots, ticketed: bool| {
        n += 1;
        let addr = a(n, 4000);
        let instance = ticketed.then_some([n; 16]);
        if s.can_take(addr, instance.is_some()) {
            s.take(addr, instance);
            true
        } else {
            false
        }
    };
    let bare = (0..MAX_CONNECTING).filter(|_| take(&mut s, false)).count();
    assert_eq!(bare, MAX_CONNECTING - TICKETED_RESERVE);
    let ticketed = (0..MAX_CONNECTING).filter(|_| take(&mut s, true)).count();
    assert_eq!(
        ticketed, TICKETED_RESERVE,
        "the reserved half is still there"
    );
    assert_eq!(s.connecting, MAX_CONNECTING);
}

#[test]
fn a_candidate_with_no_send_budget_is_skipped_and_takes_no_slot() {
    let (g, clock) = guard();
    g.drain_send_budget();
    let mut t = WatchTargets::new();
    let recs: Vec<_> = (0..6)
        .map(|k| mdns(&format!("192.168.1.{}", 20 + k), 4000))
        .collect();
    t.refresh(&[], &g, &recs, &[]);
    assert!(dial_now(&mut t, &g, &clock, 0).is_empty());
    assert_eq!(t.connecting(), 0, "NoBudget took no slot");
    // A ticketed candidate still goes.
    ticket(&g, 1);
    verified(&g, 1, a(5, 4000));
    t.refresh(&[], &g, &recs, &[]);
    let dials = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(dials.len(), 1);
    assert!(dials[0].instance.is_some());
    assert_eq!(t.connecting(), 1);
}

#[test]
fn live_sessions_stop_the_dials() {
    let (g, clock) = guard();
    ticketed_peers(&g, 20);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    assert!(dial_now(&mut t, &g, &clock, MAX_SESSIONS).is_empty());
    assert!(dial_now(&mut t, &g, &clock, MAX_SESSIONS + 5).is_empty());
    let last = dial_now(&mut t, &g, &clock, MAX_SESSIONS - 1);
    assert_eq!(last.len(), 1, "connecting plus live never passes the cap");
}

#[test]
fn ips_are_served_round_robin_across_calls() {
    let (g, clock) = guard();
    ticketed_peers(&g, 20);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    let first = dial_now(&mut t, &g, &clock, 0);
    let first_ips: Vec<_> = first.iter().map(|d| *d.addr.ip()).collect();
    assert_eq!(first_ips.len(), MAX_CONNECTING);
    drop(first);
    let second = dial_now(&mut t, &g, &clock, 0);
    let second_ips: Vec<_> = second.iter().map(|d| *d.addr.ip()).collect();
    assert_eq!(
        second_ips[0],
        Ipv4Addr::new(192, 168, 1, 10 + MAX_CONNECTING as u8),
        "the IPs the first call skipped come first"
    );
}

// ---------- silent addresses ----------

#[test]
fn a_silent_address_waits_five_seconds_then_doubles_to_ten_minutes() {
    let (g, clock) = guard();
    ticket(&g, 1);
    let x = a(5, 4000);
    verified(&g, 1, x);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    let mut wait = 5u64;
    for _ in 0..10 {
        t.on_silent(x, clock.now());
        clock.advance(Duration::from_secs(wait) - SEC);
        assert!(dial_now(&mut t, &g, &clock, 0).is_empty(), "still waiting");
        clock.advance(SEC);
        assert_eq!(dial_now(&mut t, &g, &clock, 0).len(), 1, "due");
        wait = (wait * 2).min(600);
    }
    assert_eq!(wait, 600);
}

#[test]
fn a_proved_address_forgets_its_silence() {
    let (g, clock) = guard();
    ticket(&g, 1);
    let x = a(5, 4000);
    verified(&g, 1, x);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    t.on_silent(x, clock.now());
    t.on_silent(x, clock.now());
    t.on_proved(x);
    assert_eq!(dial_now(&mut t, &g, &clock, 0).len(), 1);
    t.on_silent(x, clock.now());
    clock.advance(5 * SEC);
    assert_eq!(dial_now(&mut t, &g, &clock, 0).len(), 1, "back to 5 s");
}

#[test]
fn silent_addresses_do_not_fill_the_connecting_slots() {
    let (g, clock) = guard();
    ticketed_peers(&g, 24);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    let silent: Vec<_> = (0..8).map(|k| a(10 + k, 4000)).collect();
    for s in &silent {
        t.on_silent(*s, clock.now());
    }
    let dials = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(dials.len(), MAX_CONNECTING);
    assert!(dials.iter().all(|d| !silent.contains(&d.addr)));
}

#[test]
fn the_silence_record_outlives_the_candidate() {
    let (g, clock) = guard();
    let mut t = WatchTargets::new();
    let rec = [mdns("192.168.1.8", 4000)];
    t.refresh(&[], &g, &rec, &[]);
    t.on_silent(a(8, 4000), clock.now());
    t.refresh(&[], &g, &[], &[]);
    assert_eq!(t.candidate_count(), 0);
    t.refresh(&[], &g, &rec, &[]);
    assert!(
        dial_now(&mut t, &g, &clock, 0).is_empty(),
        "evicted and re-inserted, still silent"
    );
    clock.advance(5 * SEC);
    assert_eq!(dial_now(&mut t, &g, &clock, 0).len(), 1);
}

// ---------- backoff and stops ----------

#[test]
fn the_ticketed_address_backoff_skips_both_kinds_until_it_ends() {
    let (g, clock) = guard();
    ticket(&g, 1);
    let x = a(5, 4000);
    verified(&g, 1, x);
    let y = a(6, 4000);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[mdns("192.168.1.6", 4000)], &[]);
    bare_fail(&g, x, HandshakeError::BadTag, true);
    bare_fail(&g, y, HandshakeError::BadTag, true);
    assert!(dial_now(&mut t, &g, &clock, 0).is_empty());
    assert_eq!(
        g.budgets().0,
        5,
        "the skipped bare candidate kept its budget"
    );
    clock.advance(HOUR);
    assert_eq!(dial_now(&mut t, &g, &clock, 0).len(), 2);
}

#[test]
fn a_stopped_address_is_not_dialled_bare_without_the_hourly_right() {
    let (g, clock) = guard();
    let x = a(8, 4000);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[mdns("192.168.1.8", 4000)], &[]);
    bare_fail(&g, x, HandshakeError::BadTag, false);
    assert!(g.address_paused(x).is_some());
    assert!(dial_now(&mut t, &g, &clock, 0).is_empty());
    assert_eq!(t.connecting(), 0, "no slot for a stopped bare candidate");
    assert_eq!(g.budgets().0, 5, "no budget either");
    clock.advance(HOUR + SEC);
    let retry = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(retry.len(), 1);
    assert!(retry[0].hourly_retry);
    assert!(retry[0].lease.is_some());
    drop(retry);
    assert_eq!(
        dial_now(&mut t, &g, &clock, 0).len(),
        1,
        "a dial dropped before it connected burnt nothing"
    );
}

/// #357 nit: the shared hourly right is taken when the dial connects (`bare_step`), not when it is selected.
#[test]
fn the_hourly_right_is_taken_at_connect_not_at_selection() {
    let (g, clock) = guard();
    let x = a(8, 4000);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[mdns("192.168.1.8", 4000)], &[]);
    bare_fail(&g, x, HandshakeError::BadTag, false);
    clock.advance(HOUR + SEC);
    let mut dials = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(dials.len(), 1);
    assert!(
        dials[0].hourly_retry && g.hourly_retry_due(x),
        "selected, right still there"
    );
    let mut lease = dials[0].lease.take();
    let step = crate::messaging::dial_step::bare_step(&g, x, &mut lease, true, None, false);
    assert!(step.is_ok(), "the connect takes it");
    assert!(!g.hourly_retry_due(x), "and now it is taken");
    let mut again = Some(g.try_send_lease().unwrap());
    assert!(
        crate::messaging::dial_step::bare_step(&g, x, &mut again, true, None, false).is_err(),
        "a second dial selected in the same hour gets no right at connect"
    );
}

#[test]
fn a_stopped_address_is_still_dialled_with_a_ticket() {
    let (g, clock) = guard();
    ticket(&g, 1);
    // A dial hint does not lift an attempt stop (a verified record would).
    let y = a(6, 4000);
    hint(&g, 1, y);
    bare_fail(&g, y, HandshakeError::BadTag, false);
    assert!(g.address_paused(y).is_some());
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    let dials = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(addrs(&dials), vec![y]);
    assert_eq!(dials[0].instance, Some(inst(1)));
    assert!(!dials[0].hourly_retry, "a ticket needs no hourly right");
    assert!(dials[0].lease.is_none());
}

// ---------- the candidate table ----------

#[test]
fn the_table_keeps_256_and_spares_ticketed_and_directory_addresses() {
    let (g, _clock) = guard();
    let recs = many_mdns(MAX_CANDIDATES);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &recs, &[]);
    assert_eq!(t.candidate_count(), MAX_CANDIDATES);
    // Two protected newcomers: they are newer than every mDNS candidate.
    ticket(&g, 1);
    verified(&g, 1, a(5, 4000));
    let rows = [row(2, a(6, 4000))];
    t.refresh(&rows, &g, &recs, &[]);
    assert_eq!(t.candidate_count(), MAX_CANDIDATES);
    assert!(t.sources_of(a(5, 4000)).is_some(), "the ticketed one stays");
    assert!(
        t.sources_of(a(6, 4000)).is_some(),
        "the directory one stays"
    );
    let first = SocketAddrV4::new(Ipv4Addr::new(10, 9, 0, 1), 5000);
    let second = SocketAddrV4::new(Ipv4Addr::new(10, 9, 0, 2), 5000);
    assert!(t.sources_of(first).is_none(), "the oldest unprotected went");
    assert!(t.sources_of(second).is_none());
    let third = SocketAddrV4::new(Ipv4Addr::new(10, 9, 0, 3), 5000);
    assert!(t.sources_of(third).is_some());
}

#[test]
fn a_flood_of_mdns_records_never_pushes_out_a_ticketed_candidate() {
    let (g, _clock) = guard();
    ticket(&g, 1);
    verified(&g, 1, a(5, 4000));
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    t.refresh(&[row(2, a(6, 4000))], &g, &many_mdns(1000), &[]);
    assert_eq!(t.candidate_count(), MAX_CANDIDATES);
    assert!(t.sources_of(a(5, 4000)).is_some());
    assert!(t.sources_of(a(6, 4000)).is_some());
}

// ---------- live peers, their other addresses, unreachable addresses ----------

#[test]
fn a_live_instance_is_not_dialled_at_its_roster_verified_or_hint_address() {
    let (g, clock) = guard();
    ticket(&g, 1);
    verified(&g, 1, a(5, 4000));
    hint(&g, 1, a(6, 4000));
    let mut t = WatchTargets::new();
    t.refresh(&[row(1, a(7, 4000))], &g, &[], &[]);
    assert_eq!(t.candidate_count(), 3);
    t.set_live(inst(1), true);
    assert!(dial_now(&mut t, &g, &clock, 0).is_empty());
    t.set_live(inst(1), false);
    assert_eq!(
        dial_now(&mut t, &g, &clock, 0).len(),
        1,
        "free once it ends"
    );
}

#[test]
fn a_live_instance_without_a_ticket_is_not_dialled_bare_and_costs_no_budget() {
    let (g, clock) = guard();
    let mut t = WatchTargets::new();
    t.refresh(&[row(9, a(8, 4000))], &g, &[], &[]);
    t.set_live(inst(9), true);
    assert!(dial_now(&mut t, &g, &clock, 0).is_empty());
    assert_eq!(g.budgets().0, 5);
    assert_eq!(t.connecting(), 0);
}

#[test]
fn a_live_instance_does_not_take_the_per_instance_pick_of_another_address() {
    let (g, clock) = guard();
    ticket(&g, 1);
    ticket(&g, 2);
    verified(&g, 1, a(5, 4000));
    verified(&g, 2, a(6, 4000));
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    t.set_live(inst(1), true);
    let dials = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(addrs(&dials), vec![a(6, 4000)]);
}

#[test]
fn a_remembered_other_address_is_left_alone_while_its_instance_lives() {
    let (g, clock) = guard();
    ticket(&g, 1);
    let (first, second) = (a(5, 4000), a(6, 4000));
    verified(&g, 1, first);
    hint(&g, 1, second);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    t.set_live(inst(1), true);
    t.remember_other_address(second, inst(1));
    assert!(dial_now(&mut t, &g, &clock, 0).is_empty());
    // The instance's session ends: the remembered address is forgotten.
    t.set_live(inst(1), false);
    t.on_silent(first, clock.now());
    assert_eq!(addrs(&dial_now(&mut t, &g, &clock, 0)), vec![second]);
}

#[test]
fn a_remembered_address_of_a_peer_that_is_not_live_is_not_kept() {
    let (g, clock) = guard();
    ticket(&g, 1);
    verified(&g, 1, a(5, 4000));
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    t.remember_other_address(a(5, 4000), inst(1));
    assert_eq!(dial_now(&mut t, &g, &clock, 0).len(), 1);
}

#[test]
fn an_unreachable_address_follows_the_connection_backoff_ladder() {
    let (g, clock) = guard();
    ticket(&g, 1);
    let x = a(5, 4000);
    verified(&g, 1, x);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[], &[]);
    for wait in [5u64, 10, 20, 60, 60, 60] {
        t.on_unreachable(x, clock.now());
        clock.advance(Duration::from_secs(wait) - SEC);
        assert!(dial_now(&mut t, &g, &clock, 0).is_empty(), "{wait} s");
        clock.advance(SEC);
        assert_eq!(dial_now(&mut t, &g, &clock, 0).len(), 1, "{wait} s over");
    }
    t.on_proved(x);
    t.on_unreachable(x, clock.now());
    clock.advance(5 * SEC);
    assert_eq!(dial_now(&mut t, &g, &clock, 0).len(), 1, "reset to 5 s");
}

#[test]
fn an_unreachable_address_spends_neither_the_hourly_right_nor_the_lease() {
    let (g, clock) = guard();
    let x = a(8, 4000);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[mdns("192.168.1.8", 4000)], &[]);
    bare_fail(&g, x, HandshakeError::BadTag, false);
    clock.advance(HOUR + SEC);
    t.on_unreachable(x, clock.now());
    assert!(dial_now(&mut t, &g, &clock, 0).is_empty());
    assert_eq!(g.budgets().0, 5, "no lease taken");
    clock.advance(5 * SEC);
    let retry = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(retry.len(), 1);
    assert!(retry[0].hourly_retry, "the right was still there");
}

#[test]
fn a_remembered_mdns_only_address_is_left_alone_while_its_instance_lives() {
    let (g, clock) = guard();
    ticket(&g, 1);
    verified(&g, 1, a(5, 4000));
    let other = a(6, 4000);
    let mut t = WatchTargets::new();
    t.refresh(&[], &g, &[mdns("192.168.1.6", 4000)], &[]);
    t.set_live(inst(1), true);
    t.remember_other_address(other, inst(1));
    assert!(dial_now(&mut t, &g, &clock, 0).is_empty());
    assert_eq!(g.budgets().0, 5, "no lease for it");
    t.set_live(inst(1), false);
    t.on_silent(a(5, 4000), clock.now());
    let dials = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(
        addrs(&dials),
        vec![other],
        "dialled bare again after it ended"
    );
}

#[test]
fn on_one_ip_the_freshest_claims_go_first_not_the_first_seen_candidates() {
    let (g, clock) = guard();
    let mut t = WatchTargets::new();
    // First seen in the order 3, 2, 1; the claims get fresher in the order 3, 2, 1 as well (newest verified
    // listener last recorded), so the first-seen order is the reverse of the freshness.
    for n in [3u8, 2, 1] {
        ticket(&g, n);
        verified(&g, n, a(5, 4000 + u16::from(n)));
        t.refresh(&[], &g, &[], &[]);
    }
    let dials = dial_now(&mut t, &g, &clock, 0);
    assert_eq!(
        addrs(&dials),
        vec![a(5, 4001), a(5, 4002)],
        "two slots on the IP: the two freshest claims"
    );
}

#[test]
fn live_is_counted_per_instance_so_one_end_does_not_unmark_another_session() {
    let (g, clock) = guard();
    ticket(&g, 1);
    let mut t = WatchTargets::new();
    t.refresh(&[row(1, a(7, 4000))], &g, &[], &[]);
    t.set_live(inst(1), true);
    t.set_live(inst(1), true);
    assert!(t.remember_other_address(a(9, 4000), inst(1)));
    t.set_live(inst(1), false);
    // One session of the instance is still up: it stays live and its remembered address stays.
    assert!(dial_now(&mut t, &g, &clock, 0).is_empty());
    assert!(t.remember_other_address(a(10, 4000), inst(1)));
    t.set_live(inst(1), false);
    // The last one ended: free again, and a second address is no longer taken for a live instance.
    assert_eq!(dial_now(&mut t, &g, &clock, 0).len(), 1);
    assert!(!t.remember_other_address(a(11, 4000), inst(1)));
}
