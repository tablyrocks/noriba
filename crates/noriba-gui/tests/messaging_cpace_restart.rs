//! Peer restarts and passcode changes, end to end (#357, spec 5.3 / 5.4 / 5.7, section 6).
//!
//! A peer that restarts at the address its neighbours know is a new instance there: the mirror learns it while
//! a `msg send` that expects the old one stops with `WrongPeer` before the body. A passcode change (the
//! credential epoch of spec 5.7) is followed by one failed try per address and, once the neighbours have the same
//! passcode, a reconnect without anybody's help; a neighbour project of the same name with another passcode is
//! tried once per address and noticed once; a cutover leaves no write of the old epoch, in a live mirror or in a
//! send. Several `MessagingHost`s of one process (a project state, directory and loopback-only `NetView` of their
//! own each, as one PC each), loopback only, ephemeral ports (a restart re-binds the old one), `FakeClock` for the
//! hourly retry. There is no App here: a cutover runs the order of `end_messaging_epoch` on the host parts
//! (the old registry cut over, the guard advanced, the old host dropped, only then the next host built), the same
//! parts the App uses.

mod messaging_cpace_common;
#[path = "messaging_cpace_common/mirror.rs"]
mod mirror;

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use messaging_cpace_common::*;
use mirror::{lists_live, watch};
use noriba_gui::messaging::guard::{FakeClock, MismatchNotice, SystemClock};
use noriba_gui::messaging::mirror_watch::BACKOFF;
use noriba_gui::messaging::{MessagingHost, ProjectNet};
use noriba_gui::state::ids::TerminalId;
use noriba_messaging::discovery::DiscoveryService;
use noriba_messaging::handshake::HandshakeError;
use noriba_messaging::net::{NotSentReason, SendOutcome};
use noriba_messaging::peers::PeerEvent;
use zeroize::Zeroizing;

/// How long a mirror takes to come back (the watcher waits one second, then dials, handshakes and reads the
/// first list) with a margin for a PC that is busy with the other tests.
const RECONNECT: Duration = Duration::from_secs(20);
/// A window in which something that must not happen would have happened: longer than the first wait of the
/// watcher's ladder after a failed dial (`BACKOFF[0]`, 5 s), after which it would dial an address it may not.
const QUIET: Duration = Duration::from_secs(BACKOFF[0].as_secs() + 2);
/// A passcode of the same project name that no other passcode of these tests equals.
const OTHER_PASSCODE: &str = "another passphrase entirely";

/// A host of `net` (the project state of one PC) with `passcode`, as the App installs it.
fn host_with(net: &ProjectNet, passcode: &str) -> MessagingHost {
    let wake: noriba_pty::WakeFn = Arc::new(|| {});
    let h = MessagingHost::new_with_discovery(
        PROJECT,
        Zeroizing::new(passcode.to_string()),
        wake,
        DiscoveryService::disabled(),
        net.host_parts(),
    )
    .expect("messaging host");
    h.adopt_instance();
    h
}

