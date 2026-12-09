//! Bare-path handshake tests (#357 Task 7): two real peers over an in-memory duplex pipe, plus hand-written
//! raw peers for the malformed-wire cases. No sockets, no sleeps: timeouts are injected through the pipe.

use super::*;
use crate::cpace::{CI_LAN, Initiator as CpInit, Responder as CpResp};
use crate::crypto::MasterKey;
use std::collections::VecDeque;
use std::io::{self, Write};
use std::net::Ipv4Addr;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

// ---------------------------------------------------------------------------------------------------------
// In-memory duplex pipe
// ---------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct ChanState {
    buf: VecDeque<u8>,
    /// The writing end is gone: readers see EOF once the buffer is empty.
    closed: bool,
    /// The reading end is gone: writers get `BrokenPipe`.
    reader_gone: bool,
}

#[derive(Default)]
struct Chan {
    st: Mutex<ChanState>,
    cv: Condvar,
}

struct End {
    rx: Arc<Chan>,
    tx: Arc<Chan>,
    timeout: Duration,
    /// Bytes this end may still write; `None` = unlimited. Hitting zero fails the write.
    write_budget: Option<usize>,
    /// XOR 1 into the byte at this index of what this end reads (a flipped byte in transit).
    flip_read: Option<usize>,
    read_pos: usize,
}

fn pipe() -> (End, End) {
    let (x, y) = (Arc::new(Chan::default()), Arc::new(Chan::default()));
    let end = |rx: &Arc<Chan>, tx: &Arc<Chan>| End {
        rx: rx.clone(),
        tx: tx.clone(),
        timeout: Duration::from_secs(5),
        write_budget: None,
        flip_read: None,
        read_pos: 0,
    };
    (end(&x, &y), end(&y, &x))
}

impl io::Read for End {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut st = self.rx.st.lock().unwrap();
        loop {
            if !st.buf.is_empty() {
                let n = out.len().min(st.buf.len());
                for slot in out.iter_mut().take(n) {
                    *slot = st.buf.pop_front().unwrap();
                    if self.flip_read == Some(self.read_pos) {
                        *slot ^= 1;
                    }
                    self.read_pos += 1;
                }
                return Ok(n);
            }
            if st.closed {
                return Ok(0);
            }
            let (g, t) = self.rx.cv.wait_timeout(st, self.timeout).unwrap();
            st = g;
            if t.timed_out() && st.buf.is_empty() && !st.closed {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
    }
}

impl Write for End {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let n = match self.write_budget {
            Some(0) => return Err(io::ErrorKind::BrokenPipe.into()),
            Some(b) => data.len().min(b),
            None => data.len(),
        };
        let mut st = self.tx.st.lock().unwrap();
        if st.reader_gone {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        st.buf.extend(&data[..n]);
        if let Some(b) = &mut self.write_budget {
            *b -= n;
        }
        self.tx.cv.notify_all();
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for End {
    fn drop(&mut self) {
        self.tx.st.lock().unwrap().closed = true;
        self.tx.cv.notify_all();
        self.rx.st.lock().unwrap().reader_gone = true;
    }
}

// ---------------------------------------------------------------------------------------------------------
// Fakes recording lease events
// ---------------------------------------------------------------------------------------------------------

type Log = Arc<Mutex<Vec<String>>>;

fn log() -> Log {
    Arc::new(Mutex::new(Vec::new()))
}

fn events(l: &Log) -> Vec<String> {
    l.lock().unwrap().clone()
}

struct FakeSend {
    log: Log,
    spent: bool,
}

impl SendLease for FakeSend {
    fn spend(mut self: Box<Self>) {
        self.spent = true;
        self.log.lock().unwrap().push("spend".into());
    }
}

impl Drop for FakeSend {
    fn drop(&mut self) {
        if !self.spent {
            self.log.lock().unwrap().push("refund".into());
        }
    }
}

struct FakeLease {
    log: Log,
    started: bool,
    done: bool,
}

impl ResponderLease for FakeLease {
    fn msg2_write_started(&mut self) {
        self.started = true;
        self.log.lock().unwrap().push("started".into());
    }
    fn succeed(mut self: Box<Self>) {
        self.done = true;
        self.log.lock().unwrap().push("succeed".into());
    }
}

impl Drop for FakeLease {
    fn drop(&mut self) {
        if !self.done {
            let what = if self.started { "spend" } else { "refund" };
            self.log.lock().unwrap().push(what.into());
        }
    }
}

struct FakeGate {
    log: Log,
    refuse: bool,
}

impl ResponderGate for FakeGate {
    fn begin(&mut self, ticketed: bool) -> Result<Box<dyn ResponderLease>, ()> {
        if self.refuse {
            self.log.lock().unwrap().push("begin-refused".into());
            return Err(());
        }
        self.log.lock().unwrap().push(format!("begin({ticketed})"));
        Ok(Box::new(FakeLease {
            log: self.log.clone(),
            started: false,
            done: false,
        }))
    }
}

const EPOCH: u64 = 7;

struct FakePolicy;

impl TicketPolicy for FakePolicy {
    fn epoch(&self) -> u64 {
        EPOCH
    }
    fn ticket_for_offer(&self, _: &[u8; 16], _: &InstanceId) -> Option<(TicketCopy, u64)> {
        None
    }
    fn accept_offer(&self, _: &[u8; 16], _: u64, _: u64) -> bool {
        false
    }
    fn mark_used(&self, _: &[u8; 16], _: u64) {}
}

// ---------------------------------------------------------------------------------------------------------
// Scenario runner: a real initiator and a real responder, each on its own thread
// ---------------------------------------------------------------------------------------------------------

const A: InstanceId = [0xA1; 16];
const B: InstanceId = [0xB2; 16];

fn ends() -> Endpoints {
    Endpoints::explicit(
        SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 10), 50000),
        SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 20), 47321),
    )
}

