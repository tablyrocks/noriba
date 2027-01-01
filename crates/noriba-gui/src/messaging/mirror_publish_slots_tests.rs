//! Tests of the subscriber table in `mirror_publish.rs`: slots per authenticated instance, the reservation before
//! the `Hello`, the atomic commit (plan N2), the roster re-sent when its version moved on, and what a commit records
//! in the project's guard. Sockets are loopback pairs only.

use std::net::{SocketAddrV4, TcpListener};
use std::sync::mpsc::{self, Receiver};

use noriba_messaging::route::IfaceV4;
use zeroize::Zeroizing;

use super::*;
use crate::messaging::guard::{ProjectGuard, SystemClock};

/// One connection as the table sees it: its shared half, the queue the writer would drain and the peer end of its
/// socket (kept open so a close is the table's doing).
struct Conn {
    shared: Arc<Shared>,
    rx: Receiver<PublishCmd>,
    wants: Wants,
    _peer: TcpStream,
}

fn publishers() -> Arc<MirrorPublishers> {
    Arc::new(MirrorPublishers::new(Arc::new(|| {})))
}

fn conn(registry: &EpochRegistry) -> Conn {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let peer = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server, _) = listener.accept().unwrap();
    let registration = registry.register(&server).unwrap();
    let (tx, rx) = mpsc::sync_channel(QUEUE_DEPTH);
    Conn {
        shared: Arc::new(Shared {
            closed: AtomicBool::new(false),
            ctl: server,
            tx,
            screens_queued: AtomicUsize::new(0),
            wait_kinds: AtomicBool::new(false),
            lists_ok: AtomicBool::new(false),
            dirty: Mutex::default(),
            lists_queued: AtomicBool::new(false),
            alive: Mutex::new(None),
            _registration: registration,
        }),
        rx,
        wants: Arc::default(),
        _peer: peer,
    }
}

fn state(id: u8) -> TerminalState {
    TerminalState {
        id: [id; 16],
        name: "t".into(),
        role: "dev".into(),
        cols: 4,
        lines: 2,
        status: noriba_messaging::mirror::WireStatus::Idle,
        waiting: None,
        shares_screen: true,
    }
}

/// Reserves a slot for `instance` on a fresh connection.
fn reserve(
    p: &Arc<MirrorPublishers>,
    registry: &EpochRegistry,
    instance: u8,
) -> Option<(Reservation, Conn)> {
    let c = conn(registry);
    p.reserve([instance; 16], &c.shared).map(|r| (r, c))
}

/// Reserves and commits with the current list, the way a writer does.
fn commit(p: &Arc<MirrorPublishers>, registry: &EpochRegistry, instance: u8) -> (Conn, bool) {
    let (r, c) = reserve(p, registry, instance).expect("a slot");
    let (version, ..) = p.list_copy();
    let done = p.commit(r, version, &c.shared, &c.wants);
    (c, done)
}

#[test]
fn an_instance_pins_its_own_slot_so_a_reconnect_passes_at_the_cap() {
    let (p, registry) = (publishers(), EpochRegistry::new());
    let held: Vec<Conn> = (0..MAX_MIRROR_PEERS as u8)
        .map(|i| {
            let (c, done) = commit(&p, &registry, i + 1);
            assert!(done);
            c
        })
        .collect();
    assert_eq!(p.viewers(), MAX_MIRROR_PEERS);
    assert!(
        reserve(&p, &registry, 200).is_none(),
        "a new instance at the cap"
    );
    // Instance 5 holds a slot: its reconnect needs no further one and replaces the old subscriber.
    let (c5, done) = commit(&p, &registry, 5);
    assert!(done);
    assert_eq!(
        p.viewers(),
        MAX_MIRROR_PEERS,
        "never two slots for one instance"
    );
    assert!(
        held[4].shared.is_closed(),
        "the replaced subscriber is closed"
    );
    assert!(!c5.shared.is_closed());
}

#[test]
fn at_most_eight_connections_are_pending_and_a_replacement_adds_none() {
    let (p, registry) = (publishers(), EpochRegistry::new());
    let pending: Vec<_> = (0..MAX_PENDING_MIRROR as u8)
        .map(|i| reserve(&p, &registry, i + 1).expect("a pending slot"))
        .collect();
    assert!(
        reserve(&p, &registry, 100).is_none(),
        "the ninth pending one"
    );
    // The same instance replaces its own pending connection and does not count again: the older one is closed,
    // and with the replacement held the table is still full for a ninth instance.
    let (replacement, _replacement_conn) = reserve(&p, &registry, 3).expect("a replacement");
    assert!(
        pending[2].1.shared.is_closed(),
        "the replaced one is closed"
    );
    assert!(
        reserve(&p, &registry, 100).is_none(),
        "a replacement added no pending slot, and took none away"
    );
    drop(pending);
    drop(replacement);
    assert!(reserve(&p, &registry, 100).is_some(), "the slots came back");
}

