//! Admission and `respond` of the messaging host through the project guard (#357, Task 20b, spec 5.7): the accept
//! loop never blocks and starts no thread for a refused connection, msg1 and the whole handshake are counted from
//! the accept, every accepted connection registers with the epoch's registry before its first read, and the end
//! of each handshake settles into the guard under the epoch of the accept. Every host binds its own port-0
//! listener with discovery disabled; every peer is `127.0.0.1`, an ordinary IP like any other.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use noriba_gui::messaging::admission::AdmissionLimits;
use noriba_gui::messaging::guard::{FakeClock, ProjectGuard, SystemClock};
use noriba_gui::messaging::{Destination, HostParts, MessagingHost, SendKit, send_to};
use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::discovery::DiscoveryService;
use noriba_messaging::handshake::{Endpoints, Kind, OfferPlan, PendingTicket, initiate};
use noriba_messaging::net::SendOutcome;
use noriba_messaging::protocol::MessagePayload;
use zeroize::Zeroizing;

const PROJECT: &str = "admission-test";
const PASSCODE: &str = "correct horse battery staple";
/// A terminal id the payloads name, and a sender instance no host here shares.
const A: &str = "0b3f2c1a-1111-4aaa-8bbb-000000000001";
const SENDER: [u8; 16] = [0xAB; 16];

fn counting_wake() -> (noriba_pty::WakeFn, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    let wake: noriba_pty::WakeFn = Arc::new(move || {
        c.fetch_add(1, Ordering::SeqCst);
    });
    (wake, count)
}

const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;
/// Length of a msg1 without a ticket offer.
const MSG1_LEN: usize = 71;

fn key() -> MasterKey {
    MasterKey::derive(PROJECT, PASSCODE)
}

/// A host on `parts`; the returned counter is its wake count.
fn host_on(parts: HostParts) -> (MessagingHost, Arc<AtomicUsize>) {
    let (wake, wakes) = counting_wake();
    let host = MessagingHost::new_with_discovery(
        PROJECT,
        Zeroizing::new(PASSCODE.to_string()),
        wake,
        DiscoveryService::disabled(),
        parts,
    )
    .expect("messaging host");
    (host, wakes)
}

fn addr_of(host: &MessagingHost) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], host.listener_port()))
}

fn addr4_of(host: &MessagingHost) -> std::net::SocketAddrV4 {
    std::net::SocketAddrV4::new(Ipv4Addr::LOCALHOST, host.listener_port())
}

fn connect(host: &MessagingHost) -> TcpStream {
    TcpStream::connect(addr_of(host)).expect("connect")
}

fn wait_until(what: &str, d: Duration, f: impl Fn() -> bool) {
    let end = Instant::now() + d;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// Whether the host closed `s` within `within` (EOF or reset) rather than leaving it open.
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

fn payload() -> MessagePayload {
    MessagePayload::new("PEER", Some(A.into()), None, "ls")
}

/// A real send from a sender of its own, through the production path.
fn send_one(host: &MessagingHost) -> SendOutcome {
    let kit = SendKit::new();
    let key = key();
    send_to(
        &Destination::at(addr4_of(host), host.instance()),
        &kit.env(&key, SENDER, 0),
        &payload(),
        Duration::from_secs(3),
    )
}

/// How an initiator misbehaves on the wire, after a real handshake start.
#[derive(Clone, Copy)]
enum Fault {
    /// Waits this long before its first byte (a late msg1).
    LateMsg1(Duration),
    /// Waits this long, then sends msg1, reads msg2 and never sends Ta (until released).
    NoTa(Duration),
    /// Sends everything right except that one bit of Ta is wrong.
    BadTa,
}

struct FaultyStream {
    inner: TcpStream,
    fault: Fault,
    written: usize,
    release: Arc<AtomicBool>,
}

impl Read for FaultyStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}