fn other_ends() -> Endpoints {
    ends_of([192, 168, 1, 10], 50001, [192, 168, 1, 20], 47321)
}

fn ends_of(ip_i: [u8; 4], port_i: u16, ip_r: [u8; 4], port_r: u16) -> Endpoints {
    Endpoints::explicit(
        SocketAddrV4::new(Ipv4Addr::from(ip_i), port_i),
        SocketAddrV4::new(Ipv4Addr::from(ip_r), port_r),
    )
}

type Outcome = Result<Session, HandshakeFailure>;

#[derive(Clone, Copy)]
struct Cfg {
    pass_i: u8,
    pass_r: u8,
    ends_i: Endpoints,
    ends_r: Endpoints,
    kind: Kind,
    accept: &'static [Kind],
    own_i: InstanceId,
    own_r: InstanceId,
    expect: Option<InstanceId>,
    refuse: bool,
    flip_r_read: Option<usize>,
    flip_i_read: Option<usize>,
    write_budget_i: Option<usize>,
}

impl Cfg {
    fn new() -> Self {
        Self {
            pass_i: 1,
            pass_r: 1,
            ends_i: ends(),
            ends_r: ends(),
            kind: Kind::Message,
            accept: &[Kind::Message, Kind::Mirror],
            own_i: A,
            own_r: B,
            expect: None,
            refuse: false,
            flip_r_read: None,
            flip_i_read: None,
            write_budget_i: None,
        }
    }
}

struct Out {
    init: Outcome,
    resp: Outcome,
    /// The two stream ends, kept only when that side succeeded (a failed side closes its stream).
    a: Option<End>,
    b: Option<End>,
    gate: Vec<String>,
    send: Vec<String>,
}

fn key(n: u8) -> MasterKey {
    MasterKey::from_bytes([n; 32])
}

fn run(c: Cfg) -> Out {
    let (mut a, mut b) = pipe();
    b.flip_read = c.flip_r_read;
    a.flip_read = c.flip_i_read;
    a.write_budget = c.write_budget_i;
    let (send, gate) = (log(), log());
    let (sl, gl) = (send.clone(), gate.clone());
    let ti = thread::spawn(move || {
        let plan = OfferPlan::Bare(Box::new(FakeSend {
            log: sl,
            spent: false,
        }));
        let r = initiate(
            &mut a,
            c.ends_i,
            &key(c.pass_i),
            CI_LAN,
            c.kind,
            c.own_i,
            c.expect,
            plan,
            &FakePolicy,
        );
        (r.is_ok().then_some(a), r)
    });
    let tr = thread::spawn(move || {
        let mut g = FakeGate {
            log: gl,
            refuse: c.refuse,
        };
        let r = respond(
            &mut b,
            c.ends_r,
            &key(c.pass_r),
            CI_LAN,
            c.accept,
            c.own_r,
            &FakePolicy,
            &mut g,
        );
        (r.is_ok().then_some(b), r)
    });
    let (a, init) = ti.join().unwrap();
    let (b, resp) = tr.join().unwrap();
    Out {
        init,
        resp,
        a,
        b,
        gate: events(&gate),
        send: events(&send),
    }
}