#[test]
fn pending_instances_count_toward_the_instance_cap() {
    let (p, registry) = (publishers(), EpochRegistry::new());
    // 30 subscribers and 2 pending new instances make 32; the next new instance is refused.
    let _held: Vec<Conn> = (0..30u8)
        .map(|i| {
            let (c, done) = commit(&p, &registry, i + 1);
            assert!(done);
            c
        })
        .collect();
    let _pending: Vec<_> = (100..102u8)
        .map(|i| reserve(&p, &registry, i).expect("a pending slot"))
        .collect();
    assert!(reserve(&p, &registry, 200).is_none(), "the 33rd instance");
    // A reconnect of a held instance still passes.
    assert!(reserve(&p, &registry, 5).is_some());
}

#[test]
fn a_dropped_reservation_gives_its_slot_back() {
    let (p, registry) = (publishers(), EpochRegistry::new());
    let held: Vec<_> = (0..MAX_MIRROR_PEERS as u8)
        .filter_map(|i| reserve(&p, &registry, i + 1))
        .collect();
    assert_eq!(
        held.len(),
        MAX_PENDING_MIRROR,
        "pending connections are capped first"
    );
    drop(held);
    assert!(reserve(&p, &registry, 99).is_some());
}

#[test]
fn a_pending_connection_never_evicts_a_committed_subscriber() {
    let (p, registry) = (publishers(), EpochRegistry::new());
    let (old, done) = commit(&p, &registry, 7);
    assert!(done);
    let (pending, newer) = reserve(&p, &registry, 7).expect("a pending slot");
    assert!(
        !old.shared.is_closed(),
        "the reservation closed the subscriber"
    );
    assert_eq!(p.viewers(), 1);
    let (version, ..) = p.list_copy();
    assert!(p.commit(pending, version, &newer.shared, &newer.wants));
    assert!(old.shared.is_closed(), "the commit replaced it");
    assert_eq!(p.viewers(), 1);
}

#[test]
fn a_newer_reservation_closes_the_older_pending_one_and_the_older_commit_fails() {
    let (p, registry) = (publishers(), EpochRegistry::new());
    let (older, old_conn) = reserve(&p, &registry, 7).expect("a pending slot");
    let (newer, new_conn) = reserve(&p, &registry, 7).expect("a pending slot");
    assert!(old_conn.shared.is_closed());
    assert!(!new_conn.shared.is_closed());
    let (version, ..) = p.list_copy();
    assert!(!p.commit(older, version, &old_conn.shared, &old_conn.wants));
    assert!(p.commit(newer, version, &new_conn.shared, &new_conn.wants));
    assert_eq!(p.viewers(), 1);
    // The older one's failed commit did not give back the newer one's slot.
    assert!(!new_conn.shared.is_closed());
}

#[test]
fn a_pending_connection_that_finished_commits_first_and_the_newer_one_then_replaces_it() {
    let (p, registry) = (publishers(), EpochRegistry::new());
    let (older, old_conn) = reserve(&p, &registry, 7).expect("a pending slot");
    let (version, ..) = p.list_copy();
    // It finished writing its Hello and first list: it commits before the newer connection arrives.
    assert!(p.commit(older, version, &old_conn.shared, &old_conn.wants));
    let (newer, new_conn) = reserve(&p, &registry, 7).expect("a pending slot");
    assert!(!old_conn.shared.is_closed());
    assert!(p.commit(newer, version, &new_conn.shared, &new_conn.wants));
    assert!(old_conn.shared.is_closed(), "an ordinary replacement");
    assert_eq!(p.viewers(), 1);
}

