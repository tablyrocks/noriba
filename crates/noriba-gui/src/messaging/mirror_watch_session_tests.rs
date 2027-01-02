//! Tests of the session after the handshake (spec 5.4 claim, first list, ticket install; the registry checks).

use super::fake::*;
use super::*;
use crate::messaging::registry::Registry;
use noriba_messaging::mirror::FrameWriter;
use noriba_messaging::peers::PeerEvent;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};
use std::sync::atomic::AtomicUsize;

// ---- 5.4 claim, first list, ticket install ----

#[test]
fn the_claim_comes_before_our_hello_and_a_second_address_is_closed_unheard() {
    // One publisher instance answers on two addresses: the second connection loses the claim.
    let a = fake(PEER);
    let b = fake(PEER);
    let r = rig();
    r.peers
        .apply(PeerEvent::Resolved(record("a", [127, 0, 0, 1], a.port)));
    r.peers
        .apply(PeerEvent::Resolved(record("b", [127, 0, 0, 1], b.port)));
    wait_until("both dialled", Duration::from_secs(5), || {
        !a.conns().is_empty() && !b.conns().is_empty()
    });
    wait_until("a roster row", Duration::from_secs(5), || {
        r.parts.directory.snapshot().len() == 1
    });
    thread::sleep(Duration::from_millis(800));
    let hellos = [a.conns(), b.conns()]
        .iter()
        .flatten()
        .filter(|c| c.got_hello)
        .count();
    assert_eq!(hellos, 1, "only the claimed connection heard our Hello");
    let closed = [a.conns(), b.conns()]
        .iter()
        .flatten()
        .filter(|c| c.eof && !c.got_hello)
        .count();
    assert_eq!(closed, 1, "the other one was closed unheard");
}

#[test]
fn a_live_session_at_an_mdns_only_address_is_not_dialled_again() {
    let f = fake(PEER);
    let r = rig();
    r.see("a", f.port);
    wait_until("the session", Duration::from_secs(3), || {
        has_hello_of(&r.inbox, PEER)
    });
    thread::sleep(Duration::from_millis(2500));
    assert_eq!(f.conns().len(), 1, "{:?}", f.conns());
}

#[test]
fn the_roster_takes_the_hello_host_and_the_first_list() {
    let f = fake(PEER);
    let r = rig();
    r.see("a", f.port);
    wait_until("a usable row", Duration::from_secs(3), || {
        r.parts.directory.snapshot().iter().any(|row| row.live)
    });
    let row = r.parts.directory.snapshot().remove(0);
    assert_eq!(row.instance, PEER);
    assert_eq!(row.host, "fake");
    assert_eq!(row.addr, f.addr());
    assert_eq!(row.terminals.len(), 1);
}

#[test]
fn the_ticket_is_installed_only_after_the_hello_and_the_first_list() {
    let f = fake(PEER);
    f.list_gate.store(false, Ordering::Relaxed);
    let r = rig();
    r.see("a", f.port);
    wait_until("the peer's Hello", Duration::from_secs(3), || {
        has_hello_of(&r.inbox, PEER)
    });
    thread::sleep(Duration::from_millis(1200));
    assert!(
        !r.parts.guard.has_tickets(&PEER),
        "a ticket before the first list"
    );
    assert!(r.parts.guard.verified_listeners().is_empty());
    assert!(!r.parts.guard.mirror_alive_ip(Ipv4Addr::LOCALHOST));
    f.list_gate.store(true, Ordering::Relaxed);
    wait_until("the ticket", Duration::from_secs(3), || {
        r.parts.guard.has_tickets(&PEER)
    });
    assert_eq!(r.parts.guard.verified_listeners(), vec![(PEER, f.addr())]);
    assert!(r.parts.guard.mirror_alive_ip(Ipv4Addr::LOCALHOST));
    f.close_gate.store(true, Ordering::Relaxed);
    wait_until("the mirror to end", Duration::from_secs(5), || {
        !r.parts.guard.mirror_alive_ip(Ipv4Addr::LOCALHOST)
    });
    assert!(
        r.parts.guard.has_tickets(&PEER),
        "tickets outlive the mirror"
    );
}

#[test]
fn no_first_list_in_time_closes_the_connection_and_releases_the_claim() {
    let f = fake(PEER);
    f.list_gate.store(false, Ordering::Relaxed); // alive (heartbeats) but never a list
    let r = rig_with(
        HostParts::many_sessions(),
        WatchTimings {
            first_list_wait: Duration::from_millis(1500),
            ..WatchTimings::default()
        },
    );
    r.see("a", f.port);
    wait_until("the connection", Duration::from_secs(3), || {
        has_hello_of(&r.inbox, PEER)
    });
    wait_until("the watcher closing it", Duration::from_secs(4), || {
        f.conns().first().is_some_and(|c| c.eof)
    });
    assert!(r.parts.directory.snapshot().is_empty());
    assert!(
        !r.parts.guard.has_tickets(&PEER),
        "no ticket without a list"
    );
    // Released: the claim can be taken again.
    wait_until("the claim to be free", Duration::from_secs(2), || {
        r.parts
            .directory
            .claim([0xEE; 16], SocketAddrV4::new(Ipv4Addr::LOCALHOST, 1), "x")
            .is_ok()
    });
}