fn fail(r: &Outcome) -> HandshakeFailure {
    match r {
        Err(f) => *f,
        Ok(_) => panic!("expected a failure"),
    }
}

fn err_of(r: &Outcome) -> HandshakeError {
    fail(r).error
}

// ---------------------------------------------------------------------------------------------------------
// Raw peers: hand-built msg1 / msg2 / Ta
// ---------------------------------------------------------------------------------------------------------

const SID: [u8; 16] = [0x55; 16];

fn ad(kind: u8, inst: InstanceId) -> [u8; AD_LEN] {
    let mut v = [0u8; AD_LEN];
    v[0] = kind;
    v[1..].copy_from_slice(&inst);
    v
}

/// A valid bare msg1 and the initiator's CPace state.
fn raw_msg1(pass: u8, kind: u8, inst: InstanceId, offer: u8) -> (Vec<u8>, CpInit) {
    let ad_a = ad(kind, inst);
    let (ya, st) = CpInit::start(key(pass).as_bytes(), CI_LAN, &SID, &ad_a).unwrap();
    let mut m = Vec::new();
    m.extend_from_slice(MAGIC);
    m.extend_from_slice(&SID);
    m.push(AD_LEN as u8);
    m.extend_from_slice(&ad_a);
    m.extend_from_slice(&ya);
    m.push(offer);
    assert_eq!(m.len(), MSG1_LEN);
    (m, st)
}

/// What a responder would answer to `msg1`: the msg2 bytes (with `ty` and `ad_b` as given) and the keys.
fn raw_msg2(msg1: &[u8], pass: u8, ad_b: [u8; AD_LEN], ty: u8, e: Endpoints) -> (Vec<u8>, Keys) {
    let (ad_a, ya) = (&msg1[21..38], &msg1[38..70]);
    let (yb, isk) = CpResp::respond(ya, key(pass).as_bytes(), CI_LAN, &SID, ad_a, &ad_b).unwrap();
    let keys = derive_keys(&isk);
    let tb = tag_r(
        &keys.kc_r,
        &Transcript {
            offer: 0,
            msg2_type: ty,
            ends: e,
            ya,
            ad_a,
            yb: &yb,
            ad_b: &ad_b,
            offer_ext: &[],
            ack_proof: &[],
        },
    );
    let mut m = Vec::new();
    m.extend_from_slice(MAGIC);
    m.push(ty);
    m.extend_from_slice(&ad_b);
    m.extend_from_slice(&yb);
    m.extend_from_slice(&tb);
    (m, keys)
}

/// The initiator's Ta for a msg1 / msg2 pair.
fn raw_ta(st: CpInit, msg1: &[u8], msg2: &[u8], e: Endpoints) -> [u8; 32] {
    let (yb, ad_b) = (&msg2[22..54], &msg2[5..22]);
    let isk = st.finish(yb, ad_b).unwrap();
    let keys = derive_keys(&isk);
    tag_i(
        &keys.kc_i,
        &Transcript {
            offer: 0,
            msg2_type: 1,
            ends: e,
            ya: &msg1[38..70],
            ad_a: &msg1[21..38],
            yb,
            ad_b,
            offer_ext: &[],
            ack_proof: &[],
        },
    )
}

fn read_n(e: &mut End, n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    io::Read::read_exact(e, &mut v).unwrap();
    v
}

/// Everything still readable until EOF or a timeout; the peer must have been dropped or timed out.
fn drain(e: &mut End) -> Vec<u8> {
    let mut v = Vec::new();
    let _ = io::Read::read_to_end(e, &mut v);
    v
}

/// Runs `initiate` against a raw peer; returns the raw end and a handle for the result.
fn spawn_init(c: Cfg, timeout: Duration) -> (End, thread::JoinHandle<Outcome>, Log) {
    let (mut a, peer) = pipe();
    a.timeout = timeout;
    let send = log();
    let sl = send.clone();
    let h = thread::spawn(move || {
        let plan = OfferPlan::Bare(Box::new(FakeSend {
            log: sl,
            spent: false,
        }));
        initiate(
            &mut a,
            c.ends_i,
            &key(c.pass_i),
            CI_LAN,
            c.kind,
            c.own_i,
            c.expect,
            plan,
            &FakePolicy,
        )
    });
    (peer, h, send)
}

struct RawResp {
    peer: End,
    h: thread::JoinHandle<Outcome>,
    gate: Log,
}

