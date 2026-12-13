//! Tests of the named-peer service (#375): the two threads run for real behind in-memory seams (a datagram
//! network, a fake resolver and a fake `/32` interface table), with shrunk timers. No real port is bound except in
//! the one `UdpDatagram` smoke test, which uses an ephemeral loopback port. Every wait has a deadline.

use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use noriba_messaging::lookup::{Answer, QUERY_LEN, Query, Tag};
use noriba_messaging::named::{NameState, Resolver};
use noriba_messaging::route::{IfaceV4, NetView};

use super::{
    Bind, Datagram, Intervals, LookupNameState, NamedConfig, NamedHub, NamedPeers, NamedSeams,
    PortState, UdpDatagram,
};

const TAG: Tag = [7u8; 32];
const PORT: u16 = 47100;
const A_IP: Ipv4Addr = Ipv4Addr::new(100, 68, 250, 16);
const B_IP: Ipv4Addr = Ipv4Addr::new(100, 120, 19, 84);
const A_LISTENER: u16 = 41000;
const B_LISTENER: u16 = 42000;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn fast() -> Intervals {
    Intervals {
        resolve_tick: Duration::from_millis(20),
        re_resolve: Duration::from_millis(150),
        bind_backoff: [Duration::from_millis(20); 4],
        recv_timeout: Duration::from_millis(10),
        idle_turn: Duration::from_millis(20),
        target_refresh: Duration::from_millis(50),
    }
}