#[test]
fn a_directory_that_no_longer_holds_the_session_closes_it() {
    let f = fake(PEER);
    f.list_gate.store(false, Ordering::Relaxed);
    let r = rig();
    r.see("a", f.port);
    wait_until("the peer's Hello", Duration::from_secs(3), || {
        has_hello_of(&r.inbox, PEER)
    });
    // The roster drops the connecting session (as its cap sweep can); the first list then finds it not current.
    wait_until("the claim", Duration::from_secs(2), || {
        r.parts
            .directory
            .claim(PEER, SocketAddrV4::new(Ipv4Addr::LOCALHOST, 1), "x")
            .is_err()
    });
    // Another session number takes over the entry's slot: end the current one by number 1.
    r.parts.directory.end(PEER, 1);
    f.list_gate.store(true, Ordering::Relaxed);
    wait_until("the watcher closing it", Duration::from_secs(4), || {
        f.conns().first().is_some_and(|c| c.eof)
    });
}

#[test]
fn a_session_that_ended_is_dialled_again() {
    let f = fake(PEER);
    let r = rig();
    r.see("a", f.port);
    wait_until("a session", Duration::from_secs(3), || {
        has_hello_of(&r.inbox, PEER)
    });
    f.close_gate.store(true, Ordering::Relaxed);
    wait_until("the watcher closing", Duration::from_secs(4), || {
        f.conns().first().is_some_and(|c| c.eof)
    });
    f.close_gate.store(false, Ordering::Relaxed);
    wait_until("a second connection", Duration::from_secs(6), || {
        f.conns().len() >= 2
    });
}

#[test]
fn a_hello_naming_another_instance_leaves_no_roster_row() {
    // The handshake names PEER, the Hello names someone else.
    let liar = fake_full(PEER, [0x42; 16], Mode::Normal, Duration::ZERO, key());
    let r = rig();
    r.see("liar", liar.port);
    wait_until("the liar's connection", Duration::from_secs(3), || {
        liar.conns().first().is_some_and(|c| c.ok)
    });
    thread::sleep(Duration::from_millis(1200));
    assert!(
        lock(&r.inbox)
            .events
            .iter()
            .all(|e| !matches!(e, InboxEvent::Hello { .. }))
    );
    assert!(r.parts.directory.snapshot().is_empty());
    assert!(!r.parts.guard.has_tickets(&PEER));
}

// ---- the registry ----

#[test]
fn a_watcher_stream_registers_before_its_first_io() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let r = rig();
    let registry = r.parts.registry.clone();
    let registered_at_first_byte = Arc::new(AtomicUsize::new(usize::MAX));
    {
        let out = registered_at_first_byte.clone();
        thread::spawn(move || {
            if let Ok((s, _)) = listener.accept() {
                // Wait for the first byte without consuming it.
                let mut b = [0u8; 1];
                let _ = s.peek(&mut b);
                out.store(registry.registered(), Ordering::SeqCst);
            }
        });
    }
    r.see("a", port);
    wait_until("the first byte", Duration::from_secs(3), || {
        registered_at_first_byte.load(Ordering::SeqCst) != usize::MAX
    });
    assert_eq!(registered_at_first_byte.load(Ordering::SeqCst), 1);
}

#[test]
fn a_cutover_ends_the_session_and_no_handshake_follows() {
    let f = fake(PEER);
    let r = rig();
    r.see("a", f.port);
    wait_until("a session", Duration::from_secs(3), || {
        has_hello_of(&r.inbox, PEER)
    });
    r.parts.registry.cutover();
    wait_until("the watcher closing", Duration::from_secs(4), || {
        f.conns().first().is_some_and(|c| c.eof)
    });
    thread::sleep(Duration::from_millis(2500));
    assert!(
        f.conns().iter().skip(1).all(|c| !c.ok),
        "no handshake after the epoch ended: {:?}",
        f.conns()
    );
}

/// Runs a writer over a fresh loopback pair with one input queued, under `registry` and `mark`; whether the
/// frame reached the far end within a short wait.
fn writer_delivers_an_input(registry: &Registry, mark: u64) -> bool {
    use super::mirror_watch_client::{TxCtx, write_loop};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (mut server, _) = listener.accept().unwrap();
    server
        .set_read_timeout(Some(Duration::from_millis(700)))
        .unwrap();
    let shared = test_shared();
    let peer = PeerKey { instance: [5; 16] };
    let conn = shared.outbox.open(&peer, true, true, true);
    assert!(shared.outbox.send(
        &peer,
        QueuedInput {
            seq: 1,
            terminal: [3; 16],
            action: InputAction::Text("y".into()),
        },
    ));
    let ended = AtomicBool::new(false);
    let flags = test_flags();
    let tx = TxCtx {
        shared: &shared,
        peer: &peer,
        conn: &conn,
        flags: &flags,
        ended: &ended,
        registry,
        mark,
    };
    let (writer_stream, ctl) = (client.try_clone().unwrap(), client.try_clone().unwrap());
    let writer = FrameWriter::new(&[9u8; 32]);
    thread::scope(|s| {
        s.spawn(|| write_loop(writer_stream, writer, ctl, &tx));
        thread::sleep(Duration::from_millis(400));
        ended.store(true, Ordering::Release);
    });
    let mut reader = FrameReader::new(&[9u8; 32], 1 << 20);
    matches!(
        reader.read(&mut server).map(|b| MirrorFrame::decode(&b)),
        Ok(Ok(MirrorFrame::Input { seq: 1, .. }))
    )
}

