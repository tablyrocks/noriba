//! Admission limits and fake peers, end to end (#357, spec 5.2 / 5.4 / 5.6 / 5.7, section 6).
//!
//! A peer that answers nothing real must not cost a PC its mirrors: a forged mDNS record that points at the other
//! project of a PC pauses that address and nothing else; fake peers on many ports of one IP use up the bare tries
//! of the sender and still leave a slot for a ticketed reconnect; a PC with no terminal is a peer with an empty
//! list, not one that is dialled again every few seconds; a source that connects and closes without a byte is
//! free four times and then meets a backoff, while another source of the same PC is not touched. Several
//! `MessagingHost`s of one process (a guard, directory, admission and loopback-only `NetView` of their own each),
//! raw listeners on `127.0.0.1` for the fake peers, ephemeral ports, `FakeClock` where a window must not run out.
//! Every assertion of an absence comes after the positive signal it depends on (a fake peer was dialled, a
//! ticket was made on both sides), and every helper listener and thread is stopped and joined when it drops.

mod messaging_cpace_common;
#[path = "messaging_cpace_common/mirror.rs"]
mod mirror;
#[path = "messaging_cpace_common/second_ip.rs"]
mod second_ip;
#[path = "messaging_cpace_common/settle.rs"]
mod settle;

use std::io::Read;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use messaging_cpace_common::*;
use mirror::{lists_live, watch};
use noriba_gui::messaging::guard::{FakeClock, SystemClock};
use noriba_gui::messaging::{MessagingHost, ProjectNet};
use noriba_messaging::discovery::DiscoveryService;
use noriba_messaging::net::SendOutcome;
use noriba_messaging::peers::PeerEvent;
use second_ip::{connect_from, other_local_ip};
use settle::*;
use zeroize::Zeroizing;

// ---- fixtures ----

/// A host of another project on the same PC (its own port, key and state): what a forged record of this
/// project's name can point at. Dropping it stops its threads.
struct OtherProject {
    _net: ProjectNet,
    host: MessagingHost,
}

impl OtherProject {
    fn start() -> Self {
        let net = net_on(Arc::new(SystemClock), wide_limits());
        let wake: noriba_pty::WakeFn = Arc::new(|| {});
        let host = MessagingHost::new_with_discovery(
            "cpace-other-project",
            Zeroizing::new(PASSCODE.to_string()),
            wake,
            DiscoveryService::disabled(),
            net.host_parts(),
        )
        .expect("a host of another project");
        Self { _net: net, host }
    }

    fn addr(&self) -> std::net::SocketAddrV4 {
        loopback(self.host.listener_port())
    }
}

/// Listeners on many ports of `127.0.0.1` that accept a connection and say nothing: a fake peer that holds the
/// dialler for as long as the dialler waits. Dropping it stops the accept thread, closes every connection and
/// every listener.
struct SilentPeers {
    ports: Vec<u16>,
    accepted: Arc<AtomicUsize>,
    streams: Arc<Mutex<Vec<TcpStream>>>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl SilentPeers {
    fn start(n: usize) -> Self {
        let listeners: Vec<TcpListener> = (0..n)
            .map(|_| {
                let l = TcpListener::bind("127.0.0.1:0").expect("a fake peer's port");
                l.set_nonblocking(true).expect("non-blocking listener");
                l
            })
            .collect();
        let ports = listeners
            .iter()
            .map(|l| l.local_addr().unwrap().port())
            .collect();
        let accepted = Arc::new(AtomicUsize::new(0));
        let streams = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (accepted, streams, stop) = (accepted.clone(), streams.clone(), stop.clone());
            thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    for l in &listeners {
                        while let Ok((s, _)) = l.accept() {
                            let _ = s.set_nonblocking(true);
                            streams.lock().unwrap().push(s);
                            accepted.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            })
        };
        Self {
            ports,
            accepted,
            streams,
            stop,
            thread: Some(thread),
        }
    }

    /// Connections accepted so far.
    fn accepted(&self) -> usize {
        self.accepted.load(Ordering::SeqCst)
    }

    /// Connections that the dialler has not closed yet (what it wrote is read and dropped).
    fn open_now(&self) -> usize {
        self.streams
            .lock()
            .unwrap()
            .iter_mut()
            .filter_map(|s| is_open(s).then_some(()))
            .count()
    }
}

/// Whether the peer of `s` still holds the connection: reads what it wrote, and `false` at its end.
fn is_open(s: &mut TcpStream) -> bool {
    let mut buf = [0u8; 256];
    loop {
        match s.read(&mut buf) {
            Ok(0) => return false,
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return true,
            Err(_) => return false,
        }
    }
}