/// Polls `f` until it holds, for at most 5 s.
fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Asserts that `f` keeps being true for `ms` milliseconds.
fn holds_for(ms: u64, what: &str, mut f: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < until {
        assert!(f(), "did not hold: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

type Packet = (Vec<u8>, SocketAddrV4);

/// An in-memory datagram network: whoever is registered at an address receives what is sent to it.
#[derive(Default)]
struct Net {
    routes: Mutex<HashMap<SocketAddrV4, Sender<Packet>>>,
    queries: Mutex<Vec<Ipv4Addr>>,
}

impl Net {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn register(&self, addr: SocketAddrV4) -> Receiver<Packet> {
        let (tx, rx) = channel();
        lock(&self.routes).insert(addr, tx);
        rx
    }

    fn deliver(&self, from: SocketAddrV4, to: SocketAddrV4, buf: &[u8]) {
        if buf.len() == QUERY_LEN {
            lock(&self.queries).push(*to.ip());
        }
        if let Some(tx) = lock(&self.routes).get(&to) {
            let _ = tx.send((buf.to_vec(), from));
        }
    }

    fn is_bound(&self, addr: SocketAddrV4) -> bool {
        lock(&self.routes).contains_key(&addr)
    }

    /// How many query-sized datagrams were sent to `ip`.
    fn queries_to(&self, ip: Ipv4Addr) -> usize {
        lock(&self.queries).iter().filter(|i| **i == ip).count()
    }
}

struct FakeSocket {
    net: Arc<Net>,
    local: SocketAddrV4,
    rx: Mutex<Receiver<Packet>>,
}

impl Datagram for FakeSocket {
    fn send_to(&self, buf: &[u8], to: SocketAddrV4) -> io::Result<()> {
        self.net.deliver(self.local, to, buf);
        Ok(())
    }

    fn recv_from(
        &self,
        buf: &mut [u8],
        timeout: Duration,
    ) -> io::Result<Option<(usize, SocketAddrV4)>> {
        let Ok((data, from)) = lock(&self.rx).recv_timeout(timeout) else {
            return Ok(None);
        };
        // Like a real socket: a datagram longer than the buffer is cut to it.
        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        Ok(Some((n, from)))
    }
}

impl Drop for FakeSocket {
    fn drop(&mut self) {
        lock(&self.net.routes).remove(&self.local);
    }
}

struct FakeBind {
    net: Arc<Net>,
    ip: Ipv4Addr,
    failures_left: AtomicUsize,
    ports: Mutex<Vec<u16>>,
}

impl FakeBind {
    fn calls(&self) -> usize {
        lock(&self.ports).len()
    }
}

impl Bind for FakeBind {
    fn bind(&self, port: u16) -> io::Result<Arc<dyn Datagram>> {
        lock(&self.ports).push(port);
        if self
            .failures_left
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err(io::Error::from(io::ErrorKind::AddrInUse));
        }
        let local = SocketAddrV4::new(self.ip, port);
        let rx = self.net.register(local);
        Ok(Arc::new(FakeSocket {
            net: self.net.clone(),
            local,
            rx: Mutex::new(rx),
        }))
    }
}

#[derive(Default)]
struct FakeResolver(Mutex<HashMap<String, Vec<Ipv4Addr>>>);

impl FakeResolver {
    fn with(entries: &[(&str, Ipv4Addr)]) -> Arc<Self> {
        let r = Self::default();
        for (name, ip) in entries {
            r.set(name, *ip);
        }
        Arc::new(r)
    }

    fn set(&self, name: &str, ip: Ipv4Addr) {
        self.set_all(name, &[ip]);
    }

    fn set_all(&self, name: &str, ips: &[Ipv4Addr]) {
        lock(&self.0).insert(name.to_owned(), ips.to_vec());
    }
}

impl Resolver for FakeResolver {
    fn resolve_v4(&self, name: &str) -> io::Result<Vec<Ipv4Addr>> {
        lock(&self.0)
            .get(name)
            .cloned()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
}

/// An interface table with one address; `source_for` refuses loopback so no dial looks like an own-PC one.
struct FakeView {
    own: Ipv4Addr,
    prefix: u8,
}

impl NetView for FakeView {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>> {
        Ok(vec![IfaceV4 {
            ip: self.own,
            prefix: self.prefix,
        }])
    }

    fn source_for(&self, dest: SocketAddrV4) -> io::Result<Ipv4Addr> {
        if dest.ip().is_loopback() {
            return Err(io::Error::from(io::ErrorKind::NetworkUnreachable));
        }
        Ok(self.own)
    }
}

/// One side of a test: a service with its hub, its fake bind and its fake resolver.
struct Side {
    hub: Arc<NamedHub>,
    bind: Arc<FakeBind>,
    resolver: Arc<FakeResolver>,
    peers: NamedPeers,
}

fn config(names: &[&str], port: u16) -> NamedConfig {
    NamedConfig {
        peers: names.iter().map(|n| (*n).to_owned()).collect(),
        lookup_port: port,
    }
}

fn seams_for(
    net: &Arc<Net>,
    own: Ipv4Addr,
    prefix: u8,
    listener: u16,
    resolver: &Arc<FakeResolver>,
    failures: usize,
) -> (NamedSeams, Arc<FakeBind>) {
    let bind = Arc::new(FakeBind {
        net: net.clone(),
        ip: own,
        failures_left: AtomicUsize::new(failures),
        ports: Mutex::new(Vec::new()),
    });
    let seams = NamedSeams {
        resolver: resolver.clone(),
        net: Arc::new(FakeView { own, prefix }),
        bind: bind.clone(),
        own_tags: Arc::new(|| vec![TAG]),
        port_of: Arc::new(move |t| (*t == TAG).then_some(listener)),
    };
    (seams, bind)
}

/// How to build one side of a test.
struct Spec {
    own: Ipv4Addr,
    prefix: u8,
    listener: u16,
    cfg: NamedConfig,
    resolver: Arc<FakeResolver>,
    failures: usize,
    intervals: Intervals,
}

fn side_with(net: &Arc<Net>, spec: Spec) -> Side {
    let hub = NamedHub::disabled();
    let (seams, bind) = seams_for(
        net,
        spec.own,
        spec.prefix,
        spec.listener,
        &spec.resolver,
        spec.failures,
    );
    let peers = NamedPeers::start_with_intervals(hub.clone(), spec.cfg, seams, spec.intervals);
    Side {
        hub,
        bind,
        resolver: spec.resolver,
        peers,
    }
}

fn side(
    net: &Arc<Net>,
    own: Ipv4Addr,
    listener: u16,
    names: &[&str],
    resolver: Arc<FakeResolver>,
) -> Side {
    side_with(
        net,
        Spec {
            own,
            prefix: 32,
            listener,
            cfg: config(names, PORT),
            resolver,
            failures: 0,
            intervals: fast(),
        },
    )
}

fn sa(ip: Ipv4Addr, port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(ip, port)
}

fn lookup_of(s: &Side) -> Option<LookupNameState> {
    s.hub.states().0.first().map(|n| n.lookup.clone())
}

/// A hand-driven peer at `addr`, with no service behind it.
fn endpoint(net: &Arc<Net>, addr: SocketAddrV4) -> Receiver<Packet> {
    net.register(addr)
}

fn recv_query(rx: &Receiver<Packet>) -> Option<(Query, SocketAddrV4)> {
    let (data, from) = rx.recv_timeout(Duration::from_secs(5)).ok()?;
    Some((Query::decode(&data)?, from))
}

fn query(nonce: u8) -> Vec<u8> {
    Query {
        nonce: [nonce; 8],
        tag: TAG,
    }
    .encode()
    .to_vec()
}

#[test]
fn empty_peers_bind_nothing_and_the_state_is_off() {
    let net = Net::new();
    let a = side(&net, A_IP, A_LISTENER, &[], FakeResolver::with(&[]));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(a.bind.calls(), 0);
    assert_eq!(a.hub.states(), (Vec::new(), PortState::Off));
    assert!(a.hub.scope().is_empty());
}

#[test]
fn empty_peers_still_drain_the_lost_queue() {
    let net = Net::new();
    let a = side(&net, A_IP, A_LISTENER, &[], FakeResolver::with(&[]));
    a.hub.session_lost(sa(B_IP, 5000));
    assert_eq!(a.hub.pending_lost(), 1);
    wait_for("the lost queue is drained", || a.hub.pending_lost() == 0);
    assert_eq!(a.bind.calls(), 0);
}

#[test]
fn two_services_that_name_each_other_exchange_answers() {
    let net = Net::new();
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["b.example"],
        FakeResolver::with(&[("b.example", B_IP)]),
    );
    let b = side(
        &net,
        B_IP,
        B_LISTENER,
        &["a.example"],
        FakeResolver::with(&[("a.example", A_IP)]),
    );
    wait_for("A hears B", || {
        a.hub.answers_for(&TAG).1 == vec![(sa(B_IP, B_LISTENER), "b.example".to_owned())]
    });
    wait_for("B hears A", || {
        b.hub.answers_for(&TAG).1 == vec![(sa(A_IP, A_LISTENER), "a.example".to_owned())]
    });
    wait_for("A shows Answered", || {
        lookup_of(&a) == Some(LookupNameState::Answered)
    });
    assert_eq!(a.hub.states().1, PortState::Listening);
    assert_eq!(a.bind.ports.lock().unwrap().as_slice(), &[PORT]);
}

#[test]
fn a_peer_that_does_not_name_us_gets_us_no_answer() {
    let net = Net::new();
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["b.example"],
        FakeResolver::with(&[("b.example", B_IP)]),
    );
    let b_resolver = FakeResolver::with(&[("c.example", Ipv4Addr::new(100, 77, 0, 1))]);
    let _b = side(&net, B_IP, B_LISTENER, &["c.example"], b_resolver);
    wait_for("a first query", || net.queries_to(B_IP) >= 1);
    // A second ask without waiting out the back-off.
    a.peers.reconfigure(config(&["b.example"], PORT));
    wait_for("NoAnswer", || {
        lookup_of(&a) == Some(LookupNameState::NoAnswer)
    });
    assert!(a.hub.answers_for(&TAG).1.is_empty());
}

#[test]
fn a_view_without_a_32_source_is_no_tunnel_and_nothing_is_sent() {
    let net = Net::new();
    let b_end = endpoint(&net, sa(B_IP, PORT));
    let a = side_with(
        &net,
        Spec {
            own: Ipv4Addr::new(192, 168, 1, 5),
            prefix: 24,
            listener: A_LISTENER,
            cfg: config(&["b.example"], PORT),
            resolver: FakeResolver::with(&[("b.example", B_IP)]),
            failures: 0,
            intervals: fast(),
        },
    );
    wait_for("NoTunnel", || {
        lookup_of(&a) == Some(LookupNameState::NoTunnel)
    });
    holds_for(200, "no query leaves", || {
        net.queries_to(B_IP) == 0 && b_end.try_recv().is_err()
    });
}

#[test]
fn a_taken_port_shows_in_use_and_is_retried_until_it_binds() {
    let net = Net::new();
    let slow = Intervals {
        bind_backoff: [Duration::from_millis(150); 4],
        ..fast()
    };
    let a = side_with(
        &net,
        Spec {
            own: A_IP,
            prefix: 32,
            listener: A_LISTENER,
            cfg: config(&["b.example"], PORT),
            resolver: FakeResolver::with(&[("b.example", B_IP)]),
            failures: 2,
            intervals: slow,
        },
    );
    wait_for("InUse", || a.hub.states().1 == PortState::InUse);
    wait_for("Listening", || a.hub.states().1 == PortState::Listening);
    assert_eq!(a.bind.calls(), 3);
}

#[test]
fn reconfigure_with_a_new_port_rebinds() {
    let net = Net::new();
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["b.example"],
        FakeResolver::with(&[("b.example", B_IP)]),
    );
    wait_for("bound", || net.is_bound(sa(A_IP, PORT)));
    a.peers.reconfigure(config(&["b.example"], 47200));
    wait_for("rebound", || net.is_bound(sa(A_IP, 47200)));
    assert!(!net.is_bound(sa(A_IP, PORT)));
    assert_eq!(a.bind.ports.lock().unwrap().as_slice(), &[PORT, 47200]);
}

