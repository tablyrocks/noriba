//! Tests of how the watcher dials and runs a mirror session (spec 5.2 offer plan, 5.4 claim / first list /
//! ticket install, 5.7 sender side). A scripted fake publisher plays the responder over loopback.

use super::mirror_watch_dial::{DialEnd, classify_failure};
use super::*;
use crate::messaging::admission::{Admission, AdmissionLimits};
use crate::messaging::guard::{ProjectGuard, SystemClock};
use crate::messaging::registry::Registry;
use crate::messaging::watch_targets::WatchTargets;
use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::discovery::DiscoveredPeer;
use noriba_messaging::handshake::{
    Endpoints, HandshakeError, HandshakeFailure, Kind, PendingTicket, Session, Stage, TicketCopy,
    TicketPolicy, respond,
};
use noriba_messaging::mirror::{FrameWriter, MIRROR_VERSION, WireStatus};
use noriba_messaging::peers::PeerEvent;
use std::net::Shutdown;
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4, TcpListener};
use std::sync::atomic::AtomicUsize;
use zeroize::Zeroizing;

const OWN: [u8; 16] = [0xA0; 16];
const PEER: [u8; 16] = [0xB1; 16];

fn key() -> MasterKey {
    MasterKey::derive("p", "c")
}

fn wait_until(what: &str, d: Duration, f: impl Fn() -> bool) {
    let end = Instant::now() + d;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// What the fake saw of one connection.
#[derive(Default, Clone, Debug)]
struct ConnRec {
    /// The ticket id the connection offered (`ticket_for_offer` ran), if any.
    offered: Option<[u8; 16]>,
    /// The handshake passed.
    ok: bool,
    /// The watcher's `Hello` frame arrived.
    got_hello: bool,
    /// The watcher closed its side.
    eof: bool,
}

#[derive(Default)]
struct Seen {
    conns: Vec<ConnRec>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Answers the handshake like a publisher.
    Normal,
    /// Accepts and says nothing for a while (a silent address).
    Silent,
    /// Accepts and closes at once (EOF where msg2 should come).
    CloseAtOnce,
}

struct Cfg {
    instance: [u8; 16],
    /// The instance its `Hello` names.
    hello_instance: [u8; 16],
    key: MasterKey,
    mode: Mode,
    /// The first terminal list goes out once this is true.
    list_gate: Arc<AtomicBool>,
    /// The connection ends once this is true.
    close_gate: Arc<AtomicBool>,
    /// Waits before answering the first connection.
    stall_first: Duration,
    guard: ProjectGuard,
    admission: Arc<Admission>,
}

struct Fake {
    port: u16,
    seen: Arc<Mutex<Seen>>,
    list_gate: Arc<AtomicBool>,
    close_gate: Arc<AtomicBool>,
}

/// The responder's ticket policy, recording which ticket a connection offered.
struct Recording<'a> {
    guard: &'a ProjectGuard,
    seen: &'a Mutex<Seen>,
    idx: usize,
}

impl TicketPolicy for Recording<'_> {
    fn epoch(&self) -> u64 {
        self.guard.epoch()
    }

    fn ticket_for_offer(&self, id: &[u8; 16], peer: &[u8; 16]) -> Option<(TicketCopy, u64)> {
        lock(self.seen).conns[self.idx].offered = Some(*id);
        self.guard.ticket_for_offer(id, peer)
    }

    fn accept_offer(&self, id: &[u8; 16], epoch: u64, counter: u64) -> bool {
        self.guard.accept_offer(id, epoch, counter)
    }

    fn mark_used(&self, id: &[u8; 16], epoch: u64) {
        self.guard.mark_used(id, epoch);
    }
}

fn terminal(id: u8) -> TerminalState {
    TerminalState {
        id: [id; 16],
        name: "t".into(),
        role: "dev".into(),
        cols: 4,
        lines: 2,
        status: WireStatus::Idle,
        waiting: None,
        shares_screen: true,
    }
}