/// Runs `respond` against a raw peer; `tune` adjusts the responder's end (timeout, write budget).
fn spawn_resp(c: Cfg, tune: impl FnOnce(&mut End) + Send + 'static) -> RawResp {
    let (peer, mut b) = pipe();
    tune(&mut b);
    let gate = log();
    let gl = gate.clone();
    let h = thread::spawn(move || {
        let mut g = FakeGate {
            log: gl,
            refuse: c.refuse,
        };
        respond(
            &mut b,
            c.ends_r,
            &key(c.pass_r),
            CI_LAN,
            c.accept,
            c.own_r,
            &FakePolicy,
            &mut g,
        )
    });
    RawResp { peer, h, gate }
}

// ---------------------------------------------------------------------------------------------------------
// Pairing
// ---------------------------------------------------------------------------------------------------------

#[test]
fn same_passcode_pairs_sessions_that_interoperate_both_ways() {
    for kind in [Kind::Message, Kind::Mirror] {
        let mut c = Cfg::new();
        c.kind = kind;
        let mut o = run(c);
        let (mut si, mut sr) = (o.init.ok().unwrap(), o.resp.ok().unwrap());
        let (mut a, mut b) = (o.a.take().unwrap(), o.b.take().unwrap());
        si.send.write(&mut a, b"to responder").unwrap();
        assert_eq!(sr.recv.read(&mut b).unwrap(), b"to responder");
        sr.send.write(&mut b, b"to initiator").unwrap();
        assert_eq!(si.recv.read(&mut a).unwrap(), b"to initiator");
        assert_eq!((si.peer_instance, sr.peer_instance), (B, A));
        assert_eq!((si.kind, sr.kind), (kind, kind));
        assert!(!si.ticketed && !sr.ticketed);
        assert_eq!((si.epoch, sr.epoch), (EPOCH, EPOCH));
        assert_eq!(o.gate, ["begin(false)", "started", "succeed"]);
        assert_eq!(o.send, ["refund"]);
        // Only mirror connections may create a ticket, and both sides derive the same one.
        match kind {
            Kind::Message => assert!(si.ticket.is_none() && sr.ticket.is_none()),
            Kind::Mirror => {
                let (ti, tr) = (si.ticket.unwrap(), sr.ticket.unwrap());
                assert_eq!((ti.id, ti.peer, ti.epoch), (tr.id, B, EPOCH));
                assert_eq!(tr.peer, A);
                assert_eq!(*ti.secret, *tr.secret);
            }
        }
    }
}

#[test]
fn different_passcode_is_bad_tag_for_the_initiator_and_abandoned_for_the_responder() {
    let mut c = Cfg::new();
    c.pass_r = 2;
    let o = run(c);
    let (fi, fr) = (fail(&o.init), fail(&o.resp));
    assert_eq!(fi.error, HandshakeError::BadTag);
    assert!(!fi.ticketed && !fi.tags_verified);
    assert_eq!(fr.error, HandshakeError::Abandoned);
    assert!(!fr.ticketed && !fr.tags_verified);
    assert_eq!(fr.stage, Stage::AfterMsg1);
    assert_eq!(o.send, ["spend"]);
    assert_eq!(o.gate, ["begin(false)", "started", "spend"]);
}

#[test]
fn endpoints_that_differ_on_either_end_make_the_tags_disagree() {
    // The responder's address is the end a relay always changes: IP and port, IP only and port only, each in
    // both directions (which side holds the real view), besides the initiator's source port.
    let relay_both = ends_of([192, 168, 1, 10], 50000, [192, 168, 1, 99], 40000);
    let relay_ip = ends_of([192, 168, 1, 10], 50000, [192, 168, 1, 99], 47321);
    let relay_port = ends_of([192, 168, 1, 10], 50000, [192, 168, 1, 20], 40000);
    for other in [other_ends(), relay_both, relay_ip, relay_port] {
        for (ends_i, ends_r) in [(ends(), other), (other, ends())] {
            let mut c = Cfg::new();
            c.ends_i = ends_i;
            c.ends_r = ends_r;
            let o = run(c);
            assert_eq!(err_of(&o.init), HandshakeError::BadTag);
            assert_eq!(err_of(&o.resp), HandshakeError::Abandoned);
            assert_eq!(o.send, ["spend"]);
        }
    }
}

