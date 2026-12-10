//! Fixtures of `messaging_cpace_tickets.rs`: hosts of one process with a guard, directory and loopback-only
//! `NetView` of their own, the production send path, a responder that forges (or really gives) the answers of
//! a peer, a mirror subscriber that holds the tickets a test hands it, and the mirror helpers that wait on
//! positive signals (a new ticket on both sides) before a test asserts an absence.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use noriba_gui::messaging::admission::AdmissionLimits;
use noriba_gui::messaging::guard::{Clock, ProjectGuard, SystemClock};
use noriba_gui::messaging::watch_targets::WatchTargets;
use noriba_gui::messaging::{Destination, MessagingHost, ProjectNet, SendEnv, send_to};
use noriba_gui::state::ids::TerminalId;
use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::crypto::{MasterKey, project_tag};
use noriba_messaging::discovery::{DiscoveredPeer, DiscoveryService};
use noriba_messaging::handshake::{
    Endpoints, HandshakeFailure, Kind, MAGIC, OfferPlan, PendingTicket, TicketCopy, initiate,
    respond,
};
use noriba_messaging::mirror::wire::{TerminalState, WireStatus};
use noriba_messaging::mirror::{HostOs, MIRROR_VERSION, MirrorFrame};
use noriba_messaging::net::SendOutcome;
use noriba_messaging::peers::PeerEvent;
use noriba_messaging::protocol::{MessagePayload, WIRE_VERSION};
use noriba_messaging::route::{IfaceV4, NetView, SystemNetView};
use noriba_messaging::ticket::OFFER_EXT_LEN;

pub const PROJECT: &str = "tickets-test";
pub const PASSCODE: &str = "correct horse battery staple";
pub const SEND_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a mirror takes to come back after its connections are cut (the watcher waits one second, then
/// dials, handshakes and reads the first list).
pub const RECONNECT: Duration = Duration::from_secs(20);

pub fn loopback(port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)
}

/// The project key, derived once (Argon2id): every handshake of a test reuses it, so no derivation runs inside a
/// timed section (a msg1 deadline, a send timeout).
pub fn key() -> MasterKey {
    static KEY: std::sync::OnceLock<MasterKey> = std::sync::OnceLock::new();
    KEY.get_or_init(|| MasterKey::derive(PROJECT, PASSCODE))
        .clone()
}

pub fn wait_until(what: &str, d: Duration, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + d;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// The interface table of a PC that has only loopback and routes everything out of it.
pub struct LoopbackNet;

impl NetView for LoopbackNet {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>> {
        Ok(vec![IfaceV4 {
            ip: Ipv4Addr::LOCALHOST,
            prefix: 8,
        }])
    }

    fn source_for(&self, _dest: SocketAddrV4) -> io::Result<Ipv4Addr> {
        Ok(Ipv4Addr::LOCALHOST)
    }
}

/// The default budgets (5 guesses), every limit widened for the several connections of one IP that every
/// loopback peer makes.
pub fn wide_limits() -> AdmissionLimits {
    AdmissionLimits {
        normal: 64,
        per_ip: 64,
        handshake: 64,
        threads: 128,
        ..AdmissionLimits::default()
    }
}

/// A project state on `clock` with `limits` and the loopback-only interface table.
pub fn net_on(clock: Arc<dyn Clock>, limits: AdmissionLimits) -> ProjectNet {
    let mut net = ProjectNet::with_clock(clock);
    net.admission = noriba_gui::messaging::admission::Admission::new(limits);
    net.net = Arc::new(LoopbackNet);
    net
}

pub fn host_on(net: &ProjectNet) -> MessagingHost {
    let wake: noriba_pty::WakeFn = Arc::new(|| {});
    MessagingHost::new_with_discovery(
        PROJECT,
        zeroize::Zeroizing::new(PASSCODE.to_string()),
        wake,
        DiscoveryService::disabled(),
        net.host_parts(),
    )
    .expect("messaging host")
}

/// A host on the real clock with wide limits.
pub fn host() -> MessagingHost {
    host_on(&net_on(Arc::new(SystemClock), wide_limits()))
}

/// The record of a listener on `port` as it would be browsed.
pub fn record(id: &str, role: &str, port: u16) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: format!("{id}_{port}._noriba._tcp.local."),
        project_tag: project_tag(PROJECT),
        terminal_id: id.into(),
        role: role.into(),
        host: "another-host".into(),
        desc: None,
        port,
        addresses: vec!["127.0.0.1".parse().unwrap()],
    }
}

