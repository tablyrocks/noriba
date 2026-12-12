//! Mirror watcher (#87): a host connects to the noriba peers in its table and fills
//! a remote inbox. Own binary: these timing-bound tests flaked beside the
//! publisher tests.

use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_gui::messaging::HostParts;
use noriba_gui::messaging::admission::{Admission, AdmissionLimits};
use noriba_gui::messaging::guard::{ProjectGuard, SystemClock};
use noriba_gui::messaging::mirror_publish::ScreenSnapshot;
use noriba_gui::messaging::mirror_watch::{InboxEvent, PeerKey, RemoteInbox};
use noriba_gui::messaging::{MessagingHost, gethostname};
use noriba_gui::state::ids::TerminalId;
use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::{DiscoveredPeer, DiscoveryService};
use noriba_messaging::handshake::{Endpoints, HandshakeFailure, Kind, Session, respond};
use noriba_messaging::mirror::{
    FrameWriter, HostOs, InputAction, InputKey, InputOutcome, MIRROR_VERSION, MirrorFrame,
    TerminalState, WireCursor, WireStatus, WireWaitKind,
};
use noriba_messaging::peers::PeerEvent;
use noriba_pty::WakeFn;
use noriba_terminal::{Cell, Row};

const PROJECT: &str = "watch-test";
const PASSCODE: &str = "correct horse battery staple";

fn host() -> MessagingHost {
    let wake: WakeFn = Arc::new(|| {});
    MessagingHost::new_with_discovery(
        PROJECT,
        zeroize::Zeroizing::new(PASSCODE.to_string()),
        wake,
        DiscoveryService::disabled(),
        // Several bare sessions at once from one IP: more budget and room than a project starts with (tickets
        // only arrive with the mirror sessions of Tasks 21b - 23b).
        HostParts::many_sessions(),
    )
    .expect("messaging host")
}

fn key() -> MasterKey {
    MasterKey::derive(PROJECT, PASSCODE)
}

/// The responder side of the handshake on an accepted socket, as a fake peer plays it: a guard and an admission
/// of its own (so it holds the budget it needs), the endpoints of this very socket and `own` as the announced
/// instance.
fn respond_as(
    s: &mut TcpStream,
    peer: std::net::SocketAddr,
    accept: &[Kind],
    own: [u8; 16],
) -> Result<Session, HandshakeFailure> {
    let ends = Endpoints::of_responder(s, peer).expect("endpoints of the accepted socket");
    let guard = ProjectGuard::new(Arc::new(SystemClock));
    let mut gate = Admission::new(AdmissionLimits::default())
        .admit(Ipv4Addr::LOCALHOST, &guard)
        .expect("a slot for the fake peer");
    respond(s, ends, &key(), CI_LAN, accept, own, &guard, &mut gate)
}

fn record(name: &str, host: &str, port: u16, ip: [u8; 4]) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: name.into(),
        project_tag: noriba_messaging::crypto::project_tag("noriba"),
        terminal_id: "t".into(),
        role: "dev".into(),
        host: host.into(),
        desc: None,
        port,
        addresses: vec![IpAddr::V4(Ipv4Addr::from(ip))],
    }
}

fn add(table: &noriba_messaging::peers::PeerTable, p: DiscoveredPeer) {
    table.apply(PeerEvent::Resolved(p));
}

