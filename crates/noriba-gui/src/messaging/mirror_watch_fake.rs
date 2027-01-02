//! Support for the watcher's dial and session tests: a scripted fake publisher (the responder over loopback), the rig that runs a
//! watcher against it, and small helpers. Test-only.

use super::*;
use crate::messaging::admission::{Admission, AdmissionLimits};
use crate::messaging::guard::{ProjectGuard, SystemClock};
use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::discovery::DiscoveredPeer;
use noriba_messaging::handshake::{
    Endpoints, Kind, PendingTicket, Session, TicketCopy, TicketPolicy, respond,
};
use noriba_messaging::mirror::{MIRROR_VERSION, WireStatus};
use noriba_messaging::peers::PeerEvent;
use std::net::Shutdown;
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4, TcpListener};
use zeroize::Zeroizing;

/// The lookup tag of the test rig's project.
pub(super) const TEST_TAG: noriba_messaging::lookup::Tag = [0x7A; 32];
pub(super) const OWN: [u8; 16] = [0xA0; 16];
pub(super) const PEER: [u8; 16] = [0xB1; 16];

/// The project key, derived once (Argon2id, 64 MiB each run): the tests share it, so parallel tests neither hold a
/// derivation each nor run one inside a timed section.
pub(super) fn key() -> MasterKey {
    static KEY: std::sync::OnceLock<MasterKey> = std::sync::OnceLock::new();
    KEY.get_or_init(|| MasterKey::derive("p", "c")).clone()
}