/// `host` joins a terminal with `role` and publishes it; answers the terminal's id.
pub fn join_terminal(host: &mut MessagingHost, role: &str) -> String {
    let tid = TerminalId::new();
    host.join(tid, role, None, true, false, true).expect("join");
    host.publish_terminals(
        vec![TerminalState {
            id: *tid.into_uuid().as_bytes(),
            name: "t".into(),
            role: role.into(),
            cols: 4,
            lines: 2,
            status: WireStatus::Idle,
            waiting: None,
            shares_screen: true,
        }],
        Vec::new(),
    );
    tid.into_uuid().to_string()
}

/// A host with a terminal of `role`: the host and the terminal's id.
pub fn receiver(role: &str) -> (MessagingHost, String) {
    let mut h = host();
    let id = join_terminal(&mut h, role);
    (h, id)
}

// ---- the mirror between two hosts ----

/// `watcher` browses a record of `target`'s terminal `id`, so its mirror watcher connects to `target`.
pub fn watch(watcher: &MessagingHost, target: &MessagingHost, id: &str) {
    watcher.peers().apply(PeerEvent::Resolved(record(
        id,
        "worker",
        target.listener_port(),
    )));
}

/// Whether `watcher` lists `target` as live.
fn lists_live(watcher: &MessagingHost, target: &MessagingHost) -> bool {
    watcher
        .directory()
        .snapshot()
        .iter()
        .any(|row| row.instance == target.instance() && row.live)
}

/// The ids in `now` that are not in `before`, sorted.
fn new_since(now: Vec<[u8; 16]>, before: &[[u8; 16]]) -> Vec<[u8; 16]> {
    let mut fresh: Vec<_> = now.into_iter().filter(|t| !before.contains(t)).collect();
    fresh.sort();
    fresh
}

/// Waits until each side holds `n` tickets and both hold the same ones among those made since its own baseline
/// (`before_a`, `before_b`; empty for a pair that has just come up). Both halves of a ticket share its id, so the
/// same new ids on both sides prove that every half of the round's tickets is installed: the publisher installs
/// its half after it has written the first list, the watcher when it reads it, and a baseline read before both
/// are in would miss a late ticket. The full sets are not compared: at the cap of 4 each side evicts by its own
/// install order, which can differ for two tickets installed in opposite orders.
pub fn settle(
    a: &MessagingHost,
    b: &MessagingHost,
    before_a: &[[u8; 16]],
    before_b: &[[u8; 16]],
    n: usize,
) {
    wait_until(
        "both halves of every new ticket to be installed",
        RECONNECT,
        || {
            let (ta, tb) = (tickets(a), tickets(b));
            ta.len() == n && tb.len() == n && new_since(ta, before_a) == new_since(tb, before_b)
        },
    );
}

/// A mirror from `a` to `b` (`b`'s terminal `id_b`) and one from `b` to `a`.
pub fn mirror_pair(a: &MessagingHost, b: &MessagingHost, id_a: &str, id_b: &str) {
    watch(a, b, id_b);
    watch(b, a, id_a);
    wait_mirrors(a, b, &[], &[], 2);
}

/// `a` watches `b` and nothing else is told: `b` learns `a`'s listener from the `Hello` and watches it too, so a
/// mirror runs each way (as in the app) and each side holds two tickets of the other.
pub fn mirror_up(a: &MessagingHost, b: &MessagingHost, id_b: &str) {
    watch(a, b, id_b);
    wait_mirrors(a, b, &[], &[], 2);
}

/// Waits until a mirror runs each way between `a` and `b` and `settle` holds (the baselines are the tickets
/// each side held before the round).
pub fn wait_mirrors(
    a: &MessagingHost,
    b: &MessagingHost,
    before_a: &[[u8; 16]],
    before_b: &[[u8; 16]],
    n: usize,
) {
    wait_until("the mirrors to be up both ways", RECONNECT, || {
        lists_live(a, b) && lists_live(b, a)
    });
    settle(a, b, before_a, before_b, n);
}

/// How many tickets each side holds after a cut of every connection of a pair that held `before`: two mirrors
/// came back, one ticket each, and a peer keeps at most 4.
pub fn tickets_after_cut(before: usize) -> usize {
    (before + 2).min(4)
}

/// The ids of the tickets `h` holds now.
pub fn tickets(h: &MessagingHost) -> Vec<[u8; 16]> {
    h.guard().ticket_ids()
}