fn serve(mut s: TcpStream, cfg: Arc<Cfg>, seen: Arc<Mutex<Seen>>, idx: usize) {
    if idx == 0 && !cfg.stall_first.is_zero() {
        thread::sleep(cfg.stall_first);
    }
    match cfg.mode {
        Mode::Silent => {
            thread::sleep(Duration::from_secs(4));
            return;
        }
        Mode::CloseAtOnce => return,
        Mode::Normal => {}
    }
    let policy = Recording {
        guard: &cfg.guard,
        seen: &seen,
        idx,
    };
    let Ok(ends) = Endpoints::of_responder(&s) else {
        return;
    };
    let Some(mut gate) = cfg.admission.admit(Ipv4Addr::LOCALHOST, &cfg.guard) else {
        return;
    };
    let session: Session = match respond(
        &mut s,
        ends,
        &cfg.key,
        CI_LAN,
        &[Kind::Mirror],
        cfg.instance,
        &policy,
        &mut gate,
    ) {
        Ok(s) => s,
        Err(_) => return,
    };
    lock(&seen).conns[idx].ok = true;
    let Session {
        send: mut out,
        recv: mut input,
        ..
    } = session;
    let mut rs = s.try_clone().unwrap();
    {
        let seen = seen.clone();
        thread::spawn(move || {
            loop {
                match input.read(&mut rs) {
                    Ok(bytes) => {
                        if matches!(MirrorFrame::decode(&bytes), Ok(MirrorFrame::Hello { .. })) {
                            lock(&seen).conns[idx].got_hello = true;
                        }
                    }
                    Err(_) => {
                        lock(&seen).conns[idx].eof = true;
                        return;
                    }
                }
            }
        });
    }
    let hello = MirrorFrame::Hello {
        v: MIRROR_VERSION,
        instance: cfg.hello_instance,
        host: "fake".into(),
        os: HostOs::Other,
        app_version: "0.13.0".into(),
        listen_port: 0,
    };
    if out.write(&mut s, &hello.encode()).is_err() {
        return;
    }
    let mut listed = false;
    while !cfg.close_gate.load(Ordering::Relaxed) {
        if !listed && cfg.list_gate.load(Ordering::Relaxed) {
            listed = true;
            let list = MirrorFrame::Terminals {
                all: vec![terminal(7)],
            };
            if out.write(&mut s, &list.encode()).is_err() {
                return;
            }
        }
        if out.write(&mut s, &MirrorFrame::Heartbeat.encode()).is_err() {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let _ = s.shutdown(Shutdown::Both);
}

fn fake_with(instance: [u8; 16], mode: Mode, stall_first: Duration, key: MasterKey) -> Fake {
    fake_full(instance, instance, mode, stall_first, key)
}

fn fake_full(
    instance: [u8; 16],
    hello_instance: [u8; 16],
    mode: Mode,
    stall_first: Duration,
    key: MasterKey,
) -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Seen::default()));
    let list_gate = Arc::new(AtomicBool::new(true));
    let close_gate = Arc::new(AtomicBool::new(false));
    let guard = ProjectGuard::with_budget_cap(Arc::new(SystemClock), 64);
    let cfg = Arc::new(Cfg {
        instance,
        hello_instance,
        key,
        mode,
        list_gate: list_gate.clone(),
        close_gate: close_gate.clone(),
        stall_first,
        guard: guard.clone(),
        admission: Admission::new(AdmissionLimits {
            per_ip: 64,
            normal: 64,
            handshake: 64,
            threads: 128,
            ..AdmissionLimits::default()
        }),
    });
    {
        let seen = seen.clone();
        let cfg = cfg.clone();
        thread::spawn(move || {
            while let Ok((s, _)) = listener.accept() {
                let idx = {
                    let mut st = lock(&seen);
                    st.conns.push(ConnRec::default());
                    st.conns.len() - 1
                };
                let (cfg, seen) = (cfg.clone(), seen.clone());
                thread::spawn(move || serve(s, cfg, seen, idx));
            }
        });
    }
    Fake {
        port,
        seen,
        list_gate,
        close_gate,
    }
}