pub(super) fn wait_until(what: &str, d: Duration, f: impl Fn() -> bool) {
    let end = Instant::now() + d;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// What the fake saw of one connection.
#[derive(Default, Clone, Debug)]
pub(super) struct ConnRec {
    /// The ticket id the connection offered (`ticket_for_offer` ran), if any.
    pub(super) offered: Option<[u8; 16]>,
    /// The handshake passed.
    pub(super) ok: bool,
    /// The watcher's `Hello` frame arrived.
    pub(super) got_hello: bool,
    /// The watcher closed its side.
    pub(super) eof: bool,
    /// Every frame after the watcher's `Hello` but heartbeats, in the order read.
    pub(super) frames: Vec<MirrorFrame>,
}

#[derive(Default)]
pub(super) struct Seen {
    pub(super) conns: Vec<ConnRec>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// Answers the handshake like a publisher.
    Normal,
    /// Accepts and says nothing for a while (a silent address).
    Silent,
    /// Accepts and closes at once (EOF where msg2 should come).
    CloseAtOnce,
}

pub(super) struct Cfg {
    pub(super) instance: [u8; 16],
    /// The instance its `Hello` names.
    pub(super) hello_instance: [u8; 16],
    pub(super) key: MasterKey,
    pub(super) mode: Mode,
    /// The app version its `Hello` names.
    pub(super) app_version: Arc<Mutex<String>>,
    /// The first terminal list goes out once this is true.
    pub(super) list_gate: Arc<AtomicBool>,
    /// The connection ends once this is true.
    pub(super) close_gate: Arc<AtomicBool>,
    /// Frames to send, in order, once the first terminal list went out.
    pub(super) extra: Arc<Mutex<Vec<MirrorFrame>>>,
    /// Waits before answering the first connection.
    pub(super) stall_first: Duration,
    pub(super) guard: ProjectGuard,
    pub(super) admission: Arc<Admission>,
}

pub(super) struct Fake {
    pub(super) port: u16,
    pub(super) seen: Arc<Mutex<Seen>>,
    pub(super) app_version: Arc<Mutex<String>>,
    pub(super) list_gate: Arc<AtomicBool>,
    pub(super) close_gate: Arc<AtomicBool>,
    pub(super) extra: Arc<Mutex<Vec<MirrorFrame>>>,
}

/// The responder's ticket policy, recording which ticket a connection offered.
pub(super) struct Recording<'a> {
    pub(super) guard: &'a ProjectGuard,
    pub(super) seen: &'a Mutex<Seen>,
    pub(super) idx: usize,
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

pub(super) fn terminal(id: u8) -> TerminalState {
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

pub(super) fn serve(
    mut s: TcpStream,
    peer: std::net::SocketAddr,
    cfg: Arc<Cfg>,
    seen: Arc<Mutex<Seen>>,
    idx: usize,
) {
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
    let Ok(ends) = Endpoints::of_responder(&s, peer) else {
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
                    Ok(bytes) => match MirrorFrame::decode(&bytes) {
                        Ok(MirrorFrame::Hello { .. }) => lock(&seen).conns[idx].got_hello = true,
                        Ok(MirrorFrame::Heartbeat) | Err(_) => {}
                        Ok(frame) => lock(&seen).conns[idx].frames.push(frame),
                    },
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
        app_version: lock(&cfg.app_version).clone(),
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
        if listed {
            let frames = std::mem::take(&mut *lock(&cfg.extra));
            for frame in frames {
                if out.write(&mut s, &frame.encode()).is_err() {
                    return;
                }
            }
        }
        if out.write(&mut s, &MirrorFrame::Heartbeat.encode()).is_err() {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let _ = s.shutdown(Shutdown::Both);
}

pub(super) fn fake_with(
    instance: [u8; 16],
    mode: Mode,
    stall_first: Duration,
    key: MasterKey,
) -> Fake {
    fake_full(instance, instance, mode, stall_first, key)
}

pub(super) fn fake_full(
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
    let extra = Arc::new(Mutex::new(Vec::new()));
    let app_version = Arc::new(Mutex::new("0.13.0".to_string()));
    let guard = ProjectGuard::with_budget_cap(Arc::new(SystemClock), 64);
    let cfg = Arc::new(Cfg {
        instance,
        hello_instance,
        key,
        mode,
        app_version: app_version.clone(),
        list_gate: list_gate.clone(),
        close_gate: close_gate.clone(),
        extra: extra.clone(),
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
            while let Ok((s, peer)) = listener.accept() {
                let idx = {
                    let mut st = lock(&seen);
                    st.conns.push(ConnRec::default());
                    st.conns.len() - 1
                };
                let (cfg, seen) = (cfg.clone(), seen.clone());
                thread::spawn(move || serve(s, peer, cfg, seen, idx));
            }
        });
    }
    Fake {
        port,
        seen,
        app_version,
        list_gate,
        close_gate,
        extra,
    }
}

pub(super) fn fake(instance: [u8; 16]) -> Fake {
    fake_with(instance, Mode::Normal, Duration::ZERO, key())
}

impl Fake {
    /// Queues a frame for the connection to send after its first terminal list.
    pub(super) fn send(&self, frame: MirrorFrame) {
        lock(&self.extra).push(frame);
    }

    pub(super) fn conns(&self) -> Vec<ConnRec> {
        lock(&self.seen).conns.clone()
    }

    pub(super) fn addr(&self) -> SocketAddrV4 {
        SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.port)
    }

    /// The tickets offered, in connection order.
    pub(super) fn offered(&self) -> Vec<[u8; 16]> {
        self.conns().iter().filter_map(|c| c.offered).collect()
    }
}

pub(super) fn record(name: &str, ip: [u8; 4], port: u16) -> DiscoveredPeer {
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

pub(super) struct Rig {
    pub(super) parts: HostParts,
    pub(super) peers: Arc<PeerTable>,
    pub(super) inbox: Arc<Mutex<RemoteInbox>>,
    pub(super) _watcher: MirrorWatcher,
}

pub(super) fn rig_with(parts: HostParts, timings: WatchTimings) -> Rig {
    rig_with_wake(parts, timings, Arc::new(|| {}))
}

/// `rig_with` and a UI wake the watcher calls.
pub(super) fn rig_with_wake(parts: HostParts, timings: WatchTimings, wake: WakeFn) -> Rig {
    parts.guard.set_own_instance(OWN);
    let peers = PeerTable::new();
    let watcher = MirrorWatcher::start_with_timings(
        peers.clone(),
        key(),
        OwnHost {
            instance: OWN,
            hostname: "me".into(),
            listen_port: 1,
            tag: TEST_TAG,
        },
        wake,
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

pub(super) fn rig() -> Rig {
    rig_with(HostParts::many_sessions(), WatchTimings::default())
}

impl Rig {
    pub(super) fn see(&self, name: &str, port: u16) {
        self.peers
            .apply(PeerEvent::Resolved(record(name, [127, 0, 0, 1], port)));
    }
}

/// `n` tickets of `peer` in the guard, ids `[1; 16]` (oldest) to `[n; 16]` (newest).
pub(super) fn give_tickets(guard: &ProjectGuard, peer: [u8; 16], n: u8) -> Vec<[u8; 16]> {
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
pub(super) fn verified(guard: &ProjectGuard, peer: [u8; 16], addr: SocketAddrV4) {
    guard.record_verified_listener(guard.epoch(), peer, addr);
}

pub(super) fn has_hello_of(inbox: &Arc<Mutex<RemoteInbox>>, instance: [u8; 16]) -> bool {
    lock(inbox)
        .events
        .iter()
        .any(|e| matches!(e, InboxEvent::Hello { peer, .. } if peer.instance == instance))
}

pub(super) fn test_shared() -> Shared {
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

pub(super) fn test_flags() -> Flags {
    Flags {
        shutdown: Arc::new(AtomicBool::new(false)),
        stop: Arc::new(AtomicBool::new(false)),
    }
}