#[test]
fn removing_a_name_drops_its_answers_and_stops_asking_it() {
    let net = Net::new();
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["b.example"],
        FakeResolver::with(&[("b.example", B_IP)]),
    );
    let _b = side(
        &net,
        B_IP,
        B_LISTENER,
        &["a.example"],
        FakeResolver::with(&[("a.example", A_IP)]),
    );
    wait_for("answered", || !a.hub.answers_for(&TAG).1.is_empty());
    a.resolver.set("c.example", Ipv4Addr::new(100, 77, 0, 1));
    a.peers.reconfigure(config(&["c.example"], PORT));
    wait_for("answers dropped", || a.hub.answers_for(&TAG).1.is_empty());
    wait_for("B left the scope", || !a.hub.scope().contains(B_IP));
    let before = net.queries_to(B_IP);
    holds_for(250, "no new query to the removed name", || {
        net.queries_to(B_IP) == before
    });
}

#[test]
fn reconfigure_to_an_empty_list_closes_the_socket_and_clears_everything() {
    let net = Net::new();
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["b.example"],
        FakeResolver::with(&[("b.example", B_IP)]),
    );
    let _b = side(
        &net,
        B_IP,
        B_LISTENER,
        &["a.example"],
        FakeResolver::with(&[("a.example", A_IP)]),
    );
    wait_for("answered", || !a.hub.answers_for(&TAG).1.is_empty());
    a.peers.reconfigure(config(&[], PORT));
    wait_for("off", || a.hub.states() == (Vec::new(), PortState::Off));
    wait_for("socket closed", || !net.is_bound(sa(A_IP, PORT)));
    wait_for("answers cleared", || a.hub.answers_for(&TAG).1.is_empty());
    wait_for("scope cleared", || a.hub.scope().is_empty());
    // Naming a peer again binds again.
    a.peers.reconfigure(config(&["b.example"], PORT));
    wait_for("bound again", || net.is_bound(sa(A_IP, PORT)));
    assert_eq!(a.bind.calls(), 2);
}