fn wait_until(what: &str, d: Duration, f: impl Fn() -> bool) {
    let end = Instant::now() + d;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn with_inbox<T>(inbox: &Arc<Mutex<RemoteInbox>>, f: impl FnOnce(&RemoteInbox) -> T) -> T {
    f(&inbox.lock().unwrap())
}

fn state(id: [u8; 16]) -> TerminalState {
    TerminalState {
        id,
        name: "t".into(),
        role: "dev".into(),
        cols: 4,
        lines: 2,
        status: WireStatus::Idle,
        waiting: None,
        shares_screen: true,
    }
}

fn snapshot(id: [u8; 16], generation: u64, text: [&str; 2]) -> Arc<ScreenSnapshot> {
    let rows = text
        .iter()
        .map(|s| {
            let mut r = Row::blank(4);
            for (i, ch) in s.chars().enumerate() {
                r.cells[i] = Cell::new(ch);
            }
            r
        })
        .collect();
    Arc::new(ScreenSnapshot {
        id,
        generation,
        cols: 4,
        lines: 2,
        rows,
        cursor: WireCursor {
            col: 0,
            row: 0,
            visible: true,
            style: 0,
        },
    })
}

/// A publisher host `A` with one joined, screen-sharing terminal and a published list.
fn publisher() -> (MessagingHost, [u8; 16]) {
    let mut a = host();
    let tid = TerminalId::new();
    a.join(tid, "dev", None, true, false, true).unwrap();
    let id = *tid.into_uuid().as_bytes();
    a.publish_terminals(vec![state(id)], Vec::new());
    (a, id)
}

fn has_hello(inbox: &RemoteInbox) -> bool {
    inbox
        .events
        .iter()
        .any(|e| matches!(e, InboxEvent::Hello { .. }))
}

#[test]
fn a_watcher_connects_to_a_table_peer_and_fills_its_inbox() {
    let (a, _) = publisher();
    let b = host();
    add(
        &b.peers(),
        record("a", "peer-a", a.listener_port(), [127, 0, 0, 1]),
    );
    let inbox = b.remote_inbox();
    wait_until("Hello then Terminals", Duration::from_secs(3), || {
        with_inbox(&inbox, |i| {
            has_hello(i)
                && i.events
                    .iter()
                    .any(|e| matches!(e, InboxEvent::Terminals { .. }))
        })
    });
    with_inbox(&inbox, |i| {
        let hello = i
            .events
            .iter()
            .position(|e| matches!(e, InboxEvent::Hello { .. }))
            .unwrap();
        let terms = i
            .events
            .iter()
            .position(|e| matches!(e, InboxEvent::Terminals { .. }))
            .unwrap();
        assert!(hello < terms, "Hello comes first");
        match &i.events[hello] {
            InboxEvent::Hello { peer, .. } => assert_eq!(peer.instance, a.instance()),
            _ => unreachable!(),
        }
        match &i.events[terms] {
            InboxEvent::Terminals { all, .. } => {
                assert_eq!(all.len(), 1);
                assert_eq!(all[0].role, "dev");
            }
            _ => unreachable!(),
        }
    });
}

#[test]
fn wants_bring_the_screen_and_diffs_arrive_as_full_rows() {
    let (a, id) = publisher();
    let b = host();
    add(
        &b.peers(),
        record("a", "peer-a", a.listener_port(), [127, 0, 0, 1]),
    );
    let inbox = b.remote_inbox();
    wait_until("Hello", Duration::from_secs(3), || {
        with_inbox(&inbox, has_hello)
    });
    let peer = PeerKey {
        instance: a.instance(),
    };
    b.set_wants(&peer, vec![id]);
    wait_until("wants reach the publisher", Duration::from_secs(3), || {
        a.mirror_wants().contains(&id)
    });
    a.publish_screen(snapshot(id, 1, ["ab", ""]));
    wait_until("the full screen", Duration::from_secs(3), || {
        with_inbox(&inbox, |i| {
            i.screens
                .get(&(peer.clone(), id))
                .is_some_and(|s| s.rows.len() == 2 && s.rows[0].cells[0].ch == 'a')
        })
    });
    a.publish_screen(snapshot(id, 2, ["ab", "x"]));
    wait_until("the diff applied", Duration::from_secs(3), || {
        with_inbox(&inbox, |i| {
            i.screens.get(&(peer.clone(), id)).is_some_and(|s| {
                s.generation == 2
                    && s.rows.len() == s.lines as usize
                    && s.rows[1].cells[0].ch == 'x'
                    && s.rows[0].cells[1].ch == 'b'
            })
        })
    });
}

#[test]
fn two_records_of_one_peer_make_one_connection() {
    // A listener that counts the mirror connections it authenticates.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepted = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    {
        let accepted = accepted.clone();
        let stop = stop.clone();
        std::thread::spawn(move || {
            while let Ok((mut s, peer)) = listener.accept() {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                if respond_as(&mut s, peer, &[Kind::Message, Kind::Mirror], [0x55; 16]).is_ok() {
                    accepted.fetch_add(1, Ordering::SeqCst);
                }
                // Hold the stream open without sending: the watcher stays connected.
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(5));
                    drop(s);
                });
            }
        });
    }
    let b = host();
    // Both records name the local host, so both can reach the listener over loopback
    // on their own: without merging they would make two connections.
    let local = gethostname();
    add(&b.peers(), record("rec-1", &local, port, [127, 0, 0, 1]));
    add(&b.peers(), record("rec-2", &local, port, [10, 0, 0, 9]));
    wait_until("one connection", Duration::from_secs(3), || {
        accepted.load(Ordering::SeqCst) >= 1
    });
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(accepted.load(Ordering::SeqCst), 1);
    stop.store(true, Ordering::Relaxed);
    let _ = std::net::TcpStream::connect(("127.0.0.1", port));

    // The same shape against a real publisher: one viewer.
    let (a, _) = publisher();
    let c = host();
    add(
        &c.peers(),
        record("a-1", &local, a.listener_port(), [127, 0, 0, 1]),
    );
    add(
        &c.peers(),
        record("a-2", &local, a.listener_port(), [10, 0, 0, 9]),
    );
    wait_until("a viewer", Duration::from_secs(3), || a.viewers() == 1);
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(a.viewers(), 1);
}