fn fake(instance: [u8; 16]) -> Fake {
    fake_with(instance, Mode::Normal, Duration::ZERO, key())
}

impl Fake {
    fn conns(&self) -> Vec<ConnRec> {
        lock(&self.seen).conns.clone()
    }

    fn addr(&self) -> SocketAddrV4 {
        SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.port)
    }

    /// The tickets offered, in connection order.
    fn offered(&self) -> Vec<[u8; 16]> {
        self.conns().iter().filter_map(|c| c.offered).collect()
    }
}

fn record(name: &str, ip: [u8; 4], port: u16) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: name.into(),
        project_tag: "h".into(),
        terminal_id: "t".into(),
        role: "r".into(),
        host: format!("host-{name}"),
        desc: None,
        port,
        addresses: vec![IpAddr::V4(Ipv4Addr::from(ip))],
    }
}

struct Rig {
    parts: HostParts,
    peers: Arc<PeerTable>,
    inbox: Arc<Mutex<RemoteInbox>>,
    _watcher: MirrorWatcher,
}

fn rig_with(parts: HostParts, timings: WatchTimings) -> Rig {
    parts.guard.set_own_instance(OWN);
    let peers = PeerTable::new();
    let watcher = MirrorWatcher::start_with_timings(
        peers.clone(),
        key(),
        OwnHost {
            instance: OWN,
            hostname: "me".into(),
            listen_port: 1,
        },
        Arc::new(|| {}),
        Arc::new(AtomicBool::new(false)),
        parts.clone(),
        timings,
    );
    Rig {
        parts,
        peers,
        inbox: watcher.inbox(),
        _watcher: watcher,
    }
}

fn rig() -> Rig {
    rig_with(HostParts::many_sessions(), WatchTimings::default())
}

impl Rig {
    fn see(&self, name: &str, port: u16) {
        self.peers
            .apply(PeerEvent::Resolved(record(name, [127, 0, 0, 1], port)));
    }
}

/// `n` tickets of `peer` in the guard, ids `[1; 16]` (oldest) to `[n; 16]` (newest).
fn give_tickets(guard: &ProjectGuard, peer: [u8; 16], n: u8) -> Vec<[u8; 16]> {
    (1..=n)
        .map(|i| {
            guard.install_ticket(PendingTicket {
                id: [i; 16],
                secret: Zeroizing::new([i; 32]),
                peer,
                epoch: guard.epoch(),
            });
            [i; 16]
        })
        .collect()
}

/// Names `addr` as `peer`'s verified listener (the guard keeps it while it holds a ticket of `peer`).
fn verified(guard: &ProjectGuard, peer: [u8; 16], addr: SocketAddrV4) {
    guard.record_verified_listener(guard.epoch(), peer, addr);
}

fn has_hello_of(inbox: &Arc<Mutex<RemoteInbox>>, instance: [u8; 16]) -> bool {
    lock(inbox)
        .events
        .iter()
        .any(|e| matches!(e, InboxEvent::Hello { peer, .. } if peer.instance == instance))
}

// ---- 5.2 the offer plan ----

#[test]
fn four_tickets_newest_used_first_then_one_bare_inside_one_deadline() {
    let f = fake(PEER);
    let r = rig();
    let ids = give_tickets(&r.parts.guard, PEER, 4);
    // The second ticket was used, so it goes first; the rest newest first.
    r.parts.guard.mark_used(&ids[1], r.parts.guard.epoch());
    verified(&r.parts.guard, PEER, f.addr());
    let begun = Instant::now();
    wait_until(
        "the bare try that finally passes",
        Duration::from_secs(5),
        || has_hello_of(&r.inbox, PEER),
    );
    assert_eq!(
        f.offered(),
        vec![ids[1], ids[3], ids[2], ids[0]],
        "four offers, newest used first"
    );
    let conns = f.conns();
    assert_eq!(conns.len(), 5, "four tickets and one bare try: {conns:?}");
    assert!(
        conns[4].offered.is_none() && conns[4].ok,
        "the fifth is bare"
    );
    assert!(begun.elapsed() < Duration::from_secs(6));
}