impl Write for FaultyStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self.fault {
            Fault::LateMsg1(d) if self.written == 0 => thread::sleep(d),
            Fault::NoTa(d) if self.written == 0 => thread::sleep(d),
            Fault::NoTa(_) if self.written >= MSG1_LEN => {
                while !self.release.load(Ordering::Acquire) {
                    thread::sleep(Duration::from_millis(20));
                }
                return Err(std::io::ErrorKind::BrokenPipe.into());
            }
            Fault::BadTa if self.written >= MSG1_LEN => {
                let mut flipped = buf.to_vec();
                flipped[0] ^= 1;
                let n = self.inner.write(&flipped)?;
                self.written += n;
                return Ok(n);
            }
            _ => {}
        }
        let n = self.inner.write(buf)?;
        self.written += n;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// An initiator that runs the real handshake over a stream with `fault`. The host's side is watched through
/// its admission counts (reading the socket here would take the bytes the initiator needs). The thread ends
/// when the handshake does.
struct FaultyPeer {
    release: Arc<AtomicBool>,
    started: Instant,
    thread: thread::JoinHandle<()>,
}

fn faulty_peer(host: &MessagingHost, instance: [u8; 16], fault: Fault) -> FaultyPeer {
    let raw = connect(host);
    let started = Instant::now();
    let ends = Endpoints::of_initiator(&raw).expect("endpoints");
    let release = Arc::new(AtomicBool::new(false));
    let mut stream = FaultyStream {
        inner: raw,
        fault,
        written: 0,
        release: release.clone(),
    };
    let thread = thread::spawn(move || {
        let sender = ProjectGuard::new(Arc::new(SystemClock));
        let lease = sender.try_send_lease().expect("a fresh guard has budget");
        let _ = initiate(
            &mut stream,
            ends,
            &key(),
            CI_LAN,
            Kind::Message,
            instance,
            None,
            OfferPlan::Bare(lease),
            &sender,
        );
    });
    FaultyPeer {
        release,
        started,
        thread,
    }
}

impl FaultyPeer {
    /// How long after the connect the host was done with the connection (its slot is back in the
    /// admission); panics if it still held it after `limit`. Only for a host with this one connection.
    fn closed_after(&self, host: &MessagingHost, limit: Duration) -> Duration {
        while host.admission().counts().threads != 0 || host.peer_threads_spawned() == 0 {
            assert!(
                self.started.elapsed() < limit,
                "the host kept the connection for {limit:?}"
            );
            thread::sleep(Duration::from_millis(5));
        }
        self.started.elapsed()
    }

    fn finish(self) {
        self.release.store(true, Ordering::Release);
        self.thread.join().unwrap();
    }
}

/// Limits small enough to fill, with a msg1 deadline long enough for a stalled connection to hold its slot.
fn small_limits() -> AdmissionLimits {
    AdmissionLimits {
        normal: 6,
        per_ip: 6,
        reserve: 2,
        handshake: 4,
        handshake_ticketed: 1,
        threads: 8,
        msg1_deadline: Duration::from_secs(30),
    }
}

#[test]
fn a_flood_and_stalled_connections_start_no_extra_threads_and_a_known_peer_still_passes() {
    let guard = ProjectGuard::new(Arc::new(SystemClock));
    let (host, _) = host_on(HostParts::for_tests(guard.clone(), small_limits()));
    // A first delivery is a full CPace with 127.0.0.1: the IP becomes a known peer (a reserve hint).
    assert_eq!(send_one(&host), SendOutcome::Written);
    wait_until("the reserve hint", Duration::from_secs(8), || {
        guard.is_reserve_hinted(LOCAL)
    });
    let after_first = host.peer_threads_spawned();
    assert_eq!(after_first, 1);

    // The normal tier fills with connections that never send a byte.
    let stalled: Vec<TcpStream> = (0..6).map(|_| connect(&host)).collect();
    wait_until("the normal tier full", Duration::from_secs(8), || {
        host.admission().counts().normal == 6
    });

    // The known peer reconnects: the reserve takes it while the normal tier is full.
    assert_eq!(send_one(&host), SendOutcome::Written, "a known peer passes");

    // One flooding IP: the reserve admits at most one more (one per IP), the rest are closed at once.
    let mut refused = 0;
    let mut flood = Vec::new();
    for _ in 0..40 {
        let mut s = connect(&host);
        if closed_within(&mut s, Duration::from_secs(2)) {
            refused += 1;
        } else {
            flood.push(s);
        }
    }
    assert!(
        refused >= 39,
        "refused {refused} of 40, kept {}",
        flood.len()
    );
    // The accept loop kept answering, and it started a thread only for each admitted connection: the first
    // send, the six stalled, the known peer's second send and at most one reserve-tier flood connection.
    let spawned = host.peer_threads_spawned();
    assert!(
        (8..=9).contains(&spawned),
        "refused connections must not start threads, started {spawned}"
    );
    let counts = host.admission().counts();
    assert!(
        counts.peak_threads <= 8,
        "admission peak {}",
        counts.peak_threads
    );
    drop((stalled, flood));
}