#[test]
fn a_watcher_never_connects_to_its_own_instance() {
    let b = host();
    add(
        &b.peers(),
        record("me", "peer-b", b.listener_port(), [127, 0, 0, 1]),
    );
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(b.viewers(), 0);
    with_inbox(&b.remote_inbox(), |i| {
        assert!(i.events.is_empty(), "{:?}", i.events);
    });
}

#[test]
fn a_peer_that_refuses_the_mirror_kind_is_not_dialled_again_at_once() {
    // Plays a peer that answers the message kind only and so refuses a mirror connection.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let attempts = Arc::new(AtomicUsize::new(0));
    {
        let attempts = attempts.clone();
        std::thread::spawn(move || {
            while let Ok((mut s, peer)) = listener.accept() {
                attempts.fetch_add(1, Ordering::SeqCst);
                let _ = respond_as(&mut s, peer, &[Kind::Message], [0x55; 16]);
            }
        });
    }
    let b = host();
    add(&b.peers(), record("old", "peer-old", port, [127, 0, 0, 1]));
    wait_until("a first attempt", Duration::from_secs(2), || {
        attempts.load(Ordering::SeqCst) >= 1
    });
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(attempts.load(Ordering::SeqCst), 1);
    with_inbox(&b.remote_inbox(), |i| assert!(i.events.is_empty()));
}

#[test]
fn losing_the_publisher_reports_peer_lost_then_reconnects() {
    let (a, _) = publisher();
    let b = host();
    add(
        &b.peers(),
        record("a", "peer-a", a.listener_port(), [127, 0, 0, 1]),
    );
    let inbox = b.remote_inbox();
    wait_until("Hello", Duration::from_secs(3), || {
        with_inbox(&inbox, has_hello)
    });
    drop(a);
    wait_until("PeerLost", Duration::from_secs(5), || {
        with_inbox(&inbox, |i| {
            i.events
                .iter()
                .any(|e| matches!(e, InboxEvent::PeerLost { .. }))
        })
    });
    inbox.lock().unwrap().events.clear();

    // Rebinding the old port is unreliable, so the new host appears under the
    // same record name on its own port (the old record goes first).
    let (a2, _) = publisher();
    b.peers().apply(PeerEvent::Removed {
        fullname: "a".into(),
    });
    add(
        &b.peers(),
        record("a", "peer-a", a2.listener_port(), [127, 0, 0, 1]),
    );
    wait_until("a fresh Hello", Duration::from_secs(8), || {
        with_inbox(&inbox, |i| {
            i.events.iter().any(
                |e| matches!(e, InboxEvent::Hello { peer, .. } if peer.instance == a2.instance()),
            )
        })
    });
}