#[test]
fn a_scope_change_moves_the_queries_to_the_new_address() {
    let net = Net::new();
    let ip1 = Ipv4Addr::new(100, 77, 0, 1);
    let ip2 = Ipv4Addr::new(100, 77, 0, 2);
    let e1 = endpoint(&net, sa(ip1, PORT));
    let e2 = endpoint(&net, sa(ip2, PORT));
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["b.example"],
        FakeResolver::with(&[("b.example", ip1)]),
    );
    assert!(
        recv_query(&e1).is_some(),
        "the first query goes to the first address"
    );
    a.resolver.set("b.example", ip2);
    assert!(
        recv_query(&e2).is_some(),
        "the new address is asked as soon as it is resolved"
    );
    while e1.try_recv().is_ok() {}
    holds_for(250, "the old address is not asked again", || {
        e1.try_recv().is_err()
    });
}

#[test]
fn a_wake_asks_again_before_the_back_off_would() {
    let net = Net::new();
    let ip1 = Ipv4Addr::new(100, 77, 0, 1);
    let e1 = endpoint(&net, sa(ip1, PORT));
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["b.example"],
        FakeResolver::with(&[("b.example", ip1)]),
    );
    assert!(recv_query(&e1).is_some());
    let t0 = Instant::now();
    a.peers.wake();
    assert!(recv_query(&e1).is_some(), "a second query after the wake");
    assert!(
        t0.elapsed() < Duration::from_millis(1800),
        "the first back-off step is 2 s, the wake must not wait for it"
    );
}