#[test]
fn a_same_pc_peer_on_loopback_is_an_ordinary_peer_under_the_per_ip_limit() {
    let (host, _) = host_on(HostParts::standalone());
    // Two connections that never complete take both pre-msg1 slots of 127.0.0.1 (the default: 2 per IP).
    let _stalled: Vec<TcpStream> = (0..2).map(|_| connect(&host)).collect();
    wait_until("both slots taken", Duration::from_secs(8), || {
        host.admission().counts().normal == 2
    });
    // No exemption for the same PC: a genuine peer from the same IP is refused like any other.
    assert!(matches!(send_one(&host), SendOutcome::NotSent(_)));
}

#[test]
fn msg1_must_be_complete_within_one_second_of_the_accept_and_the_source_is_backed_off() {
    let guard = ProjectGuard::new(Arc::new(SystemClock));
    let (host, _) = host_on(HostParts::for_tests(
        guard.clone(),
        AdmissionLimits::default(),
    ));
    // A real msg1 that starts only after 4 s: the host cut the connection at 1 s, whatever came later. The
    // margins are wide (a loaded machine rarely delays a cut by more than a few hundred ms).
    let late = faulty_peer(&host, SENDER, Fault::LateMsg1(Duration::from_secs(4)));
    let after = late.closed_after(&host, Duration::from_secs(6));
    assert!(
        after >= Duration::from_millis(900) && after < Duration::from_millis(3000),
        "msg1 deadline is 1 s from the accept, closed after {after:?}"
    );
    wait_until("the source backoff", Duration::from_secs(8), || {
        guard.source_backoff(LOCAL).is_some()
    });
    assert!(
        guard.source_backoff_is_stall(LOCAL),
        "a stall, not a refusal"
    );
    late.finish();
}

#[test]
fn a_peer_closing_before_any_byte_is_free_four_times_in_ten_seconds_then_a_stall() {
    // A frozen clock: the five closes are inside the ten seconds however loaded the machine is.
    let guard = ProjectGuard::new(Arc::new(FakeClock::new()));
    let (host, _) = host_on(HostParts::for_tests(
        guard.clone(),
        // Served late on a loaded machine, a close must still read as an EOF, not as a silent peer.
        AdmissionLimits {
            msg1_deadline: Duration::from_secs(30),
            ..AdmissionLimits::default()
        },
    ));
    for n in 1..=4 {
        drop(connect(&host));
        wait_until(
            "the empty close to be served",
            Duration::from_secs(8),
            || host.peer_threads_spawned() == n && host.admission().counts().threads == 0,
        );
        assert_eq!(guard.source_backoff(LOCAL), None, "close {n} is free");
    }
    drop(connect(&host));
    wait_until("the fifth close to count", Duration::from_secs(8), || {
        guard.source_backoff(LOCAL).is_some()
    });
}