/// Spec 5.4: an mDNS Goodbye (or the TTL) changes nothing about a live authenticated session. The record is
/// gone, the connection and its roster row stay.
#[test]
fn a_record_leaving_the_table_does_not_close_a_live_session() {
    let (a, _) = publisher();
    let b = host();
    add(
        &b.peers(),
        record("a", "peer-a", a.listener_port(), [127, 0, 0, 1]),
    );
    let inbox = b.remote_inbox();
    wait_until("Hello", Duration::from_secs(3), || {
        with_inbox(&inbox, has_hello)
    });
    wait_until("a usable roster row", Duration::from_secs(3), || {
        b.directory().snapshot().iter().any(|r| r.live)
    });
    inbox.lock().unwrap().events.clear();

    // A Goodbye (or the TTL) removes the record; A itself is still up.
    b.peers().apply(PeerEvent::Removed {
        fullname: "a".into(),
    });
    std::thread::sleep(Duration::from_millis(2500));
    with_inbox(&inbox, |i| {
        assert!(
            !i.events
                .iter()
                .any(|e| matches!(e, InboxEvent::PeerLost { .. })),
            "{:?}",
            i.events
        );
    });
    assert_eq!(a.viewers(), 1, "the session is still open");
    assert!(
        b.directory().snapshot().iter().any(|r| r.live),
        "the roster row stays"
    );
}

#[test]
fn a_screen_for_a_terminal_the_peer_never_listed_is_ignored() {
    let mut a = host();
    let tid = TerminalId::new();
    a.join(tid, "dev", None, true, false, true).unwrap();
    let id = *tid.into_uuid().as_bytes();
    // The list A publishes does not name the terminal it sends a screen for.
    a.publish_terminals(vec![], Vec::new());
    let b = host();
    add(
        &b.peers(),
        record("a", "peer-a", a.listener_port(), [127, 0, 0, 1]),
    );
    let inbox = b.remote_inbox();
    wait_until("Hello", Duration::from_secs(3), || {
        with_inbox(&inbox, has_hello)
    });
    let peer = PeerKey {
        instance: a.instance(),
    };
    b.set_wants(&peer, vec![id]);
    wait_until("wants reach the publisher", Duration::from_secs(3), || {
        a.mirror_wants().contains(&id)
    });
    a.publish_screen(snapshot(id, 1, ["ab", ""]));
    std::thread::sleep(Duration::from_millis(800));
    with_inbox(&inbox, |i| {
        assert!(
            i.screens.is_empty(),
            "an unlisted terminal's screen was kept"
        );
    });

    // Once listed, the same terminal's screens are taken.
    a.publish_terminals(vec![state(id)], Vec::new());
    wait_until("the list", Duration::from_secs(3), || {
        with_inbox(&inbox, |i| {
            i.events
                .iter()
                .any(|e| matches!(e, InboxEvent::Terminals { all, .. } if all.len() == 1))
        })
    });
    a.publish_screen(snapshot(id, 2, ["cd", ""]));
    wait_until("the listed screen", Duration::from_secs(3), || {
        with_inbox(&inbox, |i| i.screens.contains_key(&(peer.clone(), id)))
    });
}

// ---- Remote input (v0.5.17): the viewer side's outbox ----

enum Ctl {
    Frame(MirrorFrame),
    /// Ends the current connection (the listener keeps accepting).
    Close,
}

/// A fake publisher: a listener that speaks the mirror protocol by hand, says
/// `Hello` with a chosen `app_version` and reports every frame it receives.
struct FakePublisher {
    port: u16,
    instance: [u8; 16],
    frames: Receiver<(Instant, MirrorFrame)>,
    ctl: Sender<Ctl>,
}