#[test]
fn flipping_any_byte_of_any_message_never_gives_two_sessions() {
    // msg1 (sid, AD length, ADa, Ya, offer, magic) and Ta, as the responder reads them.
    for i in 0..MSG1_LEN + 32 {
        let mut c = Cfg::new();
        c.flip_r_read = Some(i);
        let o = run(c);
        assert!(
            o.init.is_err() || o.resp.is_err(),
            "responder-side byte {i} flipped, both succeeded"
        );
    }
    // msg2 (magic, type, ADb, Yb, Tb), as the initiator reads it.
    for i in 0..86 {
        let mut c = Cfg::new();
        c.flip_i_read = Some(i);
        let o = run(c);
        assert!(
            o.init.is_err(),
            "msg2 byte {i} flipped, initiator succeeded"
        );
    }
}

// ---------------------------------------------------------------------------------------------------------
// Initiator against a raw responder
// ---------------------------------------------------------------------------------------------------------

#[test]
fn msg2_with_a_bad_magic_is_protocol_without_reading_the_type() {
    let (mut peer, h, _) = spawn_init(Cfg::new(), Duration::from_secs(5));
    read_n(&mut peer, MSG1_LEN);
    // Four wrong bytes only: reading on for a type would block until the timeout and give `Io`.
    peer.write_all(b"NRB1").unwrap();
    assert_eq!(err_of(&h.join().unwrap()), HandshakeError::Protocol);
}

#[test]
fn offer_zero_allows_only_type_one() {
    for ty in [0x02u8, 0x03, 0x00, 0x04, 0xff] {
        let (mut peer, h, send) = spawn_init(Cfg::new(), Duration::from_secs(5));
        read_n(&mut peer, MSG1_LEN);
        peer.write_all(MAGIC).unwrap();
        peer.write_all(&[ty]).unwrap();
        let f = fail(&h.join().unwrap());
        assert_eq!(f.error, HandshakeError::Protocol, "type {ty:#04x}");
        assert!(!f.tags_verified);
        assert_eq!(events(&send), ["refund"]);
    }
}

#[test]
fn adb_kind_other_than_the_requested_one_is_protocol() {
    let (mut peer, h, _) = spawn_init(Cfg::new(), Duration::from_secs(5)); // asks for Message
    let msg1 = read_n(&mut peer, MSG1_LEN);
    let (msg2, _) = raw_msg2(&msg1, 1, ad(Kind::Mirror as u8, B), 1, ends());
    peer.write_all(&msg2).unwrap();
    assert_eq!(err_of(&h.join().unwrap()), HandshakeError::Protocol);
}

#[test]
fn a_failed_ta_write_after_a_valid_tb_is_io_with_verified_tags_and_refunds() {
    let mut c = Cfg::new();
    c.write_budget_i = Some(MSG1_LEN); // msg1 goes out whole, the Ta write gets BrokenPipe
    let o = run(c);
    let f = fail(&o.init);
    assert_eq!(f.error, HandshakeError::Io(io::ErrorKind::BrokenPipe));
    assert!(f.tags_verified && !f.ticketed);
    assert_eq!(o.send, ["refund"]);
    assert_eq!(err_of(&o.resp), HandshakeError::Abandoned);
    assert_eq!(o.gate, ["begin(false)", "started", "spend"]);
}

#[test]
fn a_short_msg2_is_an_io_error_and_refunds() {
    let (mut peer, h, send) = spawn_init(Cfg::new(), Duration::from_secs(5));
    let msg1 = read_n(&mut peer, MSG1_LEN);
    let (msg2, _) = raw_msg2(&msg1, 1, ad(1, B), 1, ends());
    peer.write_all(&msg2[..60]).unwrap();
    drop(peer);
    assert!(matches!(
        err_of(&h.join().unwrap()),
        HandshakeError::Io(io::ErrorKind::UnexpectedEof)
    ));
    assert_eq!(events(&send), ["refund"]);
}

#[test]
fn a_forged_msg2_echoing_the_initiators_own_instance_is_bad_tag() {
    let (mut peer, h, send) = spawn_init(Cfg::new(), Duration::from_secs(5));
    let msg1 = read_n(&mut peer, MSG1_LEN);
    // ADb carries the initiator's own instance, but Tb is not a valid tag: the instance is never looked at
    // before the tag, so this must be `BadTag`, not `SelfPeer`.
    let (mut msg2, _) = raw_msg2(&msg1, 1, ad(1, A), 1, ends());
    let last = msg2.len() - 1;
    msg2[last] ^= 1;
    peer.write_all(&msg2).unwrap();
    let f = fail(&h.join().unwrap());
    assert_eq!(f.error, HandshakeError::BadTag);
    assert!(!f.tags_verified);
    assert_eq!(events(&send), ["spend"]);
    assert!(drain(&mut peer).is_empty(), "no Ta before a valid Tb");
}