#[test]
fn the_plan_is_fixed_before_dialing() {
    // The first connection stalls, and meanwhile every ticket leaves the guard: the planned copies still go out.
    let f = fake_with(PEER, Mode::Normal, Duration::from_millis(400), key());
    let r = rig();
    let ids = give_tickets(&r.parts.guard, PEER, 4);
    verified(&r.parts.guard, PEER, f.addr());
    wait_until("the first connection", Duration::from_secs(3), || {
        !f.conns().is_empty()
    });
    r.parts.guard.set_own_instance([0x99; 16]); // drops every ticket
    assert!(!r.parts.guard.has_tickets(&PEER));
    wait_until("the bare try", Duration::from_secs(5), || {
        has_hello_of(&r.inbox, PEER)
    });
    let mut offered = f.offered();
    offered.sort_unstable();
    let mut want = ids;
    want.sort_unstable();
    assert_eq!(offered, want, "all four planned copies were still offered");
}

#[test]
fn a_non_refusal_ending_stops_the_tickets_at_that_address_and_moves_on() {
    let dead = fake_with(PEER, Mode::CloseAtOnce, Duration::ZERO, key());
    let live = fake(PEER);
    let r = rig();
    give_tickets(&r.parts.guard, PEER, 4);
    // The dead address is the freshest claim, so it is tried first.
    verified(&r.parts.guard, PEER, live.addr());
    verified(&r.parts.guard, PEER, dead.addr());
    wait_until("the other address", Duration::from_secs(8), || {
        !live.conns().is_empty()
    });
    assert_eq!(
        dead.conns().len(),
        1,
        "an EOF is no refusal: no second ticket is tried there"
    );
}

#[test]
fn the_bare_fallback_without_expect_learns_a_restarted_peer() {
    let restarted: [u8; 16] = [0xC2; 16];
    let f = fake(restarted);
    let r = rig();
    give_tickets(&r.parts.guard, PEER, 2);
    verified(&r.parts.guard, PEER, f.addr());
    wait_until("the restarted peer's Hello", Duration::from_secs(5), || {
        has_hello_of(&r.inbox, restarted)
    });
    assert!(!has_hello_of(&r.inbox, PEER));
}

#[test]
fn the_bare_try_needs_a_lease() {
    let f = fake(PEER);
    let r = rig();
    give_tickets(&r.parts.guard, PEER, 4);
    verified(&r.parts.guard, PEER, f.addr());
    r.parts.guard.drain_send_budget();
    wait_until("four offers", Duration::from_secs(3), || {
        f.conns().len() >= 4
    });
    thread::sleep(Duration::from_millis(1500));
    let conns = f.conns();
    assert_eq!(
        conns.len(),
        4,
        "no bare connection without a lease: {conns:?}"
    );
    assert!(conns.iter().all(|c| c.offered.is_some() && !c.ok));
}

#[test]
fn the_bare_try_respects_an_attempt_stop() {
    let f = fake(PEER);
    let r = rig();
    give_tickets(&r.parts.guard, PEER, 4);
    verified(&r.parts.guard, PEER, f.addr());
    // A bare BadTag earlier stopped bare tries at this address (tickets are still offered).
    let epoch = r.parts.guard.epoch();
    r.parts.guard.on_initiator_end(
        epoch,
        f.addr(),
        Err(HandshakeFailure {
            error: HandshakeError::BadTag,
            ticketed: false,
            stage: Stage::AfterMsg1,
            tags_verified: false,
        }),
        false,
    );
    assert!(r.parts.guard.address_paused(f.addr()).is_some());
    wait_until("four offers", Duration::from_secs(3), || {
        f.conns().len() >= 4
    });
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(f.conns().len(), 4, "the stop holds back the bare try");
}