/// A host listening on `port`, which an older host of the same PC has just left: the bind is tried until the
/// old listener is closed (its cleanup runs on its own thread).
/// The port cannot be held across the restart, so another test of this binary (they run in parallel) could take
/// it first; the retry would then end in the panic below.
fn host_on_port(net: &ProjectNet, passcode: &str, port: u16) -> MessagingHost {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let wake: noriba_pty::WakeFn = Arc::new(|| {});
        match MessagingHost::new_with_discovery_on_port(
            PROJECT,
            Zeroizing::new(passcode.to_string()),
            wake,
            DiscoveryService::disabled(),
            net.host_parts(),
            port,
        ) {
            Ok(h) => {
                h.adopt_instance();
                return h;
            }
            Err(e) => {
                assert!(Instant::now() < end, "the old port never came free: {e}");
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// One PC: its project state, its host (one terminal that keeps its id over a restart) and what it is called.
struct Pc {
    net: ProjectNet,
    host: Option<MessagingHost>,
    tid: TerminalId,
}

impl Pc {
    fn new(passcode: &str) -> Self {
        let net = net_on(Arc::new(SystemClock), wide_limits());
        Self::on(net, passcode)
    }

    fn on(net: ProjectNet, passcode: &str) -> Self {
        let tid = TerminalId::new();
        let mut host = host_with(&net, passcode);
        join_as(&mut host, tid, "worker");
        Self {
            net,
            host: Some(host),
            tid,
        }
    }

    fn h(&self) -> &MessagingHost {
        self.host.as_ref().expect("a host")
    }

    fn id(&self) -> String {
        self.tid.into_uuid().to_string()
    }

    fn addr(&self) -> std::net::SocketAddrV4 {
        loopback(self.h().listener_port())
    }

    /// A passcode change in the order of `end_messaging_epoch` (spec 5.7): the old host leaves service and its
    /// registry is cut over (no farewell), the guard advances, the old host is dropped, and only then is the
    /// next epoch's host built.
    fn change_passcode(&mut self, passcode: &str) {
        let old = self.host.take().expect("a host");
        old.registry().cutover();
        self.net.guard.advance_epoch();
        drop(old);
        let mut host = host_with(&self.net, passcode);
        join_as(&mut host, self.tid, "worker");
        self.host = Some(host);
    }
}

/// What mDNS would do when `pcs[i]` came up on a new port: the others drop the old record and learn the new
/// one, and the new host browses every other PC.
fn announce(pcs: &[Pc], i: usize, old_port: u16) {
    for (j, other) in pcs.iter().enumerate().filter(|(j, _)| *j != i) {
        other.h().peers().apply(PeerEvent::Removed {
            fullname: record(&pcs[i].id(), "worker", old_port).instance_name,
        });
        watch(other.h(), pcs[i].h(), &pcs[i].id());
        watch(pcs[i].h(), other.h(), &pcs[j].id());
    }
}

/// `pcs[i]` changes its passcode and the others hear of its new address. `fresh` looks at the PC after the
/// change and before anybody is told of its address (nothing has dialled yet).
fn change_and_announce(pcs: &mut [Pc], i: usize, passcode: &str, fresh: impl FnOnce(&Pc)) {
    let old_port = pcs[i].h().listener_port();
    pcs[i].change_passcode(passcode);
    fresh(&pcs[i]);
    announce(pcs, i, old_port);
}

/// A new epoch starts with both budgets full (spec 5.7).
fn assert_full_budgets(pc: &Pc) {
    assert_eq!(
        pc.h().guard().budgets(),
        (5, 5),
        "a new epoch starts with full budgets"
    );
}

/// Every PC lists every other as live and holds the tickets of both mirror directions of each pair.
fn wait_all_up(pcs: &[Pc]) {
    let others = pcs.len() - 1;
    wait_until("every PC to list every other", RECONNECT, || {
        pcs.iter().enumerate().all(|(i, x)| {
            pcs.iter()
                .enumerate()
                .all(|(j, y)| i == j || lists_live(x.h(), y.h()))
        })
    });
    // Two mirrors per pair, so two tickets of each peer on each side; both halves are in place when the count
    // is (the publisher installs its half after the first list, the watcher when it reads it).
    wait_until("every ticket half to be installed", RECONNECT, || {
        pcs.iter()
            .all(|p| p.h().guard().ticket_ids().len() == 2 * others)
    });
}

/// Whether `watcher` lists a live row of `target` with the terminal `id`.
fn lists_terminal(watcher: &MessagingHost, target: &MessagingHost, id: &str) -> bool {
    let want = *uuid::Uuid::parse_str(id).unwrap().as_bytes();
    watcher.directory().snapshot().iter().any(|r| {
        r.live && r.instance == target.instance() && r.terminals.iter().any(|t| t.0 == want)
    })
}

#[test]
fn a_peer_restarted_at_its_address_is_learned_by_the_mirror_and_a_send_to_the_old_one_stops_before_the_body()
 {
    let a = host();
    let (b, id_b) = receiver("worker");
    let (old_instance, port) = (b.instance(), b.listener_port());
    let to_old_b = destination(&b, loopback(port), &id_b);
    watch(&a, &b, &id_b);
    wait_until("both mirrors up with their tickets", RECONNECT, || {
        lists_live(&a, &b)
            && lists_live(&b, &a)
            && a.guard().ticket_ids().len() == 2
            && b.guard().ticket_ids().len() == 2
    });
    // Read after settling, before anything grows.
    let budgets = a.guard().budgets();

    // B restarts: a new process (a state of its own, a new instance) on the address its neighbours know.
    drop(b);
    let net_b2 = net_on(Arc::new(SystemClock), wide_limits());
    let mut b2 = host_on_port(&net_b2, PASSCODE, port);
    let id_b2 = join_terminal(&mut b2, "worker");
    assert_ne!(b2.instance(), old_instance, "a restart is a new instance");

    // A send that expects the old B reaches the new one, finds another instance and stops before the body.
    let outcome = send(&a, &to_old_b, "meant for the old b");
    assert!(
        matches!(
            outcome,
            SendOutcome::NotSent(NotSentReason::Handshake(HandshakeError::WrongPeer))
        ),
        "a send to the old instance must stop with WrongPeer, got {outcome:?}"
    );

    // The mirror learns the new B (its four tickets of the old instance are refused, one bare try follows).
    wait_until("A to list the restarted B", RECONNECT, || {
        lists_terminal(&a, &b2, &id_b2)
    });
    wait_until(
        "A and B to hold tickets of each other again",
        RECONNECT,
        || a.guard().has_tickets(&b2.instance()) && b2.guard().has_tickets(&a.instance()),
    );
    let rows = a.directory().snapshot();
    assert!(
        rows.iter().all(|r| r.instance != old_instance || !r.live),
        "the old instance's row must not stay live after the restart"
    );
    assert_eq!(
        rows.iter()
            .filter(|r| r.live && r.addr == loopback(port))
            .count(),
        1,
        "exactly one live row at the restarted address"
    );
    // The new B has been reached and has handshaken with A by now, and it got no body.
    assert!(
        b2.drain_incoming().is_empty(),
        "the body of the send to the old instance must not be written"
    );
    wait_until("A's guesses to be given back", RECONNECT, || {
        a.guard().budgets() == budgets
    });

    // The new instance is reachable at the same address by its own id.
    let outcome = send(
        &a,
        &destination(&b2, loopback(port), &id_b2),
        "for the new b",
    );
    assert!(matches!(outcome, SendOutcome::Written), "got {outcome:?}");
    assert_eq!(incoming(&b2, Duration::from_secs(5)), ["for the new b"]);
}

#[test]
fn a_passcode_change_of_three_pcs_with_one_typo_reconnects_within_seconds() {
    let mut pcs = vec![
        Pc::new(OTHER_PASSCODE),
        Pc::new(OTHER_PASSCODE),
        Pc::new(OTHER_PASSCODE),
    ];
    for i in 0..3 {
        for j in 0..3 {
            if i != j {
                watch(pcs[i].h(), pcs[j].h(), &pcs[j].id());
            }
        }
    }
    wait_all_up(&pcs);

    // 1. A changes first (a typo): every other PC tries its new address once and stops, and so does A.
    change_and_announce(&mut pcs, 0, "a typo in the passcode", assert_full_budgets);
    wait_until("one failed try per address, both ways", RECONNECT, || {
        let a = pcs[0].addr();
        paused(pcs[0].h(), pcs[1].addr())
            && paused(pcs[0].h(), pcs[2].addr())
            && paused(pcs[1].h(), a)
            && paused(pcs[2].h(), a)
    });
    // A's guesses: one per PC it tried (it has not asked either again), the rest still there.
    assert_eq!(
        pcs[0].h().guard().budgets().0,
        3,
        "A spent one send guess per other PC"
    );

    // 2. A corrects it: another epoch, full budgets again, and the others try the new address once more.
    change_and_announce(&mut pcs, 0, PASSCODE, assert_full_budgets);
    wait_until("one more failed try per new address", RECONNECT, || {
        let a = pcs[0].addr();
        paused(pcs[0].h(), pcs[1].addr())
            && paused(pcs[0].h(), pcs[2].addr())
            && paused(pcs[1].h(), a)
            && paused(pcs[2].h(), a)
    });

    // 3. B changes to the same passcode: A finds the new address and passes, with no help.
    let began = Instant::now();
    change_and_announce(&mut pcs, 1, PASSCODE, assert_full_budgets);
    wait_until("A and B to list each other", RECONNECT, || {
        lists_live(pcs[0].h(), pcs[1].h()) && lists_live(pcs[1].h(), pcs[0].h())
    });
    let b_took = began.elapsed();
    eprintln!("B came back in {b_took:?}");
    assert!(
        b_took < Duration::from_secs(15),
        "B took {b_took:?} to come back"
    );
    // C is still on the old passcode and does not get through.
    assert!(!lists_live(pcs[0].h(), pcs[2].h()) && !lists_live(pcs[2].h(), pcs[0].h()));

    // 4. C changes too: all three are connected again.
    let began = Instant::now();
    change_and_announce(&mut pcs, 2, PASSCODE, assert_full_budgets);
    wait_all_up(&pcs);
    let c_took = began.elapsed();
    eprintln!("C came back in {c_took:?}");
    assert!(
        c_took < Duration::from_secs(15),
        "C took {c_took:?} to come back"
    );

    // And they use what they made: a message from A reaches C by id.
    let id_c = pcs[2].id();
    let dest = destination(pcs[2].h(), pcs[2].addr(), &id_c);
    let outcome = send(pcs[0].h(), &dest, "after the change");
    assert!(matches!(outcome, SendOutcome::Written), "got {outcome:?}");
    assert_eq!(
        incoming(pcs[2].h(), Duration::from_secs(5)),
        ["after the change"]
    );
}

#[test]
fn a_neighbour_project_of_the_same_name_with_another_passcode_is_tried_once_per_address_and_noticed_once()
 {
    let clock = Arc::new(FakeClock::new());
    let pa = Pc::on(net_on(clock.clone(), wide_limits()), PASSCODE);
    let pn = Pc::on(net_on(clock.clone(), wide_limits()), OTHER_PASSCODE);
    let (a, n) = (pa.h(), pn.h());
    watch(a, n, &pn.id());
    watch(n, a, &pa.id());
    wait_until("one failed try per address, both ways", RECONNECT, || {
        paused(a, pn.addr()) && paused(n, pa.addr())
    });
    wait_until("both sides to have counted it", RECONNECT, || {
        a.guard().has_notice() && n.guard().has_notice()
    });
    let spawned = |h: &MessagingHost| h.peer_threads_spawned();
    assert_eq!(
        (spawned(a), spawned(n)),
        (1, 1),
        "each side was dialled once"
    );

    // Nobody dials again, and nobody is let in.
    thread::sleep(QUIET);
    assert_eq!(
        (spawned(a), spawned(n)),
        (1, 1),
        "no second try at either address"
    );
    // The right to one more try is an hour away at both addresses (it is taken by whoever asks, so only a
    // refusal proves it is not due).
    assert!(
        !a.guard().take_hourly_retry(pn.addr()) && !n.guard().take_hourly_retry(pa.addr()),
        "no retry right before the hour is over"
    );
    assert!(!lists_live(a, n) && !lists_live(n, a));
    assert_eq!(a.guard().budgets().0, 4, "one send guess spent, none held");

    // One notice each, and no second one however long the failures keep coming.
    for guard in [a.guard(), n.guard()] {
        assert!(
            matches!(guard.take_notice(), Some(MismatchNotice::Verified { .. })),
            "a failed try with another passcode is told once"
        );
        assert!(guard.take_notice().is_none(), "and only once");
    }

    // After an hour each side tries once more (the hourly retry), fails the same way, and stops again.
    clock.advance(Duration::from_secs(60 * 60 + 5));
    wait_until("the hourly retry, once per address", RECONNECT, || {
        (spawned(a), spawned(n)) == (2, 2)
    });
    wait_until("both addresses stopped again", RECONNECT, || {
        paused(a, pn.addr()) && paused(n, pa.addr())
    });
    thread::sleep(QUIET);
    assert_eq!(
        (spawned(a), spawned(n)),
        (2, 2),
        "the hourly retry is one try, not a loop"
    );
    assert!(
        !a.guard().take_hourly_retry(pn.addr()) && !n.guard().take_hourly_retry(pa.addr()),
        "the next retry right is another hour away"
    );
    assert!(!lists_live(a, n) && !lists_live(n, a));
    // The neighbour's retry is one `Abandoned` here, which does not make a notice by itself.
    assert!(a.guard().take_notice().is_none() && n.guard().take_notice().is_none());
}

/// A cutover while a mirror is live: the connection ends, and the old host, still running, writes nothing more
/// to anybody under the old credential (no new list, no reconnect that is let in).
#[test]
fn a_cutover_during_a_live_mirror_leaves_no_write_of_the_old_epoch() {
    let pa = Pc::new(PASSCODE);
    let mut pb = Pc::new(PASSCODE);
    let a = pa.h();
    watch(a, pb.h(), &pb.id());
    wait_until("the mirrors up with their tickets", RECONNECT, || {
        lists_live(a, pb.h())
            && lists_live(pb.h(), a)
            && a.guard().ticket_ids().len() == 2
            && pb.h().guard().ticket_ids().len() == 2
    });
    assert!(lists_terminal(a, pb.h(), &pb.id()));

    // B's epoch ends the way the App ends it (no farewell), but its old host is kept to see what it still does.
    pb.h().registry().cutover();
    pb.net.guard.advance_epoch();
    wait_until("A to see the connection end", RECONNECT, || {
        !lists_live(a, pb.h())
    });
    let tried = pb.h().peer_threads_spawned();
    // Something new to say under the old credential: a terminal A has never heard of.
    let extra = TerminalId::new();
    join_as(pb.host.as_mut().expect("a host"), extra, "extra");
    let b = pb.h();

    // A comes back (its watcher dials B's old listener) and is let in nowhere.
    wait_until("A to dial the old host again", RECONNECT, || {
        b.peer_threads_spawned() > tried
    });
    thread::sleep(QUIET);
    assert!(
        !lists_live(a, b),
        "the old host must not be listed live again"
    );
    assert!(
        a.directory()
            .snapshot()
            .iter()
            .filter(|r| r.instance == b.instance())
            .all(|r| !r
                .terminals
                .iter()
                .any(|t| t.0 == *extra.into_uuid().as_bytes())),
        "no terminal of the old host's new list may reach A"
    );
    assert_eq!(b.viewers(), 0, "the old host has no subscriber left");
    assert_eq!(
        b.registry().registered(),
        0,
        "and no transport of the old epoch is registered"
    );
}

/// A cutover between the handshake and the body of a send: the body is not written, and the next epoch's host
/// reaches the same peer.
#[test]
fn a_cutover_during_a_send_leaves_no_write_of_the_old_epoch() {
    let mut pa = Pc::new(PASSCODE);
    let (b, id_b) = receiver("worker");
    let dest = destination(&b, loopback(b.listener_port()), &id_b);
    let (registry, guard) = (pa.h().registry().clone(), pa.net.guard.clone());
    let cut_over = move || {
        registry.cutover();
        guard.advance_epoch();
    };
    let outcome = send_with_hook(pa.h(), &dest, "of the old epoch", Some(&cut_over));
    assert!(
        matches!(outcome, SendOutcome::NotSent(NotSentReason::Cutover)),
        "a send that is cut over after the handshake writes nothing, got {outcome:?}"
    );
    // B has been reached and handshaken with (so a body would have been read), and it got none.
    wait_until("B to have served the handshake", RECONNECT, || {
        b.peer_threads_spawned() >= 1
    });
    assert!(incoming(&b, Duration::from_secs(1)).is_empty());

    // The next epoch (same credential, a rebuilt host) delivers, and what arrives is only that.
    // The old host leaves first, as in a cutover; only then is the next one built.
    drop(pa.host.take());
    let next = host_with(&pa.net, PASSCODE);
    let outcome = send(&next, &dest, "of the new epoch");
    assert!(matches!(outcome, SendOutcome::Written), "got {outcome:?}");
    assert_eq!(incoming(&b, Duration::from_secs(5)), ["of the new epoch"]);
}