impl FakePublisher {
    fn start(app_version: &str) -> Self {
        Self::start_announcing(app_version, [0x77; 16], [0x77; 16])
    }

    /// A publisher whose handshake announces `session_instance` while its `Hello` names `instance`.
    fn start_announcing(app_version: &str, session_instance: [u8; 16], instance: [u8; 16]) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (ftx, frames) = mpsc::channel();
        let (ctl, crx) = mpsc::channel::<Ctl>();
        let app_version = app_version.to_string();
        std::thread::spawn(move || {
            while let Ok((mut s, peer)) = listener.accept() {
                let Ok(session) = respond_as(&mut s, peer, &[Kind::Mirror], session_instance)
                else {
                    continue;
                };
                let mut out: FrameWriter = session.send;
                let mut input = session.recv;
                let mut rs = s.try_clone().unwrap();
                let tx = ftx.clone();
                std::thread::spawn(move || {
                    while let Ok(bytes) = input.read(&mut rs) {
                        let Ok(f) = MirrorFrame::decode(&bytes) else {
                            break;
                        };
                        if tx.send((Instant::now(), f)).is_err() {
                            break;
                        }
                    }
                });
                let hello = MirrorFrame::Hello {
                    v: MIRROR_VERSION,
                    instance,
                    host: "fake".into(),
                    os: HostOs::Other,
                    app_version: app_version.clone(),
                    // The fake publisher is a hand-rolled test peer with no messaging listener.
                    listen_port: 0,
                };
                if out.write(&mut s, &hello.encode()).is_err() {
                    continue;
                }
                loop {
                    match crx.recv_timeout(Duration::from_millis(20)) {
                        Ok(Ctl::Frame(f)) => {
                            let _ = out.write(&mut s, &f.encode());
                        }
                        Ok(Ctl::Close) => {
                            let _ = s.shutdown(Shutdown::Both);
                            break;
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(_) => return,
                    }
                }
            }
        });
        Self {
            port,
            instance,
            frames,
            ctl,
        }
    }

    fn peer(&self) -> PeerKey {
        PeerKey {
            instance: self.instance,
        }
    }

    fn send(&self, f: MirrorFrame) {
        self.ctl.send(Ctl::Frame(f)).unwrap();
    }

    /// Frames received within `d` (waits the whole time).
    fn drain_for(&self, d: Duration) -> Vec<(Instant, MirrorFrame)> {
        let end = Instant::now() + d;
        let mut out = Vec::new();
        while let Ok(item) = self
            .frames
            .recv_timeout(end.saturating_duration_since(Instant::now()))
        {
            out.push(item);
        }
        out
    }

    fn next_input(&self, d: Duration) -> Option<(Instant, u64, InputAction)> {
        let end = Instant::now() + d;
        loop {
            let (at, f) = self
                .frames
                .recv_timeout(end.saturating_duration_since(Instant::now()))
                .ok()?;
            if let MirrorFrame::Input { seq, action, .. } = f {
                return Some((at, seq, action));
            }
        }
    }
}

fn watch(fake: &FakePublisher) -> (MessagingHost, Arc<Mutex<RemoteInbox>>) {
    let b = host();
    add(
        &b.peers(),
        record("fake", "peer-fake", fake.port, [127, 0, 0, 1]),
    );
    let inbox = b.remote_inbox();
    wait_until("Hello", Duration::from_secs(3), || {
        with_inbox(&inbox, has_hello)
    });
    (b, inbox)
}

#[test]
fn hello_app_version_reaches_the_inbox() {
    let fake = FakePublisher::start("0.5.17");
    let (_b, inbox) = watch(&fake);
    with_inbox(&inbox, |i| {
        assert!(i.events.iter().any(
            |e| matches!(e, InboxEvent::Hello { app_version, .. } if app_version == "0.5.17")
        ));
    });
}