#[test]
fn an_invalid_yb_is_protocol_and_no_ta_follows() {
    for (name, yb) in [("identity", [0u8; 32]), ("non-canonical", [0xff; 32])] {
        let (mut peer, h, send) = spawn_init(Cfg::new(), Duration::from_secs(5));
        let msg1 = read_n(&mut peer, MSG1_LEN);
        let (mut msg2, _) = raw_msg2(&msg1, 1, ad(1, B), 1, ends());
        msg2[22..54].copy_from_slice(&yb);
        peer.write_all(&msg2).unwrap();
        let f = fail(&h.join().unwrap());
        assert_eq!(f.error, HandshakeError::Protocol, "{name}");
        assert!(!f.tags_verified, "{name}");
        assert_eq!(events(&send), ["refund"], "{name}");
        assert!(drain(&mut peer).is_empty(), "{name}: nothing after msg1");
    }
}

#[test]
fn the_session_carries_the_epoch_read_at_the_start() {
    // A policy whose epoch changes on every call: reading it again later would show.
    struct Ticking(std::sync::atomic::AtomicU64);
    impl TicketPolicy for Ticking {
        fn epoch(&self) -> u64 {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        }
        fn ticket_for_offer(&self, _: &[u8; 16], _: &InstanceId) -> Option<(TicketCopy, u64)> {
            None
        }
        fn accept_offer(&self, _: &[u8; 16], _: u64, _: u64) -> bool {
            false
        }
        fn mark_used(&self, _: &[u8; 16], _: u64) {}
    }
    let (mut a, mut b) = pipe();
    let c = Cfg::new();
    let ti = thread::spawn(move || {
        let plan = OfferPlan::Bare(Box::new(FakeSend {
            log: log(),
            spent: false,
        }));
        let p = Ticking(100.into());
        let r = initiate(&mut a, c.ends_i, &key(1), CI_LAN, c.kind, A, None, plan, &p);
        (r, a)
    });
    let mut g = FakeGate {
        log: log(),
        refuse: false,
    };
    let p = Ticking(200.into());
    let sr = respond(&mut b, c.ends_r, &key(1), CI_LAN, c.accept, B, &p, &mut g);
    let (si, _a) = ti.join().unwrap();
    assert_eq!(si.expect("initiator").epoch, 100);
    assert_eq!(sr.expect("responder").epoch, 200);
}

#[test]
fn a_valid_peer_that_is_this_instance_gets_ta_then_self_peer() {
    let mut c = Cfg::new();
    c.own_r = A;
    let o = run(c);
    let (fi, fr) = (fail(&o.init), fail(&o.resp));
    assert_eq!(fi.error, HandshakeError::SelfPeer);
    assert!(fi.tags_verified);
    // The responder only got to its instance check because it received a valid Ta.
    assert_eq!(fr.error, HandshakeError::SelfPeer);
    assert!(fr.tags_verified);
    assert_eq!(o.gate, ["begin(false)", "started", "succeed"]);
    assert_eq!(o.send, ["refund"]);
}

#[test]
fn an_unexpected_peer_is_wrong_peer_after_ta() {
    let mut c = Cfg::new();
    c.expect = Some([0xCC; 16]);
    let o = run(c);
    let f = fail(&o.init);
    assert_eq!(f.error, HandshakeError::WrongPeer);
    assert!(f.tags_verified);
    // The responder saw a valid Ta and finished normally.
    assert!(o.resp.is_ok());
    assert_eq!(o.send, ["refund"]);

    let mut c = Cfg::new();
    c.expect = Some(B);
    assert!(run(c).init.is_ok());
}

#[test]
fn a_ticketed_plan_is_protocol_until_the_ticket_path_exists() {
    let (mut a, mut peer) = pipe();
    let plan = OfferPlan::Ticketed {
        ticket: TicketCopy {
            id: [1; 16],
            secret: Zeroizing::new([2; 32]),
            peer: B,
        },
        counter: 1,
    };
    let c = Cfg::new();
    let r = initiate(
        &mut a,
        c.ends_i,
        &key(1),
        CI_LAN,
        c.kind,
        A,
        None,
        plan,
        &FakePolicy,
    );
    let f = fail(&r);
    assert_eq!(f.error, HandshakeError::Protocol);
    assert!(f.ticketed);
    drop(a);
    assert!(drain(&mut peer).is_empty(), "nothing is written");
}