#[test]
fn a_reservation_made_while_a_commit_is_deciding_waits_for_it_and_the_newest_connection_wins() {
    // The commit runs its check and its swap under one hold of the table lock: a newer connection that arrives in
    // the middle cannot close the committing one and then be replaced by it.
    for _ in 0..3 {
        let (p, registry) = (publishers(), EpochRegistry::new());
        let (older, old_conn) = reserve(&p, &registry, 7).expect("a pending slot");
        let (version, ..) = p.list_copy();
        let new_conn = conn(&registry);
        let newer = std::sync::Mutex::new(None);
        std::thread::scope(|s| {
            let started = Arc::new(AtomicBool::new(false));
            let flag = started.clone();
            let (pp, shared, wants, slot) = (&p, &new_conn.shared, &new_conn.wants, &newer);
            let racer = s.spawn(move || {
                // Bounded, so a commit that never reaches its hook fails the test instead of hanging the scope.
                let end = std::time::Instant::now() + Duration::from_secs(5);
                while !flag.load(Ordering::Acquire) && std::time::Instant::now() < end {
                    std::thread::yield_now();
                }
                let r = pp.reserve([7; 16], shared).expect("a pending slot");
                let (v, ..) = pp.list_copy();
                *slot.lock().unwrap() = Some(pp.commit(r, v, shared, wants));
            });
            // Inside the first commit, with the table locked: the racer starts and has time to get in if it can. A split
            // check and swap is only caught when the racer gets in within this 200 ms window.
            let fired = AtomicBool::new(false);
            *lock(&p.commit_hook) = Some(Arc::new(move || {
                if fired.swap(true, Ordering::AcqRel) {
                    return;
                }
                started.store(true, Ordering::Release);
                std::thread::sleep(Duration::from_millis(200));
            }));
            let done = p.commit(older, version, &old_conn.shared, &old_conn.wants);
            *lock(&p.commit_hook) = None;
            assert!(done, "the connection that finished writing commits first");
            racer.join().unwrap();
        });
        assert_eq!(*newer.lock().unwrap(), Some(true));
        assert_eq!(p.viewers(), 1, "never two slots for one instance");
        assert!(old_conn.shared.is_closed(), "the newest replaces the older");
        assert!(
            !new_conn.shared.is_closed(),
            "the newest connection is the one that lives"
        );
    }
}

#[test]
fn the_list_is_sent_again_when_its_version_moved_on_during_the_handoff() {
    let (p, registry) = (publishers(), EpochRegistry::new());
    p.publish_terminals(vec![state(1), state(2)], Vec::new());
    let (r, c) = reserve(&p, &registry, 7).expect("a slot");
    let (version, first, _) = p.list_copy();
    assert_eq!(first.len(), 2);
    // A leave and a join land after the first list was made and before the commit.
    p.publish_gone([1; 16]);
    p.publish_terminals(vec![state(2), state(3)], Vec::new());
    assert!(p.commit(r, version, &c.shared, &c.wants));
    match c.rx.try_recv() {
        Ok(PublishCmd::Terminals { all, .. }) => {
            let ids: Vec<u8> = all.iter().map(|s| s.id[0]).collect();
            assert_eq!(ids, [2, 3], "the full current list, not a delta");
        }
        _ => panic!("the roster was not sent again"),
    }
    assert!(c.rx.try_recv().is_err(), "once");
}

#[test]
fn a_gone_during_the_handoff_is_in_the_list_sent_again() {
    let (p, registry) = (publishers(), EpochRegistry::new());
    p.publish_terminals(vec![state(1), state(2)], Vec::new());
    let (r, c) = reserve(&p, &registry, 7).expect("a slot");
    let (version, ..) = p.list_copy();
    p.publish_gone([1; 16]);
    assert!(p.commit(r, version, &c.shared, &c.wants));
    match c.rx.try_recv() {
        Ok(PublishCmd::Terminals { all, .. }) => {
            assert_eq!(all.iter().map(|s| s.id[0]).collect::<Vec<_>>(), [2]);
        }
        _ => panic!("the roster was not sent again"),
    }
}

#[test]
fn nothing_is_sent_again_when_the_version_did_not_move() {
    let (p, registry) = (publishers(), EpochRegistry::new());
    p.publish_terminals(vec![state(1)], Vec::new());
    let (c, done) = commit(&p, &registry, 7);
    assert!(done);
    assert!(c.rx.try_recv().is_err());
}

#[test]
fn the_first_list_is_empty_and_versioned_when_the_ui_gave_none() {
    let p = publishers();
    let (version, all, kinds) = p.list_copy();
    assert_eq!((version, all.len(), kinds.len()), (0, 0, 0));
    p.publish_terminals(vec![state(1)], Vec::new());
    assert_eq!(p.list_copy().0, 1);
}

#[test]
fn after_the_farewell_no_slot_is_reserved_or_committed_and_pending_ones_are_closed() {
    let (p, registry) = (publishers(), EpochRegistry::new());
    let (pending, conn_a) = reserve(&p, &registry, 1).expect("a slot");
    let (_held, done) = commit(&p, &registry, 2);
    assert!(done);
    p.farewell_all();
    assert!(conn_a.shared.is_closed(), "the pending connection ended");
    let (version, ..) = p.list_copy();
    assert!(!p.commit(pending, version, &conn_a.shared, &conn_a.wants));
    assert!(reserve(&p, &registry, 3).is_none());
    assert_eq!(p.viewers(), 0);
}

// What a commit records in the project's guard.

const OWN: [u8; 16] = [0x0F; 16];
const PEER: [u8; 16] = [7; 16];

struct Net(Vec<IfaceV4>);