#[test]
fn drop_returns_at_once_and_the_threads_let_go() {
    let net = Net::new();
    let hub = NamedHub::disabled();
    let resolver = FakeResolver::with(&[("b.example", B_IP)]);
    let (seams, _bind) = seams_for(&net, A_IP, 32, A_LISTENER, &resolver, 0);
    // The production timers: the resolve thread sleeps 5 s between looks.
    let peers = NamedPeers::start(hub.clone(), config(&["b.example"], PORT), seams);
    wait_for("running", || hub.states().1 == PortState::Listening);
    let t0 = Instant::now();
    drop(peers);
    assert!(
        t0.elapsed() < Duration::from_millis(100),
        "Drop must not wait for a thread"
    );
    // Both threads end within one turn and release the hub they held.
    wait_for("threads gone", || Arc::strong_count(&hub) == 1);
}

#[test]
fn a_query_from_outside_the_scope_or_of_a_wrong_length_gets_no_answer() {
    let net = Net::new();
    let b_end = endpoint(&net, sa(B_IP, PORT));
    let stranger = Ipv4Addr::new(100, 99, 0, 9);
    let s_end = endpoint(&net, sa(stranger, PORT));
    let _a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["b.example"],
        FakeResolver::with(&[("b.example", B_IP)]),
    );
    // The first query of A shows that its socket is bound.
    assert!(recv_query(&b_end).is_some());
    net.deliver(sa(stranger, PORT), sa(A_IP, PORT), &query(1));
    assert!(
        s_end.recv_timeout(Duration::from_millis(300)).is_err(),
        "out of scope: silence"
    );
    for len in [QUERY_LEN - 1, QUERY_LEN + 1, QUERY_LEN + 40] {
        net.deliver(sa(B_IP, PORT), sa(A_IP, PORT), &vec![0u8; len]);
    }
    net.deliver(sa(B_IP, PORT), sa(A_IP, PORT), &query(2));
    // Only the well-formed query of the named peer is answered, and with the listener port.
    let (data, _) = b_end
        .recv_timeout(Duration::from_secs(5))
        .expect("an answer");
    let answer = Answer::decode(&data).expect("an answer, not another query");
    assert_eq!(
        (answer.nonce, answer.tag, answer.port),
        ([2; 8], TAG, A_LISTENER)
    );
}

#[test]
fn an_answer_from_the_wrong_source_port_is_ignored() {
    let net = Net::new();
    let b_end = endpoint(&net, sa(B_IP, PORT));
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["b.example"],
        FakeResolver::with(&[("b.example", B_IP)]),
    );
    let (asked, _) = recv_query(&b_end).expect("the first query");
    let answer = Answer {
        nonce: asked.nonce,
        tag: asked.tag,
        port: 5555,
    }
    .encode();
    net.deliver(sa(B_IP, PORT + 1), sa(A_IP, PORT), &answer);
    holds_for(200, "an answer from another port is not taken", || {
        a.hub.answers_for(&TAG).1.is_empty()
    });
    net.deliver(sa(B_IP, PORT), sa(A_IP, PORT), &answer);
    wait_for("the right source is taken", || {
        a.hub.answers_for(&TAG).1 == vec![(sa(B_IP, 5555), "b.example".to_owned())]
    });
}

#[test]
fn an_unresolved_name_shows_resolving_then_not_found_and_is_never_asked() {
    let net = Net::new();
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["nobody.example"],
        FakeResolver::with(&[]),
    );
    wait_for("not found", || {
        a.hub.states().0.first().map(|n| n.state.clone()) == Some(NameState::NotFound)
    });
    assert_eq!(lookup_of(&a), Some(LookupNameState::Pending));
    assert!(lock(&net.queries).is_empty());
}