/// Waits until `h` holds at least `n` tickets that are not in `before`: that many mirror connections of it
/// were made again.
pub fn wait_for_new_tickets(what: &str, h: &MessagingHost, before: &[[u8; 16]], n: usize) {
    wait_until(what, RECONNECT, || {
        tickets(h).iter().filter(|t| !before.contains(t)).count() >= n
    });
}

/// Cuts every connection of `h` the way a network drop would (the epoch and the registry stay).
pub fn cut(h: &MessagingHost) {
    h.registry().sever_transports();
}

/// Empties all four budgets of `h`: from now on only a ticket gets a connection through.
pub fn empty_budgets(h: &MessagingHost) {
    h.guard().drain_send_budget();
    h.guard().drain_receive_budget();
    assert_eq!(h.guard().budgets(), (0, 0), "all four budgets are empty");
}

// ---- msg send ----

fn payload(content: &str, target_id: &str) -> MessagePayload {
    MessagePayload {
        v: WIRE_VERSION,
        sender_host: "a-host".into(),
        sender_term: None,
        sender_role: None,
        target_id: Some(target_id.into()),
        target_role: None,
        content: content.into(),
        no_enter: false,
    }
}

/// A destination for `b`'s terminal `id` at `addr`.
pub fn destination(b: &MessagingHost, addr: SocketAddrV4, id: &str) -> Destination {
    Destination {
        instance: b.instance(),
        terminal: *uuid::Uuid::parse_str(id).unwrap().as_bytes(),
        role: "worker".into(),
        host: "another-host".into(),
        addr,
        live: true,
        session: 0,
    }
}

/// `msg send` of `content` from `a` to `dest`, through the production send path of the host's own guard,
/// directory and registry (a fresh candidate table: nothing of the watcher's backoffs is shared).
pub fn send(a: &MessagingHost, dest: &Destination, content: &str) -> SendOutcome {
    let targets = Mutex::new(WatchTargets::new());
    let wake: noriba_pty::WakeFn = Arc::new(|| {});
    let key = key();
    let env = SendEnv {
        key: &key,
        instance: a.instance(),
        listener_port: a.listener_port(),
        guard: a.guard(),
        directory: a.directory(),
        targets: &targets,
        net: &LoopbackNet,
        registry: a.registry(),
        wake: &wake,
        after_handshake: None,
    };
    send_to(
        dest,
        &env,
        &payload(content, &uuid::Uuid::from_bytes(dest.terminal).to_string()),
        SEND_TIMEOUT,
    )
}