#[test]
fn a_long_app_version_is_cut_to_32_characters() {
    let fake = FakePublisher::start(&format!("0.5.17-{}", "x".repeat(100)));
    let (_b, inbox) = watch(&fake);
    with_inbox(&inbox, |i| {
        let v = i
            .events
            .iter()
            .find_map(|e| match e {
                InboxEvent::Hello { app_version, .. } => Some(app_version.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(v.chars().count(), 32);
    });
}

#[test]
fn three_quick_inputs_are_written_in_order() {
    let fake = FakePublisher::start("0.5.17");
    let (b, _inbox) = watch(&fake);
    let t = [3u8; 16];
    let sent = Instant::now();
    assert!(b.send_remote_input(&fake.peer(), 1, t, InputAction::Key(InputKey::Down)));
    assert!(b.send_remote_input(&fake.peer(), 2, t, InputAction::Key(InputKey::Down)));
    assert!(b.send_remote_input(&fake.peer(), 3, t, InputAction::Key(InputKey::Enter)));
    let mut seqs = Vec::new();
    let mut first_at = None;
    while seqs.len() < 3 {
        let (at, seq, _) = fake
            .next_input(Duration::from_secs(3))
            .expect("an Input frame");
        first_at.get_or_insert(at);
        seqs.push(seq);
    }
    assert_eq!(seqs, vec![1, 2, 3]);
    assert!(
        first_at.unwrap().duration_since(sent) < Duration::from_millis(100),
        "the writer waited for its turn: {:?}",
        first_at.unwrap().duration_since(sent)
    );
}

#[test]
fn input_result_reaches_the_inbox() {
    let fake = FakePublisher::start("0.5.17");
    let (_b, inbox) = watch(&fake);
    fake.send(MirrorFrame::InputResult {
        seq: 2,
        outcome: InputOutcome::Delivered,
    });
    wait_until("InputResult", Duration::from_secs(3), || {
        with_inbox(&inbox, |i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    InboxEvent::InputResult {
                        seq: 2,
                        outcome: InputOutcome::Delivered,
                        ..
                    }
                )
            })
        })
    });
}

#[test]
fn queued_inputs_are_dropped_when_the_connection_ends() {
    let fake = FakePublisher::start("0.5.17");
    let (b, inbox) = watch(&fake);
    // Keep the writer from taking them, so they are still queued at the end.
    b.test_hold_remote_input_writers(true);
    let t = [3u8; 16];
    for seq in [11, 12, 13] {
        assert!(b.send_remote_input(&fake.peer(), seq, t, InputAction::Text("y".into())));
    }
    fake.ctl.send(Ctl::Close).unwrap();
    wait_until("InputDropped", Duration::from_secs(5), || {
        with_inbox(&inbox, |i| {
            i.events.iter().any(
                |e| matches!(e, InboxEvent::InputDropped { seqs, .. } if *seqs == vec![11, 12, 13]),
            )
        })
    });
    assert!(
        !b.send_remote_input(&fake.peer(), 14, t, InputAction::Text("y".into())),
        "no connection, nothing is queued"
    );
    b.test_hold_remote_input_writers(false);
    // The watcher reconnects to the same listener; none of the dropped inputs follow.
    wait_until("a second Hello", Duration::from_secs(5), || {
        with_inbox(&inbox, |i| {
            i.events
                .iter()
                .filter(|e| matches!(e, InboxEvent::Hello { .. }))
                .count()
                >= 2
        })
    });
    let frames = fake.drain_for(Duration::from_millis(1200));
    assert!(
        !frames
            .iter()
            .any(|(_, f)| matches!(f, MirrorFrame::Input { .. })),
        "{frames:?}"
    );
}