#[test]
fn the_whole_handshake_deadline_counts_from_the_accept() {
    let guard = ProjectGuard::new(Arc::new(SystemClock));
    let limits = AdmissionLimits {
        msg1_deadline: Duration::from_secs(6),
        ..AdmissionLimits::default()
    };
    let (host, _) = host_on(HostParts::for_tests(guard.clone(), limits));
    // msg1 arrives at 2.5 s (well inside its 6 s), Ta never does: cut 3 s after the accept, not 3 s after msg1
    // (5.5 s) and not at the msg1 deadline (6 s, what a deadline that is never moved would give).
    let peer = faulty_peer(&host, SENDER, Fault::NoTa(Duration::from_millis(2500)));
    let after = peer.closed_after(&host, Duration::from_secs(8));
    assert!(
        after >= Duration::from_millis(2700) && after < Duration::from_millis(4500),
        "the deadline is 3 s from the accept, closed after {after:?}"
    );
    wait_until("the stall backoff", Duration::from_secs(8), || {
        guard.source_backoff(LOCAL).is_some()
    });
    peer.finish();
}

#[test]
fn every_accepted_connection_registers_before_its_first_read_and_a_cutover_closes_it() {
    // A long msg1 deadline: the silent connection must still be there when a loaded machine looks.
    let limits = AdmissionLimits {
        msg1_deadline: Duration::from_secs(30),
        ..AdmissionLimits::default()
    };
    let (host, _) = host_on(HostParts::for_tests(
        ProjectGuard::new(Arc::new(SystemClock)),
        limits,
    ));
    let mut first = connect(&host);
    wait_until("the registration", Duration::from_secs(8), || {
        host.registry().registered() == 1
    });
    host.registry().cutover();
    assert!(
        closed_within(&mut first, Duration::from_secs(5)),
        "the cutover shut the registered connection down"
    );
    // The registry is closed now: a connection of the ended epoch is refused at registration, before a read.
    let mut late = connect(&host);
    assert!(
        closed_within(&mut late, Duration::from_secs(5)),
        "a closed registry refuses the new connection"
    );
    assert_eq!(host.registry().registered(), 0);
    assert!(
        matches!(send_one(&host), SendOutcome::NotSent(_)),
        "no handshake runs on a closed registry"
    );
}

#[test]
fn a_responder_end_that_makes_a_notice_due_wakes_the_ui() {
    let guard = ProjectGuard::new(Arc::new(SystemClock));
    let limits = AdmissionLimits {
        msg1_deadline: Duration::from_secs(4),
        ..AdmissionLimits::default()
    };
    let (host, wakes) = host_on(HostParts::for_tests(guard.clone(), limits));
    let before = wakes.load(Ordering::SeqCst);
    // A tag that does not verify (tampering, or a different noriba's key that got this far): a notice is due.
    let peer = faulty_peer(&host, SENDER, Fault::BadTa);
    wait_until("the notice to be due", Duration::from_secs(8), || {
        guard.has_notice()
    });
    assert!(
        wakes.load(Ordering::SeqCst) > before,
        "the UI thread must be woken to take the notice"
    );
    peer.finish();
    drop(host);
}

#[test]
fn a_handshake_end_settles_under_the_epoch_of_the_accept() {
    let guard = ProjectGuard::new(Arc::new(SystemClock));
    // A long msg1 deadline: a loaded machine must not cut the connection before msg1 is complete.
    let limits = AdmissionLimits {
        msg1_deadline: Duration::from_secs(4),
        ..AdmissionLimits::default()
    };
    let (host, _) = host_on(HostParts::for_tests(guard.clone(), limits));
    let peer = faulty_peer(&host, SENDER, Fault::NoTa(Duration::ZERO));
    wait_until("the handshake slot", Duration::from_secs(8), || {
        host.admission().counts().handshake == 1
    });
    // The credential epoch moves on while the handshake of the old one is still waiting for Ta.
    guard.advance_epoch();
    let _ = peer.closed_after(&host, Duration::from_secs(5));
    wait_until(
        "the connection to be served",
        Duration::from_secs(8),
        || host.admission().counts().threads == 0,
    );
    assert_eq!(
        guard.source_backoff(LOCAL),
        None,
        "the stall belongs to the old epoch and changes nothing now"
    );
    assert_eq!(
        guard.budget_counts().1,
        (5, 0),
        "the old lease refunds into nothing; the new epoch's budget is untouched"
    );
    peer.finish();
}

