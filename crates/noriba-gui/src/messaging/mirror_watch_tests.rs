//! Tests of `mirror_watch.rs`.

use super::*;

#[test]
fn dropping_the_watcher_stops_its_thread() {
    let watcher = MirrorWatcher::start(
        PeerTable::new(),
        MasterKey::derive("p", "c"),
        OwnHost {
            instance: [1; 16],
            hostname: "h".into(),
            listen_port: 0,
            tag: [0; 32],
        },
        Arc::new(|| {}),
        Arc::new(AtomicBool::new(false)),
        HostParts::standalone(),
    );
    let exited = watcher.exited.clone();
    assert!(!exited.load(Ordering::Acquire));
    drop(watcher);
    let end = Instant::now() + Duration::from_secs(2);
    while !exited.load(Ordering::Acquire) {
        assert!(
            Instant::now() < end,
            "the watch thread outlived its watcher"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn forgotten_peers_free_their_wants_entry_so_new_peers_always_get_one() {
    let watcher = MirrorWatcher::start(
        PeerTable::new(),
        MasterKey::derive("p", "c"),
        OwnHost {
            instance: [1; 16],
            hostname: "h".into(),
            listen_port: 0,
            tag: [0; 32],
        },
        Arc::new(|| {}),
        Arc::new(AtomicBool::new(false)),
        HostParts::standalone(),
    );
    for n in 0..300u16 {
        let mut instance = [0u8; 16];
        instance[..2].copy_from_slice(&n.to_be_bytes());
        let peer = PeerKey { instance };
        watcher.set_wants(&peer, vec![[7; 16]]);
        assert_eq!(
            lock(&watcher.shared.desired).get(&peer),
            Some(&vec![[7; 16]]),
            "peer {n} got no Wants"
        );
        watcher.set_fit(&peer, None, false);
        assert!(
            lock(&watcher.shared.desired_fits).contains_key(&peer),
            "peer {n} got no Fit"
        );
        watcher.forget_peer(&peer);
        assert_eq!(watcher.test_desired_len(), 0);
        assert!(lock(&watcher.shared.desired_fits).is_empty());
    }
}

#[test]
fn the_cursor_is_clamped_into_the_screen() {
    let c = WireCursor {
        col: 500,
        row: 900,
        visible: true,
        style: 0,
    };
    let c = clamp_cursor(c, 80, 24);
    assert_eq!((c.col, c.row), (79, 23));
}

#[test]
fn a_newer_terminal_list_replaces_an_undrained_one_of_the_same_peer() {
    let shared = Shared {
        inbox: Arc::new(Mutex::new(RemoteInbox::default())),
        desired: Mutex::new(HashMap::new()),
        desired_fits: Mutex::new(HashMap::new()),
        fit_rev: AtomicU64::new(0),
        last_heard: Mutex::new(HashMap::new()),
        outbox: Outbox::default(),
        wake: Arc::new(|| {}),
    };
    let p = PeerKey { instance: [1; 16] };
    let q = PeerKey { instance: [2; 16] };
    for peer in [&p, &q, &p] {
        shared.push(InboxEvent::Terminals {
            peer: peer.clone(),
            all: Vec::new(),
            kinds: Vec::new(),
        });
    }
    assert_eq!(lock(&shared.inbox).events.len(), 2);
}

/// #155: a `Seen` is only valid for a wanted terminal, so a changed `Wants`
/// queued in the same turn goes out first.
#[test]
fn a_changed_wants_goes_out_before_a_queued_seen() {
    let shared = test_shared();
    let peer = PeerKey { instance: [1; 16] };
    let conn = shared.outbox.open(&peer, true, true, true);
    assert!(shared.outbox.send_seen(&peer, [2; 16], 3));
    lock(&shared.desired).insert(peer.clone(), vec![[2; 16]]);
    let mut sent = Sent::default();
    let mut next = |idle| next_frame(&shared, &peer, &conn, &mut sent, idle);

    let first = next(false);
    let second = next(false);
    let third = next(false);

    assert_eq!(
        first,
        Some(MirrorFrame::Wants {
            terminals: vec![[2; 16]]
        })
    );
    assert_eq!(
        second,
        Some(MirrorFrame::Seen {
            terminal: [2; 16],
            epoch: 3
        })
    );
    assert_eq!(third, None);
    assert_eq!(next(true), Some(MirrorFrame::Heartbeat));
}

fn test_shared() -> Shared {
    Shared {
        inbox: Arc::new(Mutex::new(RemoteInbox::default())),
        desired: Mutex::new(HashMap::new()),
        desired_fits: Mutex::new(HashMap::new()),
        fit_rev: AtomicU64::new(0),
        last_heard: Mutex::new(HashMap::new()),
        outbox: Outbox::default(),
        wake: Arc::new(|| {}),
    }
}

fn screen() -> ScreenUpdate {
    ScreenUpdate {
        rows: Vec::new(),
        cols: 1,
        lines: 1,
        cursor: noriba_messaging::mirror::WireCursor {
            col: 0,
            row: 0,
            visible: true,
            style: 0,
        },
        generation: 1,
    }
}

fn peer_lost(shared: &Shared) -> Vec<String> {
    lock(&shared.inbox)
        .events
        .iter()
        .filter(|e| matches!(e, InboxEvent::PeerLost { .. }))
        .map(|e| format!("{e:?}"))
        .collect()
}

/// #249: the same peer process re-reached at a second endpoint (its TXT host
/// changed) says `Hello` there, and that `open` shuts the first session. The
/// first session ending must not take the peer's screens, receipt time or
/// link from the live second one; the second one ending still does.
#[test]
fn ending_a_replaced_session_leaves_the_peer_to_its_new_connection() {
    let shared = test_shared();
    let p = PeerKey { instance: [7; 16] };
    let old = shared.outbox.open(&p, true, true, true);
    let new = shared.outbox.open(&p, true, true, true);
    shared.heard(&p);
    shared.put_screen(&p, [1; 16], screen());

    end_session(&shared, p.clone(), &old);
    assert!(peer_lost(&shared).is_empty(), "{:?}", peer_lost(&shared));
    assert!(lock(&shared.last_heard).contains_key(&p));
    assert!(
        lock(&shared.inbox)
            .screens
            .contains_key(&(p.clone(), [1; 16]))
    );

    end_session(&shared, p.clone(), &new);
    assert_eq!(
        peer_lost(&shared).len(),
        1,
        "the live session ending is a loss"
    );
    assert!(!lock(&shared.last_heard).contains_key(&p));
    assert!(lock(&shared.inbox).screens.is_empty());
}

fn stale_events(shared: &Shared) -> usize {
    lock(&shared.inbox)
        .events
        .iter()
        .filter(|e| matches!(e, InboxEvent::PeerStale { stale: true, .. }))
        .count()
}

/// #249 review: a replaced session whose old path went silent times out
/// after the peer said `Hello` on a new endpoint; it must not mark the live
/// peer stale. The current session timing out still does.
#[test]
fn only_the_current_session_timing_out_marks_the_peer_stale() {
    let shared = test_shared();
    let p = PeerKey { instance: [9; 16] };
    let old = shared.outbox.open(&p, true, true, true);
    let new = shared.outbox.open(&p, true, true, true);
    report_stale(&shared, &p, &old);
    assert_eq!(
        stale_events(&shared),
        0,
        "the replaced session is not the peer's link"
    );
    report_stale(&shared, &p, &new);
    assert_eq!(stale_events(&shared), 1);
}