impl NetView for Net {
    fn interfaces(&self) -> std::io::Result<Vec<IfaceV4>> {
        Ok(self.0.clone())
    }

    fn source_for(&self, _dest: SocketAddrV4) -> std::io::Result<Ipv4Addr> {
        Err(std::io::Error::other("not used"))
    }
}

fn lan() -> Net {
    Net(vec![IfaceV4 {
        ip: Ipv4Addr::new(192, 168, 1, 10),
        prefix: 24,
    }])
}

fn guard() -> ProjectGuard {
    let g = ProjectGuard::new(Arc::new(SystemClock));
    g.set_own_instance(OWN);
    g
}

fn inbound(g: &ProjectGuard, ip: Ipv4Addr) -> Inbound {
    Inbound {
        epoch: g.epoch(),
        peer: PEER,
        ip,
    }
}

fn pending_ticket(g: &ProjectGuard) -> PendingTicket {
    PendingTicket {
        id: [1; 16],
        secret: Zeroizing::new([2; 32]),
        peer: PEER,
        epoch: g.epoch(),
    }
}

#[test]
fn a_commit_installs_the_ticket_records_a_dial_hint_and_counts_the_mirror_alive() {
    let g = guard();
    let ip = Ipv4Addr::new(192, 168, 1, 20);
    let alive = record_commit(&g, &lan(), inbound(&g, ip), 4242, Some(pending_ticket(&g)));
    assert_eq!(g.ticket_ids(), vec![[1; 16]]);
    assert_eq!(g.dial_hints(), vec![(PEER, SocketAddrV4::new(ip, 4242))]);
    assert!(g.mirror_alive_ip(ip));
    assert!(
        g.verified_listeners().is_empty(),
        "the publisher never records a verified listener"
    );
    drop(alive);
    assert!(
        !g.mirror_alive_ip(ip),
        "the end of the connection is reported once"
    );
}

#[test]
fn a_hello_without_a_port_or_from_outside_the_dial_scope_leaves_no_hint() {
    let g = guard();
    record_commit(
        &g,
        &lan(),
        inbound(&g, Ipv4Addr::new(192, 168, 1, 20)),
        0,
        None,
    );
    assert!(g.dial_hints().is_empty(), "port 0");
    record_commit(
        &g,
        &lan(),
        inbound(&g, Ipv4Addr::new(10, 9, 9, 9)),
        4242,
        None,
    );
    assert!(
        g.dial_hints().is_empty(),
        "an IP outside the interface subnets"
    );
}

#[test]
fn two_new_instances_reserving_at_the_edge_of_the_cap_get_one_slot_between_them() {
    // `reserve` decides and records under one hold of the table lock: while a reservation is between its cap check
    // and its insert, a second one cannot read the same count. The hook holds the first one right there.
    for _ in 0..3 {
        let (p, registry) = (publishers(), EpochRegistry::new());
        let _held: Vec<Conn> = (0..(MAX_MIRROR_PEERS - 1) as u8)
            .map(|i| {
                let (c, done) = commit(&p, &registry, i + 1);
                assert!(done);
                c
            })
            .collect();
        let (first, second) = (conn(&registry), conn(&registry));
        let started = Arc::new(AtomicBool::new(false));
        let flag = started.clone();
        let fired = AtomicBool::new(false);
        *lock(&p.reserve_hook) = Some(Arc::new(move || {
            if fired.swap(true, Ordering::AcqRel) {
                return;
            }
            flag.store(true, Ordering::Release);
            // The racer has time to get in if it can.
            std::thread::sleep(Duration::from_millis(200));
        }));
        let (a, b) = std::thread::scope(|s| {
            let (pp, shared, started) = (&p, &second.shared, &started);
            let racer = s.spawn(move || {
                // Bounded, so a first reservation that never reaches the hook fails the test instead of hanging it.
                let end = std::time::Instant::now() + Duration::from_secs(5);
                while !started.load(Ordering::Acquire) && std::time::Instant::now() < end {
                    std::thread::yield_now();
                }
                pp.reserve([201; 16], shared)
            });
            let a = p.reserve([200; 16], &first.shared);
            (a, racer.join().unwrap())
        });
        *lock(&p.reserve_hook) = None;
        assert!(
            a.is_some(),
            "the reservation that was deciding got its slot"
        );
        assert!(b.is_none(), "the 33rd instance was let in beside it");
    }
}

#[test]
fn subscriber_ids_are_not_reused_by_a_later_host() {
    let registry = EpochRegistry::default();
    let (first, _c1) = reserve(&publishers(), &registry, 1).expect("a slot");
    let (second, _c2) = reserve(&publishers(), &registry, 1).expect("a slot");
    assert_ne!(first.id, second.id);
}