#[test]
fn a_full_cpace_with_a_known_peer_lifts_the_attempt_stops_on_its_verified_listeners() {
    let guard = ProjectGuard::new(Arc::new(SystemClock));
    let (host, _) = host_on(HostParts::for_tests(
        guard.clone(),
        AdmissionLimits::default(),
    ));
    let peer = [7u8; 16];
    let listener = std::net::SocketAddrV4::new(Ipv4Addr::new(10, 1, 2, 3), 4455);
    guard.set_own_instance([9; 16]);
    guard.install_ticket(PendingTicket {
        id: [1; 16],
        secret: Zeroizing::new([2; 32]),
        peer,
        epoch: guard.epoch(),
    });
    guard.record_verified_listener(guard.epoch(), peer, listener);
    // A bare BadTag at that address: the attempt stop (the address is the peer's verified listener).
    guard.on_initiator_end(
        guard.epoch(),
        listener,
        Err(noriba_messaging::handshake::HandshakeFailure {
            error: noriba_messaging::handshake::HandshakeError::BadTag,
            ticketed: false,
            stage: noriba_messaging::handshake::Stage::AfterMsg1,
            tags_verified: false,
        }),
        false,
    );
    assert_eq!(guard.status().paused.len(), 1, "the address is stopped");
    // The peer connects to us and proves the passcode (a full CPace): the stop is lifted.
    let kit = SendKit::new();
    let key = key();
    let sent = send_to(
        &Destination::at(addr4_of(&host), host.instance()),
        &kit.env(&key, peer, 0),
        &payload(),
        Duration::from_secs(3),
    );
    assert_eq!(sent, SendOutcome::Written);
    wait_until("the stop to be lifted", Duration::from_secs(8), || {
        guard.status().paused.is_empty()
    });
}

#[test]
fn a_rebuilt_host_keeps_the_guard_of_its_project() {
    // A frozen clock: the stall backoff of the failed handshake cannot expire while the test runs.
    let net = noriba_gui::messaging::ProjectNet::with_clock(Arc::new(FakeClock::new()));
    let (first, _) = host_on(HostParts {
        admission: noriba_gui::messaging::admission::Admission::new(AdmissionLimits {
            msg1_deadline: Duration::from_secs(4),
            ..AdmissionLimits::default()
        }),
        ..net.host_parts()
    });
    // A failed handshake from 127.0.0.1 counts in the project's guard.
    let peer = faulty_peer(&first, SENDER, Fault::BadTa);
    wait_until("the notice", Duration::from_secs(8), || {
        net.guard.has_notice()
    });
    peer.finish();
    let backoff = net.guard.source_backoff(LOCAL);
    assert!(backoff.is_some(), "a bare BadTag backs the source off");
    let epoch = net.guard.epoch();
    // The host is replaced (a rename or a passcode change): same project state, a registry of its own.
    first.registry().cutover();
    drop(first);
    let (second, _) = host_on(net.host_parts());
    assert_eq!(second.guard().epoch(), epoch);
    assert_eq!(
        second.guard().source_backoff(LOCAL),
        backoff,
        "backoff kept"
    );
    assert!(second.guard().has_notice(), "notice counts kept");
    assert!(
        std::ptr::eq(Arc::as_ptr(second.admission()), Arc::as_ptr(&net.admission)),
        "the admission counts are the project's too"
    );
    assert_eq!(second.registry().registered(), 0, "a registry of its own");
}

fn ticket(guard: &ProjectGuard, id: u8) -> PendingTicket {
    PendingTicket {
        id: [id; 16],
        secret: Zeroizing::new([2; 32]),
        peer: [7; 16],
        epoch: guard.epoch(),
    }
}