impl Drop for SilentPeers {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        for s in self.streams.lock().unwrap().iter() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

/// Whether `host` closed `s` within `within` (an EOF or a reset) rather than leaving it open.
fn closed_within(s: &mut TcpStream, within: Duration) -> bool {
    s.set_read_timeout(Some(within)).unwrap();
    let mut b = [0u8; 1];
    match s.read(&mut b) {
        Ok(0) => true,
        Ok(_) => false,
        Err(e) => !matches!(
            e.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ),
    }
}

// ---- the scenarios ----

#[test]
fn a_forged_record_that_points_at_another_project_of_this_process_is_never_dialled_and_costs_a_to_b_nothing()
 {
    let (b, id_b) = receiver("worker");
    let a = host();
    let other = OtherProject::start();
    let b_addr = loopback(b.listener_port());
    mirror_up(&a, &b, &id_b);
    let (before_a, before_b) = (tickets(&a), tickets(&b));
    assert_eq!(before_a.len(), 2, "A holds the tickets of both mirrors");

    // A record with B's own terminal id and host, at the port of B's other project (a host of this process).
    a.peers().apply(PeerEvent::Resolved(record(
        &id_b,
        "worker",
        other.addr().port(),
    )));
    // The positive signal: A handles a second forged record, at a listener that is not of this process, and
    // dials it; only then does the absence of a dial of the other project mean something (#357 M2).
    let silent = SilentPeers::start(1);
    a.peers().apply(PeerEvent::Resolved(record(
        &uuid::Uuid::new_v4().to_string(),
        "worker",
        silent.ports[0],
    )));
    wait_until("A to dial the silent peer", RECONNECT, || {
        silent.accepted() >= 1
    });
    assert_eq!(
        other.host.peer_threads_spawned(),
        0,
        "another project of this process is never dialled"
    );
    assert!(!paused(&a, other.addr()), "nothing paused its address");
    assert!(!paused(&a, b_addr), "B's own address is not paused");
    assert!(lists_live(&a, &b), "the mirror to B is still up");

    // A network drop: A's mirror and B's come back with tickets, the forged record changes nothing about it.
    cut(&a);
    wait_for_new_tickets("A to make its tickets again", &a, &before_a, 2);
    wait_for_new_tickets("B to make its tickets again", &b, &before_b, 2);
    wait_mirrors(&a, &b, &before_a, &before_b, tickets_after_cut(2));
    assert!(!paused(&a, b_addr), "B's address was never paused");
    assert_eq!(
        a.directory().snapshot().len(),
        1,
        "the forged record made no row, B's is the only one"
    );

    // A message to B still goes, ticketed.
    assert_eq!(
        send(
            &a,
            &destination(&b, b_addr, &id_b),
            "after the forged record"
        ),
        SendOutcome::Written
    );
    assert_eq!(
        incoming(&b, Duration::from_secs(5)),
        ["after the forged record"]
    );
    assert_eq!(
        other.host.peer_threads_spawned(),
        0,
        "the other project was never tried"
    );
}

#[test]
fn fake_peers_on_many_ports_of_one_ip_do_not_block_a_ticketed_reconnect_to_b() {
    let (b, id_b) = receiver("worker");
    let a = host();
    mirror_up(&a, &b, &id_b);
    let (before_a, before_b) = (tickets(&a), tickets(&b));
    let receive_before = b.guard().budget_counts().1;

    // Twenty fake peers on one IP (the one B and A are on): A's watcher dials them bare, one at a time per IP.
    let fakes = SilentPeers::start(20);
    for port in &fakes.ports {
        a.peers().apply(PeerEvent::Resolved(record(
            &uuid::Uuid::new_v4().to_string(),
            "worker",
            *port,
        )));
    }
    wait_until("A to dial a fake peer", Duration::from_secs(10), || {
        fakes.accepted() >= 1
    });
    assert!(fakes.open_now() >= 1, "a fake peer holds a dial of A");
    // From here only a ticket gets a connection through, on both sides.
    empty_budgets(&a);
    empty_budgets(&b);

    // B drops its connections (A's own would sever its dial of the fake peer too): both mirrors are made again
    // and the one A runs to B has to find a slot next to the fake peer's dial.
    cut(&b);
    wait_for_new_tickets("A to make its tickets again", &a, &before_a, 2);
    wait_for_new_tickets("B to make its tickets again", &b, &before_b, 2);
    wait_mirrors(&a, &b, &before_a, &before_b, tickets_after_cut(2));
    assert!(
        fakes.open_now() >= 1,
        "the reconnect came while a fake peer still held a dial of A"
    );
    assert_eq!(
        b.guard().budget_counts().1,
        (0, 0),
        "no guess of B's was used or held by the reconnect"
    );
    assert_ne!(receive_before, (0, 0), "B's budget was not empty before");

    // A message to B is ticketed too (its send budget is empty).
    assert_eq!(
        send(
            &a,
            &destination(&b, loopback(b.listener_port()), &id_b),
            "x"
        ),
        SendOutcome::Written
    );
    assert_eq!(incoming(&b, Duration::from_secs(5)), ["x"]);
}

#[test]
fn a_peer_with_no_terminal_gets_an_empty_list_and_is_not_redialled() {
    // B has no terminal at all; A has one, so B's watcher has something to listen to as well.
    let mut a = host();
    let _id_a = join_terminal(&mut a, "worker");
    let b = host();
    // A record names B's port (B itself publishes none: this stands for the record or hint A knows it by).
    let stale_id = uuid::Uuid::new_v4().to_string();
    watch(&a, &b, &stale_id);
    wait_mirrors(&a, &b, &[], &[], 2);
    let row = a
        .directory()
        .snapshot()
        .into_iter()
        .find(|r| r.instance == b.instance())
        .expect("a row for B");
    assert!(
        row.live && row.terminals.is_empty(),
        "B is live, with an empty list"
    );

    // Settled: both directions are up with their tickets. Over longer than twice the old 6 s loop, and
    // longer than the 10 s the first list may take, nobody dials again.
    let (spawned_a, spawned_b) = (a.peer_threads_spawned(), b.peer_threads_spawned());
    let (tickets_a, tickets_b) = (tickets(&a), tickets(&b));
    thread::sleep(Duration::from_secs(14));
    assert_eq!(
        (a.peer_threads_spawned(), b.peer_threads_spawned()),
        (spawned_a, spawned_b),
        "no new connection in either direction"
    );
    assert_eq!(
        (tickets(&a), tickets(&b)),
        (tickets_a, tickets_b),
        "no mirror was made again"
    );
    assert!(lists_live(&a, &b) && lists_live(&b, &a));
}

#[test]
fn connect_and_close_loops_from_one_ip_meet_a_backoff_after_four_free_closes() {
    let Some(flood_ip) = other_local_ip() else {
        return;
    };
    // A frozen clock on B: the five closes are inside the ten seconds however loaded the machine is.
    let b_clock = Arc::new(FakeClock::new());
    let mut b = host_on(&net_on(b_clock, wide_limits()));
    let id_b = join_terminal(&mut b, "worker");
    let a = host();
    mirror_up(&a, &b, &id_b);
    wait_until("B's admission to be idle", Duration::from_secs(10), || {
        b.admission().counts().threads == 0
    });
    let base = b.peer_threads_spawned();
    let target = loopback(b.listener_port());

    for n in 1..=4 {
        drop(connect_from(target, Some(flood_ip)).expect("a connection"));
        wait_until(
            "the empty close to be served",
            Duration::from_secs(10),
            || b.peer_threads_spawned() == base + n && b.admission().counts().threads == 0,
        );
        assert_eq!(
            b.guard().source_backoff(flood_ip),
            None,
            "close {n} is free"
        );
    }
    drop(connect_from(target, Some(flood_ip)).expect("a connection"));
    wait_until("the fifth close to count", Duration::from_secs(10), || {
        b.guard().source_backoff(flood_ip).is_some()
    });
    assert!(
        b.guard().source_backoff_is_stall(flood_ip),
        "a stall, not a refusal"
    );
    // The next connection of that source is closed before a thread is started for it.
    let served = b.peer_threads_spawned();
    let mut sixth = connect_from(target, Some(flood_ip)).expect("a connection");
    assert!(
        closed_within(&mut sixth, Duration::from_secs(5)),
        "the source in backoff is closed"
    );
    assert_eq!(
        b.peer_threads_spawned(),
        served,
        "and no thread was started"
    );

    // The IP of A is another source: it is not in backoff, and its mirror comes back after a drop.
    assert_eq!(
        b.guard().source_backoff(std::net::Ipv4Addr::LOCALHOST),
        None
    );
    let (before_a, before_b) = (tickets(&a), tickets(&b));
    cut(&a);
    wait_for_new_tickets("A to make its tickets again", &a, &before_a, 2);
    wait_for_new_tickets("B to make its tickets again", &b, &before_b, 2);
    wait_mirrors(&a, &b, &before_a, &before_b, tickets_after_cut(2));
    assert!(
        b.guard().source_backoff(flood_ip).is_some(),
        "the flood source is still in backoff"
    );
}
