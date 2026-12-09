//! Tests of `mirror_watch.rs`.

use super::*;
use std::net::{IpAddr, Ipv4Addr};

fn peer(name: &str, host: &str, port: u16, ip: [u8; 4]) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: name.into(),
        project_tag: "h".into(),
        terminal_id: "t".into(),
        role: "r".into(),
        host: host.into(),
        desc: None,
        port,
        addresses: vec![IpAddr::V4(Ipv4Addr::from(ip))],
    }
}

#[test]
fn records_of_one_process_merge_into_one_endpoint() {
    let list = [
        peer("a", "Box", 4000, [192, 168, 0, 5]),
        peer("b", "box", 4000, [10, 0, 0, 9]),
        peer("c", "box", 4001, [10, 0, 0, 9]),
        peer("d", "other", 4000, [10, 0, 0, 9]),
    ];
    let eps = endpoints(&list, "me");
    assert_eq!(eps.len(), 3);
    assert_eq!(eps[0].1.len(), 2);
}

#[test]
fn a_rejected_peer_waits_the_old_peer_backoff_and_failures_climb_the_steps() {
    assert_eq!(retry_delay(ClientEnd::Rejected, 1), OLD_PEER_BACKOFF);
    assert_eq!(retry_delay(ClientEnd::Unreachable, 1), BACKOFF[0]);
    assert_eq!(retry_delay(ClientEnd::Unreachable, 3), BACKOFF[2]);
    assert_eq!(retry_delay(ClientEnd::Unreachable, 40), BACKOFF[3]);
    assert_eq!(
        retry_delay(ClientEnd::Ended { hello: true }, 0),
        RECONNECT_DELAY
    );
}

#[test]
fn dropping_the_watcher_stops_its_thread() {
    let watcher = MirrorWatcher::start(
        PeerTable::new(),
        MasterKey::derive("p", "c"),
        OwnHost {
            instance: [1; 16],
            hostname: "h".into(),
            listen_port: 0,
        },
        Arc::new(|| {}),
        Arc::new(AtomicBool::new(false)),
        ProjectGuard::new(Arc::new(crate::messaging::guard::SystemClock)),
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
        },
        Arc::new(|| {}),
        Arc::new(AtomicBool::new(false)),
        ProjectGuard::new(Arc::new(crate::messaging::guard::SystemClock)),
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
        watcher.forget_peer(&peer);
        assert_eq!(watcher.test_desired_len(), 0);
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
    let outbox = Outbox::default();
    let peer = PeerKey { instance: [1; 16] };
    let conn = outbox.open(&peer, true, true);
    assert!(outbox.send_seen(&peer, [2; 16], 3));
    let mut last_sent = None;

    let first = next_frame(&conn, Some(vec![[2; 16]]), &mut last_sent, false);
    let second = next_frame(&conn, Some(vec![[2; 16]]), &mut last_sent, false);
    let third = next_frame(&conn, Some(vec![[2; 16]]), &mut last_sent, false);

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
    assert_eq!(
        next_frame(&conn, None, &mut last_sent, true),
        Some(MirrorFrame::Heartbeat)
    );
}

fn test_shared() -> Shared {
    Shared {
        inbox: Arc::new(Mutex::new(RemoteInbox::default())),
        desired: Mutex::new(HashMap::new()),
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

fn peer_lost_or_gone(shared: &Shared) -> Vec<String> {
    lock(&shared.inbox)
        .events
        .iter()
        .filter(|e| matches!(e, InboxEvent::PeerLost { .. } | InboxEvent::PeerGone { .. }))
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
    let old = shared.outbox.open(&p, true, true);
    let new = shared.outbox.open(&p, true, true);
    shared.heard(&p);
    shared.put_screen(&p, [1; 16], screen());

    end_session(&shared, p.clone(), &old);
    assert!(
        peer_lost_or_gone(&shared).is_empty(),
        "{:?}",
        peer_lost_or_gone(&shared)
    );
    assert!(lock(&shared.last_heard).contains_key(&p));
    assert!(
        lock(&shared.inbox)
            .screens
            .contains_key(&(p.clone(), [1; 16]))
    );

    end_session(&shared, p.clone(), &new);
    assert_eq!(
        peer_lost_or_gone(&shared).len(),
        1,
        "the live session ending is a loss"
    );
    assert!(!lock(&shared.last_heard).contains_key(&p));
    assert!(lock(&shared.inbox).screens.is_empty());
}

/// #249: an endpoint that left the table reports its peer gone only when no
/// other connection holds that peer.
#[test]
fn a_left_endpoint_reports_its_peer_gone_only_without_a_live_connection() {
    let shared = test_shared();
    let p = PeerKey { instance: [8; 16] };
    let conn = shared.outbox.open(&p, true, true);
    report_peer_gone(&shared, p.clone());
    assert!(
        peer_lost_or_gone(&shared).is_empty(),
        "a live connection holds it"
    );
    shared.outbox.close(&p, &conn, || {});
    report_peer_gone(&shared, p.clone());
    assert_eq!(peer_lost_or_gone(&shared).len(), 1);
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
    let old = shared.outbox.open(&p, true, true);
    let new = shared.outbox.open(&p, true, true);
    report_stale(&shared, &p, &old);
    assert_eq!(
        stale_events(&shared),
        0,
        "the replaced session is not the peer's link"
    );
    report_stale(&shared, &p, &new);
    assert_eq!(stale_events(&shared), 1);
}