#[test]
fn nothing_is_written_to_a_peer_older_than_0_5_17() {
    let fake = FakePublisher::start("0.5.16");
    let (b, inbox) = watch(&fake);
    let t = [3u8; 16];
    assert!(!b.send_remote_input(&fake.peer(), 1, t, InputAction::Text("y".into())));
    assert!(!b.send_remote_input(&fake.peer(), 2, t, InputAction::Key(InputKey::Enter)));
    let frames = fake.drain_for(Duration::from_millis(800));
    assert!(
        frames.iter().all(|(_, f)| matches!(
            f,
            MirrorFrame::Hello { .. } | MirrorFrame::Wants { .. } | MirrorFrame::Heartbeat
        )),
        "{frames:?}"
    );
    with_inbox(&inbox, |i| {
        assert!(
            !i.events
                .iter()
                .any(|e| matches!(e, InboxEvent::PeerLost { .. })),
            "the connection ended"
        );
    });
}

#[test]
fn sending_without_a_connection_returns_false() {
    let b = host();
    let peer = PeerKey { instance: [9; 16] };
    assert!(!b.send_remote_input(&peer, 1, [3; 16], InputAction::Key(InputKey::Enter)));
}

#[test]
fn terminals_v2_reaches_the_inbox_with_its_kinds() {
    let fake = FakePublisher::start("0.5.25");
    let (_b, inbox) = watch(&fake);
    let id = [3; 16];
    fake.send(MirrorFrame::TerminalsV2 {
        all: vec![state(id)],
        kinds: vec![(id, WireWaitKind::Auth)],
    });
    wait_until("TerminalsV2 in the inbox", Duration::from_secs(3), || {
        with_inbox(&inbox, |i| {
            i.events.iter().any(|e| {
                matches!(e, InboxEvent::Terminals { kinds, .. }
                    if kinds == &vec![(id, WireWaitKind::Auth)])
            })
        })
    });
}

#[test]
fn a_plain_terminals_frame_has_no_kinds() {
    let fake = FakePublisher::start("0.5.25");
    let (_b, inbox) = watch(&fake);
    let id = [3; 16];
    fake.send(MirrorFrame::Terminals {
        all: vec![state(id)],
    });
    wait_until("Terminals in the inbox", Duration::from_secs(3), || {
        with_inbox(&inbox, |i| {
            i.events.iter().any(|e| {
                matches!(e, InboxEvent::Terminals { all, kinds, .. }
                    if all.len() == 1 && kinds.is_empty())
            })
        })
    });
}

/// A peer whose `Hello` names another instance than its handshake authenticated is closed: the watcher
/// never shows it.
#[test]
fn a_hello_naming_another_instance_than_the_handshake_is_not_shown() {
    let fake = FakePublisher::start_announcing("0.5.17", [0x66; 16], [0x77; 16]);
    let b = host();
    add(
        &b.peers(),
        record("liar", "peer-liar", fake.port, [127, 0, 0, 1]),
    );
    // Positive control: the watcher completed the handshake and spoke (its own Hello reached the fake
    // publisher), so the absence below is the identity check, not a connection that never happened.
    let mut saw_own_hello = false;
    let end = Instant::now() + Duration::from_secs(3);
    while let Ok((_, f)) = fake
        .frames
        .recv_timeout(end.saturating_duration_since(Instant::now()))
    {
        if matches!(f, MirrorFrame::Hello { .. }) {
            saw_own_hello = true;
            break;
        }
    }
    assert!(
        saw_own_hello,
        "the watcher never reached the fake publisher"
    );
    std::thread::sleep(Duration::from_millis(1500));
    with_inbox(&b.remote_inbox(), |i| {
        assert!(
            !i.events
                .iter()
                .any(|e| matches!(e, InboxEvent::Hello { .. })),
            "{:?}",
            i.events
        );
    });
}

#[test]
fn the_watcher_announces_its_own_listener_port_in_its_hello() {
    let fake = FakePublisher::start("0.5.31");
    let (b, _inbox) = watch(&fake);
    let frames = fake.drain_for(Duration::from_millis(500));
    let announced = frames.iter().find_map(|(_, f)| match f {
        MirrorFrame::Hello { listen_port, .. } => Some(*listen_port),
        _ => None,
    });
    assert_eq!(
        announced,
        Some(b.listener_port()),
        "the watcher's Hello names its own host's listener: {frames:?}"
    );
}