#[test]
fn a_new_host_gives_the_guard_its_instance_so_an_installed_ticket_is_kept() {
    let guard = ProjectGuard::new(Arc::new(SystemClock));
    let (host, _) = host_on(HostParts::for_tests(
        guard.clone(),
        AdmissionLimits::default(),
    ));
    guard.install_ticket(ticket(&guard, 1));
    assert_eq!(
        guard.ticket_ids(),
        vec![[1; 16]],
        "without an own instance the guard drops every ticket"
    );
    drop(host);
}

#[test]
fn a_rebuilt_host_replaces_the_instance_and_the_old_tickets_end() {
    let net = noriba_gui::messaging::ProjectNet::new();
    let (first, _) = host_on(net.host_parts());
    net.guard.install_ticket(ticket(&net.guard, 1));
    assert_eq!(net.guard.ticket_ids().len(), 1);
    first.registry().cutover();
    drop(first);
    // Building the new host changes nothing: it may yet be discarded. Installing it hands the guard its instance,
    // and the peers bound their tickets to the old one (spec 5.2), so the old tickets end then.
    let (second, _) = host_on(net.host_parts());
    assert_eq!(
        net.guard.ticket_ids().len(),
        1,
        "a build alone keeps the tickets"
    );
    second.adopt_instance();
    assert!(net.guard.ticket_ids().is_empty(), "the old tickets ended");
    net.guard.install_ticket(ticket(&net.guard, 2));
    assert_eq!(net.guard.ticket_ids(), vec![[2; 16]]);
    drop(second);
}

/// A real handshake of `Kind::Message` that ends with a valid Ta; the caller keeps the session and so sends no
/// frame: the host's thread waits in its single frame read.
fn authenticated_message_peer(
    host: &MessagingHost,
) -> (noriba_messaging::handshake::Session, TcpStream) {
    let mut raw = connect(host);
    let ends = Endpoints::of_initiator(&raw).expect("endpoints");
    let sender = ProjectGuard::new(Arc::new(SystemClock));
    let lease = sender.try_send_lease().expect("a fresh guard has budget");
    let session = initiate(
        &mut raw,
        ends,
        &key(),
        CI_LAN,
        Kind::Message,
        SENDER,
        None,
        OfferPlan::Bare(lease),
        &sender,
    )
    .unwrap_or_else(|f| panic!("a handshake with a known passcode failed: {}", f.error));
    (session, raw)
}

#[test]
fn authenticated_message_connections_that_send_no_frame_keep_their_handshake_slot() {
    let guard = ProjectGuard::new(Arc::new(SystemClock));
    // 4 handshake slots, 1 of them for ticketed connections only: 3 bare ones fit.
    let (host, _) = host_on(HostParts::for_tests(guard.clone(), small_limits()));
    let held: Vec<_> = (0..3).map(|_| authenticated_message_peer(&host)).collect();
    // The positive signal first: all three passed Ta and still count (a slot that went back at the end of
    // the handshake would show 0 here).
    wait_until("three held slots", Duration::from_secs(2), || {
        host.admission().counts().handshake == 3
    });
    // A fourth bare connection finds no slot past the cap: its handshake is refused.
    let mut raw = connect(&host);
    let ends = Endpoints::of_initiator(&raw).expect("endpoints");
    let sender = ProjectGuard::new(Arc::new(SystemClock));
    let lease = sender.try_send_lease().expect("budget");
    let fourth = initiate(
        &mut raw,
        ends,
        &key(),
        CI_LAN,
        Kind::Message,
        SENDER,
        None,
        OfferPlan::Bare(lease),
        &sender,
    );
    assert!(fourth.is_err(), "no handshake slot past the cap");
    assert_eq!(host.admission().counts().handshake, 3);
    // Closing the held connections (their sockets) ends the frame reads and gives every slot back.
    drop(held);
    wait_until("all slots back", Duration::from_secs(5), || {
        host.admission().counts().handshake == 0
    });
}