// ---------------------------------------------------------------------------------------------------------
// Responder against a raw initiator
// ---------------------------------------------------------------------------------------------------------

#[test]
fn msg1_that_breaks_a_rule_is_protocol_with_no_gate_call_and_nothing_written() {
    let (good, _) = raw_msg1(1, 1, A, 0);
    let mut cases: Vec<(&str, Vec<u8>)> = Vec::new();
    let mut m = good.clone();
    m[..4].copy_from_slice(b"NRB1");
    cases.push(("magic", m));
    let mut m = good.clone();
    m[20] = 0x10;
    cases.push(("AD length", m));
    for k in [0u8, 3, 0xff] {
        let mut m = good.clone();
        m[21] = k;
        cases.push(("unknown kind", m));
    }
    for o in [2u8, 0xff] {
        let mut m = good.clone();
        m[70] = o;
        cases.push(("offer", m));
    }
    // Offer 1 needs the ticket path (Task 8): until then it is refused as a protocol error.
    let mut m = good.clone();
    m[70] = 1;
    cases.push(("offer without the ticket path", m));
    let mut m = good.clone();
    m[38..70].fill(0); // the identity point
    cases.push(("identity Ya", m));
    let mut m = good.clone();
    m[38..70].fill(0xff); // not a canonical encoding
    cases.push(("non-canonical Ya", m));
    for (name, msg) in cases {
        let mut r = spawn_resp(Cfg::new(), |_| {});
        r.peer.write_all(&msg).unwrap();
        let f = fail(&r.h.join().unwrap());
        assert_eq!(f.error, HandshakeError::Protocol, "{name}");
        // A bad magic is refused after four bytes, before the rest is read; everything else after msg1.
        let stage = if name == "magic" {
            Stage::PartialMsg1
        } else {
            Stage::AfterMsg1
        };
        assert_eq!(f.stage, stage, "{name}");
        assert!(events(&r.gate).is_empty(), "{name}: gate untouched");
        assert!(drain(&mut r.peer).is_empty(), "{name}: nothing written");
    }
}

#[test]
fn a_kind_the_host_does_not_accept_is_protocol() {
    let mut c = Cfg::new();
    c.accept = &[Kind::Message];
    let mut r = spawn_resp(c, |_| {});
    let (m, _) = raw_msg1(1, Kind::Mirror as u8, A, 0);
    r.peer.write_all(&m).unwrap();
    assert_eq!(err_of(&r.h.join().unwrap()), HandshakeError::Protocol);
    assert!(events(&r.gate).is_empty());
}

#[test]
fn the_stage_says_how_far_msg1_got() {
    let (good, _) = raw_msg1(1, 1, A, 0);
    // (bytes sent before the peer closes, expected stage)
    for (n, stage) in [
        (0, Stage::BeforeMsg1Byte),
        (1, Stage::PartialMsg1),
        (10, Stage::PartialMsg1),
        (MSG1_LEN - 1, Stage::PartialMsg1),
    ] {
        let mut r = spawn_resp(Cfg::new(), |_| {});
        r.peer.write_all(&good[..n]).unwrap();
        drop(r.peer);
        let f = fail(&r.h.join().unwrap());
        assert_eq!(f.stage, stage, "{n} bytes");
        assert!(matches!(f.error, HandshakeError::Io(_)), "{n} bytes");
        assert!(events(&r.gate).is_empty());
    }
    // A full msg1 and then silence: the stage is AfterMsg1.
    let mut r = spawn_resp(Cfg::new(), |_| {});
    r.peer.write_all(&good).unwrap();
    read_n(&mut r.peer, 86);
    drop(r.peer);
    let f = fail(&r.h.join().unwrap());
    assert_eq!(
        (f.error, f.stage),
        (HandshakeError::Abandoned, Stage::AfterMsg1)
    );
}

#[test]
fn a_silent_peer_times_out_before_the_first_byte() {
    let r = spawn_resp(Cfg::new(), |b| b.timeout = Duration::from_millis(50));
    let f = fail(&r.h.join().unwrap());
    assert_eq!(f.stage, Stage::BeforeMsg1Byte);
    assert_eq!(f.error, HandshakeError::Io(io::ErrorKind::TimedOut));
    drop(r.peer);
}