#[test]
fn the_real_socket_binds_exclusively_and_receives_on_loopback() {
    let loopback = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
    let first = UdpDatagram::bind_to(loopback).expect("bind");
    let port = first.local_port().expect("port");
    let to = sa(Ipv4Addr::LOCALHOST, port);
    let mut buf = [0u8; 8];
    assert_eq!(
        first
            .recv_from(&mut buf, Duration::from_millis(20))
            .unwrap(),
        None
    );
    first.send_to(b"ping", to).expect("send");
    let (n, from) = first
        .recv_from(&mut buf, Duration::from_secs(2))
        .unwrap()
        .expect("the datagram");
    assert_eq!((&buf[..n], from), (&b"ping"[..], to));
    // No SO_REUSEADDR anywhere, and exclusive on Windows: a second socket cannot take the same port.
    assert!(UdpDatagram::bind_to(to).is_err());
}

#[test]
fn a_name_that_resolves_to_this_pc_is_never_asked() {
    let net = Net::new();
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["me.example"],
        FakeResolver::with(&[("me.example", A_IP)]),
    );
    wait_for("ThisPc", || {
        a.hub.states().0.first().map(|n| n.state.clone()) == Some(NameState::ThisPc)
    });
    assert_eq!(lookup_of(&a), Some(LookupNameState::Pending));
    holds_for(200, "nothing is sent", || lock(&net.queries).is_empty());
}

#[test]
fn an_address_of_an_own_lan_subnet_is_asked() {
    let net = Net::new();
    let lan_peer = Ipv4Addr::new(192, 168, 1, 9);
    let e = endpoint(&net, sa(lan_peer, PORT));
    let _a = side_with(
        &net,
        Spec {
            own: Ipv4Addr::new(192, 168, 1, 5),
            prefix: 24,
            listener: A_LISTENER,
            cfg: config(&["lan.example"], PORT),
            resolver: FakeResolver::with(&[("lan.example", lan_peer)]),
            failures: 0,
            intervals: fast(),
        },
    );
    assert!(
        recv_query(&e).is_some(),
        "a Lan route is asked like a tunnel one"
    );
}

#[test]
fn a_scope_change_asks_the_unchanged_addresses_again_early() {
    let net = Net::new();
    let ip1 = Ipv4Addr::new(100, 77, 0, 1);
    let ip2 = Ipv4Addr::new(100, 77, 0, 2);
    let e1 = endpoint(&net, sa(ip1, PORT));
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["b.example"],
        FakeResolver::with(&[("b.example", ip1)]),
    );
    assert!(recv_query(&e1).is_some());
    let t0 = Instant::now();
    // ip1 stays, ip2 joins: only the scope poke can make ip1 be asked before its 2 s back-off ends.
    a.resolver.set_all("b.example", &[ip1, ip2]);
    assert!(recv_query(&e1).is_some(), "ip1 is asked again");
    assert!(
        t0.elapsed() < Duration::from_millis(1800),
        "not by the back-off"
    );
}

#[test]
fn a_peer_that_stops_answering_loses_its_answer() {
    let net = Net::new();
    let e = endpoint(&net, sa(B_IP, PORT));
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["b.example"],
        FakeResolver::with(&[("b.example", B_IP)]),
    );
    let (asked, _) = recv_query(&e).expect("the first query");
    let answer = Answer {
        nonce: asked.nonce,
        tag: asked.tag,
        port: 5555,
    }
    .encode();
    net.deliver(sa(B_IP, PORT), sa(A_IP, PORT), &answer);
    wait_for("answered", || {
        lookup_of(&a) == Some(LookupNameState::Answered)
    });
    // Two asks that nobody answers (each reconfigure asks at once).
    for _ in 0..2 {
        a.peers.reconfigure(config(&["b.example"], PORT));
        assert!(recv_query(&e).is_some());
    }
    wait_for("the stale answer is dropped", || {
        a.hub.answers_for(&TAG).1.is_empty()
    });
    wait_for("NoAnswer", || {
        lookup_of(&a) == Some(LookupNameState::NoAnswer)
    });
}

#[test]
fn turning_named_peers_on_keeps_the_scope() {
    let net = Net::new();
    let a = side(&net, A_IP, A_LISTENER, &[], FakeResolver::with(&[]));
    std::thread::sleep(Duration::from_millis(60));
    a.peers.reconfigure(config(&["100.120.19.84"], PORT));
    wait_for("scope set", || a.hub.scope().contains(B_IP));
    // The lookup thread, still idle a moment ago, must not wipe what the resolve thread published.
    holds_for(300, "the scope stays", || a.hub.scope().contains(B_IP));
}