#[test]
fn a_write_after_the_registry_moved_on_is_refused() {
    // A transport registered before a cutover carries a mark the registry no longer hands out.
    let registry = Registry::new();
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let dummy = TcpStream::connect(other.local_addr().unwrap()).unwrap();
    let stale_mark = registry.register(&dummy).unwrap().mark();
    registry.cutover();
    assert!(!registry.current(stale_mark));
    assert!(
        !writer_delivers_an_input(&registry, stale_mark),
        "an input went out after the cutover"
    );
    // Positive control: under a current mark the same input is written.
    let fresh = Registry::new();
    let guard = fresh.register(&dummy).unwrap();
    assert!(writer_delivers_an_input(&fresh, guard.mark()));
}

#[test]
fn a_session_that_never_lists_waits_like_a_silent_address() {
    // Alive (heartbeats) but never a list: the first-list timeout backs the address off like `on_silent`
    // (5 s), so a peer that never lists is not redialled every second.
    let f = fake(PEER);
    f.list_gate.store(false, Ordering::Relaxed);
    let r = rig_with(
        HostParts::many_sessions(),
        WatchTimings {
            first_list_wait: Duration::from_millis(400),
            ..WatchTimings::default()
        },
    );
    r.see("a", f.port);
    wait_until("the watcher closing it", Duration::from_secs(4), || {
        f.conns().first().is_some_and(|c| c.eof)
    });
    thread::sleep(Duration::from_millis(3500));
    assert_eq!(
        f.conns().len(),
        1,
        "not redialled inside the silent wait: {:?}",
        f.conns()
    );
}

#[test]
fn the_roster_row_ends_when_the_connection_does() {
    // The reconnect pause delays the next dial, not the roster: the row leaves `Usable` at once.
    let f = fake(PEER);
    let r = rig();
    r.see("a", f.port);
    wait_until("a live row", Duration::from_secs(4), || {
        r.parts.directory.snapshot().iter().any(|row| row.live)
    });
    f.close_gate.store(true, Ordering::Relaxed);
    wait_until("the watcher closing", Duration::from_secs(4), || {
        f.conns().first().is_some_and(|c| c.eof)
    });
    thread::sleep(Duration::from_millis(400));
    assert!(
        !r.parts.directory.snapshot().iter().any(|row| row.live),
        "{:?}",
        r.parts.directory.snapshot()
    );
}

#[test]
fn a_second_address_that_claims_during_the_pause_is_not_redialled_while_it_lives() {
    // The first session ends and its roster claim is released at once, while its next dial still waits out the
    // pause: a second address of the instance may claim the entry in between. The older session's end must not
    // unmark the newer one, or its address is dialled (and closed unheard) over and over.
    let a = fake(PEER);
    let b = fake(PEER);
    let r = rig();
    r.see("a", a.port);
    wait_until("a live row", Duration::from_secs(4), || {
        r.parts.directory.snapshot().iter().any(|row| row.live)
    });
    a.close_gate.store(true, Ordering::Relaxed);
    wait_until("a closing", Duration::from_secs(4), || {
        a.conns().first().is_some_and(|c| c.eof)
    });
    r.see("b", b.port);
    wait_until("b session", Duration::from_secs(4), || {
        b.conns().iter().any(|c| c.got_hello)
    });
    thread::sleep(Duration::from_millis(3500));
    assert_eq!(b.conns().len(), 1, "b redialled while its session lives");
}

#[test]
fn an_already_connected_end_that_cannot_be_remembered_backs_the_address_off() {
    // The roster holds a claim of the instance that the candidate table does not know as live: the second
    // address cannot be remembered, so it waits like a silent one instead of being dialled over and over.
    let f = fake(PEER);
    let r = rig();
    r.parts
        .directory
        .claim(PEER, SocketAddrV4::new(Ipv4Addr::LOCALHOST, 1), "x")
        .expect("a claim");
    r.see("a", f.port);
    wait_until("the first connection", Duration::from_secs(4), || {
        !f.conns().is_empty()
    });
    thread::sleep(Duration::from_millis(3500));
    assert_eq!(f.conns().len(), 1, "{:?}", f.conns());
    assert!(
        f.conns().iter().all(|c| !c.got_hello),
        "closed without our Hello"
    );
}