/// What `host` has been given, waiting up to `wait` for the first message.
pub fn incoming(host: &MessagingHost, wait: Duration) -> Vec<String> {
    let end = Instant::now() + wait;
    loop {
        let got: Vec<String> = host
            .drain_incoming()
            .into_iter()
            .map(|m| m.content)
            .collect();
        if !got.is_empty() || Instant::now() >= end {
            return got;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Whether `a` has stopped its bare attempts at `addr` (spec 5.7).
pub fn paused(a: &MessagingHost, addr: SocketAddrV4) -> bool {
    a.guard().status().paused.iter().any(|(p, _)| *p == addr)
}

// ---- a peer that forges refusals ----

/// Which connections of a [`Forger`] are answered with a type 0x03 refusal.
#[derive(Clone, Copy)]
pub enum Forge {
    /// The first `n`; every later one is answered as `b` itself would.
    First(usize),
    /// Every one (a squatter that never was `b`).
    All,
}

/// What `b` itself did with a connection the forger did not forge.
pub struct Served {
    /// The handshake carried a ticket.
    pub ticketed: bool,
    /// A body frame followed.
    pub body: bool,
}

/// A listener of its own that answers the messages of a sender in place of `b`: a connection that `forge`
/// selects gets `NRB2` + type 0x03 after msg1 (what a peer on the path or a squatter on `b`'s old address can
/// say; nothing authenticates it), every other one runs `respond` with `b`'s own guard, admission, key and
/// instance, so a ticket is accepted or refused by `b`'s real tables. Dropping it stops the accept loop, closes
/// every connection it holds and joins all its threads.
pub struct Forger {
    pub port: u16,
    forged: Arc<AtomicUsize>,
    seen: Arc<AtomicUsize>,
    served: mpsc::Receiver<Served>,
    stop: Arc<AtomicBool>,
    streams: Arc<Mutex<Vec<TcpStream>>>,
    threads: Arc<Mutex<Vec<thread::JoinHandle<()>>>>,
    accept: Option<thread::JoinHandle<()>>,
}

/// msg1 without a ticket offer: magic 4 + sid 16 + AD length 1 + AD 17 + key share 32 + offer flag 1 (spec 5.2);
/// with an offer the extension follows.
const MSG1_BARE: usize = 71;
const MSG1_TICKETED: usize = MSG1_BARE + OFFER_EXT_LEN;

impl Forger {
    pub fn start(b: &MessagingHost, forge: Forge) -> Self {
        let _ = key();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, served) = mpsc::channel();
        let forged = Arc::new(AtomicUsize::new(0));
        let seen = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let streams = Arc::new(Mutex::new(Vec::new()));
        let threads = Arc::new(Mutex::new(Vec::new()));
        let (guard, admission, instance) = (b.guard().clone(), b.admission().clone(), b.instance());
        let seen_in = seen.clone();
        let accept = {
            let (forged, stop, streams, threads) = (
                forged.clone(),
                stop.clone(),
                streams.clone(),
                threads.clone(),
            );
            thread::spawn(move || {
                loop {
                    // A transient accept error (a reset of a connection that never completed) is not the end.
                    let mut s = match listener.accept() {
                        Ok((s, _)) => s,
                        Err(_) if !stop.load(Ordering::SeqCst) => continue,
                        Err(_) => break,
                    };
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    streams.lock().unwrap().push(s.try_clone().unwrap());
                    let nth = seen_in.fetch_add(1, Ordering::SeqCst);
                    let forge_this = match forge {
                        Forge::First(n) => nth < n,
                        Forge::All => true,
                    };
                    let (tx, forged, guard, admission) =
                        (tx.clone(), forged.clone(), guard.clone(), admission.clone());
                    threads.lock().unwrap().push(thread::spawn(move || {
                        let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
                        if forge_this {
                            if refuse(&mut s) {
                                forged.fetch_add(1, Ordering::SeqCst);
                            }
                            return;
                        }
                        let ends = Endpoints::of_responder(&s).unwrap();
                        let ip = match s.peer_addr().unwrap() {
                            std::net::SocketAddr::V4(v4) => *v4.ip(),
                            std::net::SocketAddr::V6(_) => unreachable!("an IPv4 listener"),
                        };
                        let Some(mut gate) = admission.admit(ip, &guard) else {
                            return;
                        };
                        let Ok(mut session) = respond(
                            &mut s,
                            ends,
                            &key(),
                            CI_LAN,
                            &[Kind::Message],
                            instance,
                            &guard,
                            &mut gate,
                        ) else {
                            return;
                        };
                        let body = session.recv.read(&mut s).is_ok();
                        let _ = tx.send(Served {
                            ticketed: session.ticketed,
                            body,
                        });
                    }));
                }
            })
        };
        Self {
            port,
            forged,
            seen,
            served,
            stop,
            streams,
            threads,
            accept: Some(accept),
        }
    }

    pub fn addr(&self) -> SocketAddrV4 {
        loopback(self.port)
    }

    /// Connections answered with a forged refusal so far.
    pub fn forged(&self) -> usize {
        self.forged.load(Ordering::SeqCst)
    }

    /// Connections accepted so far, forged or not.
    pub fn accepted(&self) -> usize {
        self.seen.load(Ordering::SeqCst)
    }

    /// The next connection `b` itself served, once its body is in or its end is known.
    pub fn next_served(&self) -> Served {
        self.served
            .recv_timeout(Duration::from_secs(10))
            .expect("a connection served by b")
    }
}

/// Reads one msg1 and answers it with the refusal. `true` when the refusal was written.
fn refuse(s: &mut TcpStream) -> bool {
    let mut msg1 = [0u8; MSG1_TICKETED];
    if s.read_exact(&mut msg1[..MSG1_BARE]).is_err() {
        return false;
    }
    // The byte after sid, AD and the key share tells whether a 56-byte ticket offer follows.
    if msg1[MSG1_BARE - 1] == 1 && s.read_exact(&mut msg1[MSG1_BARE..]).is_err() {
        return false;
    }
    if s.write_all(&[MAGIC.as_slice(), &[0x03]].concat()).is_err() {
        return false;
    }
    let _ = s.flush();
    let _ = s.shutdown(Shutdown::Write);
    // Waits for the sender to close first, so the refusal is never lost to a reset.
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let mut sink = [0u8; 16];
    while matches!(s.read(&mut sink), Ok(n) if n > 0) {}
    true
}

impl Drop for Forger {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Unblocks `accept`, which then sees the flag and closes the listener.
        let _ = TcpStream::connect(loopback(self.port));
        if let Some(t) = self.accept.take() {
            let _ = t.join();
        }
        for s in self.streams.lock().unwrap().iter() {
            let _ = s.shutdown(Shutdown::Both);
        }
        let threads: Vec<_> = self.threads.lock().unwrap().drain(..).collect();
        for t in threads {
            let _ = t.join();
        }
    }
}

// ---- a mirror subscriber the test drives ----

/// A subscriber of `instance` that holds the tickets a test hands it: it connects to `b`, says hello and
/// reads the first list, then lets go of the connection. A ticket it does not keep is one only `b` has.
pub struct Subscriber {
    pub instance: [u8; 16],
    guard: ProjectGuard,
}

impl Subscriber {
    pub fn new(instance: [u8; 16]) -> Self {
        let _ = key();
        let guard = ProjectGuard::with_budget_cap(Arc::new(SystemClock), 64);
        guard.set_own_instance(instance);
        Self { instance, guard }
    }

    /// One mirror connection to `b` with `plan`: the end of its handshake, and the ticket both sides made
    /// when it got as far as the first list.
    pub fn connect(
        &self,
        b: &MessagingHost,
        plan: OfferPlan,
    ) -> Result<(bool, Option<PendingTicket>), HandshakeFailure> {
        let mut stream = TcpStream::connect(loopback(b.listener_port())).expect("connect to b");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("read timeout");
        let ends = Endpoints::of_initiator(&stream).expect("endpoints");
        let mut session = initiate(
            &mut stream,
            ends,
            &key(),
            CI_LAN,
            Kind::Mirror,
            self.instance,
            Some(b.instance()),
            plan,
            &self.guard,
        )?;
        let hello = MirrorFrame::Hello {
            v: MIRROR_VERSION,
            instance: self.instance,
            host: "ghost".into(),
            os: HostOs::Other,
            app_version: "test".into(),
            listen_port: 0,
        };
        session
            .send
            .write(&mut stream, &hello.encode())
            .expect("hello");
        session.recv.read(&mut stream).expect("first list");
        let made = session.ticket.take();
        // `b` installs its half once it has registered the subscriber, which can be after the list is read:
        // the connection stays until it has, so a ticket nobody keeps is still one `b` holds.
        if let Some(t) = &made {
            wait_until("b to hold the ticket", Duration::from_secs(10), || {
                tickets(b).contains(&t.id)
            });
        }
        let _ = stream.shutdown(Shutdown::Both);
        Ok((session.ticketed, made))
    }

    /// A bare connection (a fresh guess from this subscriber's own budget).
    pub fn connect_bare(&self, b: &MessagingHost) -> PendingTicket {
        let lease = self.guard.try_send_lease().expect("a send lease");
        let (ticketed, ticket) = self
            .connect(b, OfferPlan::Bare(lease))
            .expect("a bare mirror connection");
        assert!(!ticketed);
        ticket.expect("a mirror connection makes a ticket")
    }

    /// A connection offering `ticket` with `counter`.
    pub fn connect_ticketed(
        &self,
        b: &MessagingHost,
        ticket: &PendingTicket,
        counter: u64,
    ) -> Result<(bool, Option<PendingTicket>), HandshakeFailure> {
        self.connect(
            b,
            OfferPlan::Ticketed {
                ticket: TicketCopy {
                    id: ticket.id,
                    secret: ticket.secret.clone(),
                    peer: ticket.peer,
                },
                counter,
            },
        )
    }
}

// ---- a second IP of this PC ----

/// Another IP of this PC than 127.0.0.1: 127.0.0.2 on Windows, on macOS the host's own non-loopback IPv4.
/// `None` (the test logs and returns) when there is none.
pub fn other_local_ip() -> Option<Ipv4Addr> {
    if cfg!(windows) {
        return Some(Ipv4Addr::new(127, 0, 0, 2));
    }
    let found = SystemNetView
        .interfaces()
        .ok()
        .and_then(|all| all.into_iter().map(|i| i.ip).find(|ip| !ip.is_loopback()));
    if found.is_none() {
        eprintln!("no non-loopback IPv4 address on this host: the flood is not run");
    }
    found
}

/// A TCP connection to `target` from `source` (another IP of this PC).
pub fn connect_from(target: SocketAddrV4, source: Ipv4Addr) -> io::Result<TcpStream> {
    let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None)?;
    socket.bind(&SocketAddrV4::new(source, 0).into())?;
    socket.connect(&target.into())?;
    Ok(socket.into())
}