#[test]
fn a_dial_hint_does_not_lift_the_attempt_stop() {
    let g = ProjectGuard::new(Arc::new(SystemClock));
    g.set_own_instance(OWN);
    let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 4000);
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
    // The peer itself announces this very address (inbound mirror IP + Hello.listen_port).
    g.add_dial_hint(g.epoch(), PEER, Ipv4Addr::LOCALHOST, 4000, &local_ifaces());
    assert_eq!(g.dial_hints(), vec![(PEER, addr)], "the hint is kept");
    assert!(
        g.address_paused(addr).is_some(),
        "an unverified claim never lifts the stop"
    );
    let mut targets = WatchTargets::new();
    targets.refresh(&[], &g, &[]);
    let dials = targets.next_dials(Instant::now(), &g, 0);
    assert!(dials.is_empty(), "no bare dial at a stopped address");
    assert!(g.address_paused(addr).is_some());
}

fn local_ifaces() -> Vec<noriba_messaging::route::IfaceV4> {
    vec![noriba_messaging::route::IfaceV4 {
        ip: Ipv4Addr::new(127, 0, 0, 1),
        prefix: 8,
    }]
}

#[test]
fn a_bare_bad_tag_stops_the_address_and_is_settled_through_the_guard() {
    // The fake holds another passcode: the initiator's tag check fails (a bare BadTag).
    let f = fake_with(
        PEER,
        Mode::Normal,
        Duration::ZERO,
        MasterKey::derive("p", "other"),
    );
    let r = rig();
    r.see("odd", f.port);
    wait_until("the attempt stop", Duration::from_secs(5), || {
        r.parts.guard.address_paused(f.addr()).is_some()
    });
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(
        f.conns().len(),
        1,
        "no second bare try at a stopped address"
    );
    assert_eq!(r.parts.guard.budgets().0, 63, "the guess was spent");
}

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
        .apply(PeerEvent::Resolved(record("b", [127, 0, 0, 2], b.port)));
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
fn a_cutover_ends_the_session_and_nothing_new_starts() {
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
    let conn = shared.outbox.open(&peer, true, true);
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

// ---- how a failed dial is told apart ----

#[test]
fn a_silent_connect_and_an_unreachable_one_are_told_apart() {
    let io = |k| HandshakeFailure {
        error: HandshakeError::Io(k),
        ticketed: false,
        stage: Stage::AfterMsg1,
        tags_verified: false,
    };
    assert_eq!(classify_failure(&io(ErrorKind::TimedOut)), DialEnd::Silent);
    assert_eq!(
        classify_failure(&io(ErrorKind::WouldBlock)),
        DialEnd::Silent
    );
    assert_eq!(
        classify_failure(&io(ErrorKind::UnexpectedEof)),
        DialEnd::Unreachable
    );
    let proto = HandshakeFailure {
        error: HandshakeError::Protocol,
        ..io(ErrorKind::Other)
    };
    assert_eq!(classify_failure(&proto), DialEnd::Rejected);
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

fn test_flags() -> Flags {
    Flags {
        shutdown: Arc::new(AtomicBool::new(false)),
        stop: Arc::new(AtomicBool::new(false)),
    }
}

#[test]
fn a_silent_address_waits_before_it_is_dialled_again() {
    // Connected, but no msg2 ever comes: the dial ends at its deadline and the address waits 5 s.
    let f = fake_with(PEER, Mode::Silent, Duration::ZERO, key());
    let r = rig_with(
        HostParts::many_sessions(),
        WatchTimings {
            connect_budget: Duration::from_millis(500),
            ..WatchTimings::default()
        },
    );
    r.see("quiet", f.port);
    wait_until("the first connection", Duration::from_secs(3), || {
        !f.conns().is_empty()
    });
    thread::sleep(Duration::from_millis(2500));
    assert_eq!(f.conns().len(), 1, "no second dial inside the silent wait");
    assert!(
        r.parts.guard.address_paused(f.addr()).is_none(),
        "no stop for silence"
    );
    assert_eq!(r.parts.guard.budgets().0, 64, "the lease came back");
}
