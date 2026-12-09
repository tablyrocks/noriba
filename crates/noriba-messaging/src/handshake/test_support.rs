//! Shared harness of the handshake tests (#357): an in-memory duplex pipe, fakes recording lease events, a
//! scenario runner for two real peers and spawners for a real peer against a hand-written raw one.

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
pub(super) struct ChanState {
    pub(super) buf: VecDeque<u8>,
    /// The writing end is gone: readers see EOF once the buffer is empty.
    pub(super) closed: bool,
    /// The reading end is gone: writers get `BrokenPipe`.
    pub(super) reader_gone: bool,
}

#[derive(Default)]
pub(super) struct Chan {
    pub(super) st: Mutex<ChanState>,
    pub(super) cv: Condvar,
}

pub(super) struct End {
    pub(super) rx: Arc<Chan>,
    pub(super) tx: Arc<Chan>,
    pub(super) timeout: Duration,
    /// Bytes this end may still write; `None` = unlimited. Hitting zero fails the write.
    pub(super) write_budget: Option<usize>,
    /// XOR 1 into the byte at this index of what this end reads (a flipped byte in transit).
    pub(super) flip_read: Option<usize>,
    pub(super) read_pos: usize,
}

pub(super) fn pipe() -> (End, End) {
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

pub(super) type Log = Arc<Mutex<Vec<String>>>;

pub(super) fn log() -> Log {
    Arc::new(Mutex::new(Vec::new()))
}

pub(super) fn events(l: &Log) -> Vec<String> {
    l.lock().unwrap().clone()
}

pub(super) struct FakeSend {
    pub(super) log: Log,
    pub(super) spent: bool,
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

pub(super) struct FakeLease {
    pub(super) log: Log,
    pub(super) started: bool,
    pub(super) done: bool,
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

pub(super) struct FakeGate {
    pub(super) log: Log,
    pub(super) refuse: bool,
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

pub(super) const EPOCH: u64 = 7;

pub(super) struct FakePolicy;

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

pub(super) const A: InstanceId = [0xA1; 16];
pub(super) const B: InstanceId = [0xB2; 16];

pub(super) fn ends() -> Endpoints {
    Endpoints::explicit(
        SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 10), 50000),
        SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 20), 47321),
    )
}

pub(super) fn other_ends() -> Endpoints {
    ends_of([192, 168, 1, 10], 50001, [192, 168, 1, 20], 47321)
}

pub(super) fn ends_of(ip_i: [u8; 4], port_i: u16, ip_r: [u8; 4], port_r: u16) -> Endpoints {
    Endpoints::explicit(
        SocketAddrV4::new(Ipv4Addr::from(ip_i), port_i),
        SocketAddrV4::new(Ipv4Addr::from(ip_r), port_r),
    )
}

pub(super) type Outcome = Result<Session, HandshakeFailure>;

#[derive(Clone, Copy)]
pub(super) struct Cfg {
    pub(super) pass_i: u8,
    pub(super) pass_r: u8,
    pub(super) ends_i: Endpoints,
    pub(super) ends_r: Endpoints,
    pub(super) kind: Kind,
    pub(super) accept: &'static [Kind],
    pub(super) own_i: InstanceId,
    pub(super) own_r: InstanceId,
    pub(super) expect: Option<InstanceId>,
    pub(super) refuse: bool,
    pub(super) flip_r_read: Option<usize>,
    pub(super) flip_i_read: Option<usize>,
    pub(super) write_budget_i: Option<usize>,
}

impl Cfg {
    pub(super) fn new() -> Self {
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

pub(super) struct Out {
    pub(super) init: Outcome,
    pub(super) resp: Outcome,
    /// The two stream ends, kept only when that side succeeded (a failed side closes its stream).
    pub(super) a: Option<End>,
    pub(super) b: Option<End>,
    pub(super) gate: Vec<String>,
    pub(super) send: Vec<String>,
}

pub(super) fn key(n: u8) -> MasterKey {
    MasterKey::from_bytes([n; 32])
}

pub(super) fn run(c: Cfg) -> Out {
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

pub(super) fn fail(r: &Outcome) -> HandshakeFailure {
    match r {
        Err(f) => *f,
        Ok(_) => panic!("expected a failure"),
    }
}

pub(super) fn err_of(r: &Outcome) -> HandshakeError {
    fail(r).error
}

// ---------------------------------------------------------------------------------------------------------
// Raw peers: hand-built msg1 / msg2 / Ta
// ---------------------------------------------------------------------------------------------------------

pub(super) const SID: [u8; 16] = [0x55; 16];

pub(super) fn ad(kind: u8, inst: InstanceId) -> [u8; AD_LEN] {
    let mut v = [0u8; AD_LEN];
    v[0] = kind;
    v[1..].copy_from_slice(&inst);
    v
}

/// A valid bare msg1 and the initiator's CPace state.
pub(super) fn raw_msg1(pass: u8, kind: u8, inst: InstanceId, offer: u8) -> (Vec<u8>, CpInit) {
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
pub(super) fn raw_msg2(
    msg1: &[u8],
    pass: u8,
    ad_b: [u8; AD_LEN],
    ty: u8,
    e: Endpoints,
) -> (Vec<u8>, Keys) {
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
pub(super) fn raw_ta(st: CpInit, msg1: &[u8], msg2: &[u8], e: Endpoints) -> [u8; 32] {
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

pub(super) fn read_n(e: &mut End, n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    io::Read::read_exact(e, &mut v).unwrap();
    v
}

/// Everything still readable until EOF or a timeout; the peer must have been dropped or timed out.
pub(super) fn drain(e: &mut End) -> Vec<u8> {
    let mut v = Vec::new();
    let _ = io::Read::read_to_end(e, &mut v);
    v
}

/// Runs `initiate` (bare plan) against a raw peer; returns the raw end and a handle for the result.
pub(super) fn spawn_init(c: Cfg, timeout: Duration) -> (End, thread::JoinHandle<Outcome>, Log) {
    let send = log();
    let plan = OfferPlan::Bare(Box::new(FakeSend {
        log: send.clone(),
        spent: false,
    }));
    let (peer, h) = spawn_init_with(c, timeout, plan);
    (peer, h, send)
}

/// Runs `initiate` with the given plan (bare or ticketed) against a raw peer.
pub(super) fn spawn_init_with(
    c: Cfg,
    timeout: Duration,
    plan: OfferPlan,
) -> (End, thread::JoinHandle<Outcome>) {
    let (mut a, peer) = pipe();
    a.timeout = timeout;
    let h = thread::spawn(move || {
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
    (peer, h)
}

pub(super) struct RawResp {
    pub(super) peer: End,
    pub(super) h: thread::JoinHandle<Outcome>,
    pub(super) gate: Log,
}

/// Runs `respond` against a raw peer; `tune` adjusts the responder's end (timeout, write budget).
pub(super) fn spawn_resp(c: Cfg, tune: impl FnOnce(&mut End) + Send + 'static) -> RawResp {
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