#[test]
fn gate_refusal_writes_nothing_and_is_refused() {
    let mut c = Cfg::new();
    c.refuse = true;
    let mut r = spawn_resp(c, |_| {});
    let (m, _) = raw_msg1(1, 1, A, 0);
    r.peer.write_all(&m).unwrap();
    let f = fail(&r.h.join().unwrap());
    assert_eq!(f.error, HandshakeError::Refused);
    assert!(!f.ticketed && !f.tags_verified);
    assert_eq!(f.stage, Stage::AfterMsg1);
    assert_eq!(events(&r.gate), ["begin-refused"]);
    assert!(drain(&mut r.peer).is_empty(), "nothing written");
}

#[test]
fn eof_after_msg2_is_abandoned_and_spends_the_lease() {
    let mut r = spawn_resp(Cfg::new(), |_| {});
    let (m, _) = raw_msg1(1, 1, A, 0);
    r.peer.write_all(&m).unwrap();
    read_n(&mut r.peer, 86);
    drop(r.peer);
    assert_eq!(err_of(&r.h.join().unwrap()), HandshakeError::Abandoned);
    assert_eq!(events(&r.gate), ["begin(false)", "started", "spend"]);
}

#[test]
fn a_timeout_waiting_for_ta_is_abandoned_and_spends_the_lease() {
    let mut r = spawn_resp(Cfg::new(), |b| b.timeout = Duration::from_millis(100));
    let (m, _) = raw_msg1(1, 1, A, 0);
    r.peer.write_all(&m).unwrap();
    read_n(&mut r.peer, 86);
    // The peer stays connected and sends nothing.
    assert_eq!(err_of(&r.h.join().unwrap()), HandshakeError::Abandoned);
    assert_eq!(events(&r.gate), ["begin(false)", "started", "spend"]);
}

#[test]
fn a_partial_or_empty_msg2_write_is_abandoned_and_spends_the_lease() {
    for budget in [0usize, 40] {
        let r = spawn_resp(Cfg::new(), move |b| b.write_budget = Some(budget));
        let (m, _) = raw_msg1(1, 1, A, 0);
        let mut peer = r.peer;
        peer.write_all(&m).unwrap();
        assert_eq!(err_of(&r.h.join().unwrap()), HandshakeError::Abandoned);
        assert_eq!(
            events(&r.gate),
            ["begin(false)", "started", "spend"],
            "{budget} bytes allowed"
        );
        assert_eq!(drain(&mut peer).len(), budget);
    }
}

#[test]
fn a_wrong_ta_is_bad_tag_and_nothing_follows_msg2() {
    let mut r = spawn_resp(Cfg::new(), |_| {});
    let (m, _) = raw_msg1(1, 1, A, 0);
    r.peer.write_all(&m).unwrap();
    read_n(&mut r.peer, 86);
    r.peer.write_all(&[0x42; 32]).unwrap();
    let f = fail(&r.h.join().unwrap());
    assert_eq!(f.error, HandshakeError::BadTag);
    assert!(!f.tags_verified && !f.ticketed);
    assert_eq!(events(&r.gate), ["begin(false)", "started", "spend"]);
    assert!(
        drain(&mut r.peer).is_empty(),
        "no encrypted frame after a bad Ta"
    );
}

#[test]
fn a_valid_ta_succeeds_refunds_and_still_writes_no_frame() {
    let mut r = spawn_resp(Cfg::new(), |_| {});
    let (m1, st) = raw_msg1(1, 1, A, 0);
    r.peer.write_all(&m1).unwrap();
    let m2 = read_n(&mut r.peer, 86);
    r.peer.write_all(&raw_ta(st, &m1, &m2, ends())).unwrap();
    let s = r.h.join().unwrap().expect("session");
    assert_eq!((s.peer_instance, s.epoch), (A, EPOCH));
    assert_eq!(events(&r.gate), ["begin(false)", "started", "succeed"]);
    // The responder's stream is gone with its thread: whatever it wrote after msg2 would still be buffered.
    assert!(
        drain(&mut r.peer).is_empty(),
        "no frame before the caller writes one"
    );
}

#[test]
fn a_garbled_instance_in_msg1_does_not_matter_before_the_tag() {
    // The responder looks at ADa's instance only after a valid Ta: a peer claiming to be the responder
    // itself still gets msg2, and only a valid Ta turns that into `SelfPeer`.
    let mut r = spawn_resp(Cfg::new(), |_| {});
    let (m, _) = raw_msg1(1, 1, B, 0); // the responder's own instance
    r.peer.write_all(&m).unwrap();
    read_n(&mut r.peer, 86);
    r.peer.write_all(&[0; 32]).unwrap();
    assert_eq!(err_of(&r.h.join().unwrap()), HandshakeError::BadTag);
}
