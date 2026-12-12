//! Ticket-path handshake tests (#357 Task 8): the offer in msg1, the type 0x02 answer with its ack proof and
//! the type 0x03 refusal, over the shared in-memory pipe. A fake `TicketPolicy` holds tickets and replay
//! windows behind a mutex. No sockets, no sleeps.

use super::test_support::*;
use super::*;
use crate::cpace::{CI_LAN, Initiator as CpInit, Responder as CpResp};
use crate::ticket::{OFFER_EXT_LEN, OfferExt, ReplayWindow, ack_proof, offer_proof};
use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use std::thread;

const TID: [u8; 16] = [0x77; 16];
const SECRET: [u8; 32] = [0x33; 32];
const MSG1_OFFER_LEN: usize = MSG1_LEN + OFFER_EXT_LEN;
/// Layout of a type 0x02 msg2: magic, type, ADb, Yb, ack proof, Tb.
const MSG2_LEN: usize = 118;

// ---------------------------------------------------------------------------------------------------------
// Fake policy: tickets, windows, "used" marks, and the calls it saw
// ---------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct TState {
    held: HashMap<[u8; 16], ([u8; 32], InstanceId)>,
    windows: HashMap<[u8; 16], ReplayWindow>,
    used: Vec<[u8; 16]>,
}

struct FakeTickets {
    log: Log,
    st: Mutex<TState>,
}

impl FakeTickets {
    fn empty(log: Log) -> Arc<Self> {
        Arc::new(Self {
            log,
            st: Mutex::new(TState::default()),
        })
    }
    fn holding(log: Log, peer: InstanceId) -> Arc<Self> {
        let p = Self::empty(log);
        p.st.lock().unwrap().held.insert(TID, (SECRET, peer));
        p
    }
    /// Counters the window has already taken (a replay or an old number to be refused later).
    fn seed(&self, nums: &[u64]) {
        let mut st = self.st.lock().unwrap();
        let w = st.windows.entry(TID).or_default();
        for n in nums {
            assert!(w.accept(*n));
        }
    }
    fn window(&self) -> String {
        // A window that was never touched equals a fresh one.
        format!(
            "{:?}",
            self.st
                .lock()
                .unwrap()
                .windows
                .get(&TID)
                .cloned()
                .unwrap_or_default()
        )
    }
    fn would_accept(&self, n: u64) -> bool {
        let st = self.st.lock().unwrap();
        st.windows.get(&TID).is_none_or(|w| w.check(n))
    }
    fn used(&self) -> Vec<[u8; 16]> {
        self.st.lock().unwrap().used.clone()
    }
    fn still_held(&self) -> bool {
        self.st.lock().unwrap().held.contains_key(&TID)
    }
}

impl TicketPolicy for FakeTickets {
    fn epoch(&self) -> u64 {
        EPOCH
    }
    fn ticket_for_offer(&self, id: &[u8; 16], peer: &InstanceId) -> Option<(TicketCopy, u64)> {
        let st = self.st.lock().unwrap();
        let (secret, owner) = st.held.get(id)?;
        (owner == peer).then(|| {
            let copy = TicketCopy {
                id: *id,
                secret: Zeroizing::new(*secret),
                peer: *peer,
            };
            (copy, EPOCH)
        })
    }
    fn accept_offer(&self, id: &[u8; 16], epoch: u64, counter: u64) -> bool {
        self.log.lock().unwrap().push("accept_offer".into());
        let mut st = self.st.lock().unwrap();
        if epoch != EPOCH || !st.held.contains_key(id) {
            return false;
        }
        let ok = st.windows.entry(*id).or_default().accept(counter);
        if ok {
            st.used.push(*id);
        }
        ok
    }
    fn mark_used(&self, id: &[u8; 16], epoch: u64) {
        assert_eq!(epoch, EPOCH);
        self.log.lock().unwrap().push("mark_used".into());
        self.st.lock().unwrap().used.push(*id);
    }
}

/// The initiator's policy (a ticket for B), the responder's (a ticket for A) and the responder's event log,
/// shared with the gate so the order of policy and gate calls is visible.
fn setup() -> (Arc<FakeTickets>, Arc<FakeTickets>, Log) {
    let glog = log();
    (
        FakeTickets::holding(log(), B),
        FakeTickets::holding(glog.clone(), A),
        glog,
    )
}

// ---------------------------------------------------------------------------------------------------------
// Runners
// ---------------------------------------------------------------------------------------------------------

struct TOut {
    init: Outcome,
    resp: Outcome,
    a: Option<End>,
    b: Option<End>,
}

fn plan(c: &Cfg, secret: [u8; 32], counter: u64) -> OfferPlan {
    OfferPlan::Ticketed {
        ticket: TicketCopy {
            id: TID,
            secret: Zeroizing::new(secret),
            peer: c.own_r,
        },
        counter,
    }
}

/// A real initiator offering `secret` with `counter` against a real responder.
fn run_ticket(
    c: Cfg,
    secret: [u8; 32],
    counter: u64,
    pol_i: &Arc<FakeTickets>,
    pol_r: &Arc<FakeTickets>,
    glog: &Log,
) -> TOut {
    let (mut a, mut b) = pipe();
    b.flip_read = c.flip_r_read;
    a.flip_read = c.flip_i_read;
    a.write_budget = c.write_budget_i;
    let (pi, pr, gl) = (pol_i.clone(), pol_r.clone(), glog.clone());
    let ti = thread::spawn(move || {
        let r = initiate(
            &mut a,
            c.ends_i,
            &key(c.pass_i),
            CI_LAN,
            c.kind,
            c.own_i,
            c.expect,
            plan(&c, secret, counter),
            &*pi,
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
            &*pr,
            &mut g,
        );
        (r.is_ok().then_some(b), r)
    });
    let (a, init) = ti.join().unwrap();
    let (b, resp) = tr.join().unwrap();
    TOut { init, resp, a, b }
}

/// A real initiator against a raw peer; the initiator's stream closes when it returns.
fn spawn_init_t(
    c: Cfg,
    pol: &Arc<FakeTickets>,
    counter: u64,
) -> (End, thread::JoinHandle<Outcome>) {
    let (mut a, peer) = pipe();
    let pol = pol.clone();
    let h = thread::spawn(move || {
        initiate(
            &mut a,
            c.ends_i,
            &key(c.pass_i),
            CI_LAN,
            c.kind,
            c.own_i,
            c.expect,
            plan(&c, SECRET, counter),
            &*pol,
        )
    });
    (peer, h)
}

/// A real responder against a raw peer.
fn spawn_resp_t(pol: &Arc<FakeTickets>, glog: &Log) -> RawResp {
    let (peer, mut b) = pipe();
    let (pol, gl) = (pol.clone(), glog.clone());
    let c = Cfg::new();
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
            &*pol,
            &mut g,
        )
    });
    RawResp {
        peer,
        h,
        gate: glog.clone(),
    }
}

// ---------------------------------------------------------------------------------------------------------
// Raw wire builders
// ---------------------------------------------------------------------------------------------------------

/// A valid msg1 with an offer (127 bytes) and the initiator's CPace state.
fn raw_offer(secret: &[u8; 32], counter: u64) -> (Vec<u8>, CpInit) {
    let (mut m, st) = raw_msg1(1, 1, A, 1);
    let proof = offer_proof(secret, CI_LAN, counter, &SID, &m[21..38], &m[38..70]);
    let ext = OfferExt {
        ticket_id: TID,
        counter,
        proof,
    };
    m.extend_from_slice(&ext.encode());
    assert_eq!(m.len(), MSG1_OFFER_LEN);
    (m, st)
}

/// What a responder holding `secret` answers to `msg1`: a type 0x02 msg2 with a valid ack proof and Tb.
fn raw_ticket_msg2(msg1: &[u8], secret: &[u8; 32], ad_b: [u8; AD_LEN]) -> (Vec<u8>, Keys) {
    let sid: [u8; 16] = msg1[4..20].try_into().unwrap();
    let (ad_a, ya, ext) = (&msg1[21..38], &msg1[38..70], &msg1[71..MSG1_OFFER_LEN]);
    let (yb, isk) = CpResp::respond(ya, key(1).as_bytes(), CI_LAN, &sid, ad_a, &ad_b).unwrap();
    let keys = derive_keys(&isk);
    let ack = ack_proof(secret, CI_LAN, ext, &sid, ad_a, ya, &ad_b, &yb);
    let tb = tag_r(
        &keys.kc_r,
        &Transcript {
            offer: 1,
            msg2_type: 2,
            ends: ends(),
            ya,
            ad_a,
            yb: &yb,
            ad_b: &ad_b,
            offer_ext: ext,
            ack_proof: &ack,
        },
    );
    let mut m = Vec::new();
    m.extend_from_slice(MAGIC);
    m.push(2);
    m.extend_from_slice(&ad_b);
    m.extend_from_slice(&yb);
    m.extend_from_slice(&ack);
    m.extend_from_slice(&tb);
    assert_eq!(m.len(), MSG2_LEN);
    (m, keys)
}

/// The initiator's Ta for an offer / type 0x02 pair.
fn raw_ticket_ta(st: CpInit, msg1: &[u8], msg2: &[u8]) -> [u8; 32] {
    let (yb, ad_b) = (&msg2[22..54], &msg2[5..22]);
    let keys = derive_keys(&st.finish(yb, ad_b).unwrap());
    tag_i(
        &keys.kc_i,
        &Transcript {
            offer: 1,
            msg2_type: 2,
            ends: ends(),
            ya: &msg1[38..70],
            ad_a: &msg1[21..38],
            yb,
            ad_b,
            offer_ext: &msg1[71..MSG1_OFFER_LEN],
            ack_proof: &msg2[54..86],
        },
    )
}

fn refusal() -> Vec<u8> {
    [&MAGIC[..], &[0x03]].concat()
}

// ---------------------------------------------------------------------------------------------------------
// Responder: accepting an offer
// ---------------------------------------------------------------------------------------------------------

#[test]
fn a_valid_offer_pairs_ticketed_sessions_and_marks_the_ticket_on_both_sides() {
    for kind in [Kind::Message, Kind::Mirror] {
        let (pol_i, pol_r, glog) = setup();
        let mut c = Cfg::new();
        c.kind = kind;
        let mut o = run_ticket(c, SECRET, 1, &pol_i, &pol_r, &glog);
        let (mut si, mut sr) = (o.init.ok().unwrap(), o.resp.ok().unwrap());
        let (mut a, mut b) = (o.a.take().unwrap(), o.b.take().unwrap());
        si.send.write(&mut a, b"to responder").unwrap();
        assert_eq!(sr.recv.read(&mut b).unwrap(), b"to responder");
        sr.send.write(&mut b, b"to initiator").unwrap();
        assert_eq!(si.recv.read(&mut a).unwrap(), b"to initiator");
        assert!(si.ticketed && sr.ticketed);
        assert_eq!((si.peer_instance, sr.peer_instance), (B, A));
        // The responder checked the offer before it took a slot (no budget hold) and before msg2.
        assert_eq!(
            events(&glog),
            ["accept_offer", "begin(true)", "started", "succeed"]
        );
        assert_eq!((pol_i.used(), pol_r.used()), (vec![TID], vec![TID]));
        assert_eq!(events(&pol_i.log), ["mark_used"]);
        // A ticketed mirror connection still derives a fresh ticket of its own.
        match kind {
            Kind::Message => assert!(si.ticket.is_none() && sr.ticket.is_none()),
            Kind::Mirror => assert_ne!(si.ticket.unwrap().id, TID),
        }
    }
}

#[test]
fn the_msg2_for_an_offer_is_type_two_with_the_ack_proof_the_ticket_holder_computes() {
    let (_, pol_r, glog) = setup();
    let mut r = spawn_resp_t(&pol_r, &glog);
    let (m1, st) = raw_offer(&SECRET, 1);
    r.peer.write_all(&m1).unwrap();
    let m2 = read_n(&mut r.peer, MSG2_LEN);
    assert_eq!((&m2[..4], m2[4]), (&MAGIC[..], 0x02));
    let ack = ack_proof(
        &SECRET,
        CI_LAN,
        &m1[71..],
        &SID,
        &m1[21..38],
        &m1[38..70],
        &m2[5..22],
        &m2[22..54],
    );
    assert_eq!(&m2[54..86], &ack[..]);
    r.peer.write_all(&raw_ticket_ta(st, &m1, &m2)).unwrap();
    let s = r.h.join().unwrap().expect("session");
    assert!(s.ticketed);
    assert_eq!(pol_r.used(), [TID]);
}

#[test]
fn a_failure_after_an_accepted_offer_is_ticketed_and_the_used_mark_stays() {
    // A wrong Ta.
    let (_, pol_r, glog) = setup();
    let mut r = spawn_resp_t(&pol_r, &glog);
    let (m1, _) = raw_offer(&SECRET, 1);
    r.peer.write_all(&m1).unwrap();
    read_n(&mut r.peer, MSG2_LEN);
    r.peer.write_all(&[0u8; 32]).unwrap();
    let f = fail(&r.h.join().unwrap());
    assert_eq!((f.error, f.ticketed), (HandshakeError::BadTag, true));
    assert_eq!(
        events(&glog),
        ["accept_offer", "begin(true)", "started", "spend"]
    );
    assert_eq!(pol_r.used(), [TID], "the proof was valid, whatever follows");
    // EOF after msg2.
    let (_, pol_r, glog) = setup();
    let mut r = spawn_resp_t(&pol_r, &glog);
    r.peer.write_all(&m1).unwrap();
    read_n(&mut r.peer, MSG2_LEN);
    drop(r.peer);
    let f = fail(&r.h.join().unwrap());
    assert_eq!((f.error, f.ticketed), (HandshakeError::Abandoned, true));
    assert_eq!(pol_r.used(), [TID]);
}

#[test]
fn a_gate_refusal_after_an_accepted_offer_writes_nothing() {
    let (_, pol_r, glog) = setup();
    let (peer, mut b) = pipe();
    let (m1, _) = raw_offer(&SECRET, 1);
    let mut peer = peer;
    peer.write_all(&m1).unwrap();
    let mut g = FakeGate {
        log: glog.clone(),
        refuse: true,
    };
    let c = Cfg::new();
    let r = respond(
        &mut b,
        c.ends_r,
        &key(1),
        CI_LAN,
        c.accept,
        B,
        &*pol_r,
        &mut g,
    );
    let f = fail(&r);
    assert_eq!((f.error, f.ticketed), (HandshakeError::Refused, true));
    assert_eq!(events(&glog), ["accept_offer", "begin-refused"]);
    drop(b);
    assert!(drain(&mut peer).is_empty());
}

// ---------------------------------------------------------------------------------------------------------
// Responder: refusing an offer (type 0x03)
// ---------------------------------------------------------------------------------------------------------

/// Sends `msg1` to a responder over `pol` and checks the refusal: exactly the 5 bytes, then a close, no
/// gate call, a `Rejected` / ticketed failure.
fn assert_refused(pol: &Arc<FakeTickets>, msg1: &[u8], what: &str) {
    let glog = log();
    let mut r = spawn_resp_t(pol, &glog);
    r.peer.write_all(msg1).unwrap();
    assert_eq!(read_n(&mut r.peer, 5), refusal(), "{what}");
    let f = fail(&r.h.join().unwrap());
    assert_eq!(f.error, HandshakeError::Rejected, "{what}");
    assert!(f.ticketed && !f.tags_verified, "{what}");
    assert!(drain(&mut r.peer).is_empty(), "{what}: closed, no Yb / Tb");
    assert!(
        !events(&glog).iter().any(|e| e.starts_with("begin")),
        "{what}: no gate call"
    );
}

#[test]
fn a_refused_offer_is_a_five_byte_type_three_and_changes_nothing() {
    let wire = |secret: &[u8; 32], n: u64| raw_offer(secret, n).0;
    // (what, policy, msg1)
    let mut cases: Vec<(&str, Arc<FakeTickets>, Vec<u8>)> = vec![
        ("unknown id", FakeTickets::empty(log()), wire(&SECRET, 1)),
        (
            "another instance",
            FakeTickets::holding(log(), [0xC3; 16]),
            wire(&SECRET, 1),
        ),
        (
            "tampered proof",
            FakeTickets::holding(log(), A),
            wire(&[0x34; 32], 1),
        ),
        (
            "counter 0",
            FakeTickets::holding(log(), A),
            wire(&SECRET, 0),
        ),
    ];
    let replayed = FakeTickets::holding(log(), A);
    replayed.seed(&[5]);
    cases.push(("replayed counter", replayed, wire(&SECRET, 5)));
    let old = FakeTickets::holding(log(), A);
    old.seed(&[1, 70]);
    cases.push(("old counter after a 64+ jump", old, wire(&SECRET, 5)));
    for (what, pol, msg1) in cases {
        let (held, window) = (pol.still_held(), pol.window());
        assert_refused(&pol, &msg1, what);
        assert_eq!((pol.still_held(), pol.window()), (held, window), "{what}");
        assert!(pol.used().is_empty(), "{what}: no used mark");
    }
}

#[test]
fn a_tampered_proof_does_not_move_the_window_and_never_reaches_accept_offer() {
    let pol = FakeTickets::holding(log(), A);
    let before = pol.window();
    assert_refused(&pol, &raw_offer(&[0x34; 32], 1_000).0, "wrong secret");
    assert_eq!(pol.window(), before);
    assert!(pol.would_accept(1_000) && pol.would_accept(1));
    assert!(events(&pol.log).is_empty(), "the lock was never taken");
}

#[test]
fn every_byte_of_the_offer_extension_changed_on_the_wire_is_a_refusal_not_a_bad_tag() {
    let (good, _) = raw_offer(&SECRET, 3);
    for i in 71..MSG1_OFFER_LEN {
        let pol = FakeTickets::holding(log(), A);
        let mut m = good.clone();
        m[i] ^= 1;
        assert_refused(&pol, &m, &format!("byte {i}"));
        assert!(
            pol.would_accept(3),
            "byte {i}: the real counter is still free"
        );
    }
}

#[test]
fn a_replayed_msg1_on_two_concurrent_connections_gets_exactly_one_type_two() {
    let (m1, _) = raw_offer(&SECRET, 9);
    for round in 0..20 {
        let (_, pol_r, glog) = setup();
        let mut rs = [spawn_resp_t(&pol_r, &glog), spawn_resp_t(&pol_r, &glog)];
        for r in &mut rs {
            r.peer.write_all(&m1).unwrap();
        }
        let mut types: Vec<u8> = rs.iter_mut().map(|r| read_n(&mut r.peer, 5)[4]).collect();
        types.sort_unstable();
        assert_eq!(types, [0x02, 0x03], "round {round}");
        let errs: Vec<_> = rs
            .into_iter()
            .map(|r| {
                drop(r.peer);
                err_of(&r.h.join().unwrap())
            })
            .collect();
        assert!(
            errs.contains(&HandshakeError::Rejected) && errs.contains(&HandshakeError::Abandoned)
        );
        let begins = events(&glog).iter().filter(|e| *e == "begin(true)").count();
        assert_eq!(begins, 1, "round {round}");
        assert_eq!(pol_r.used(), [TID]);
    }
}

#[test]
fn a_short_offer_extension_is_a_partial_msg1() {
    let (m1, _) = raw_offer(&SECRET, 1);
    for n in [MSG1_LEN, MSG1_LEN + 1, MSG1_OFFER_LEN - 1] {
        let (_, pol_r, glog) = setup();
        let mut r = spawn_resp_t(&pol_r, &glog);
        r.peer.write_all(&m1[..n]).unwrap();
        drop(r.peer);
        let f = fail(&r.h.join().unwrap());
        assert!(matches!(f.error, HandshakeError::Io(_)), "{n} bytes");
        assert_eq!(f.stage, Stage::PartialMsg1, "{n} bytes");
        assert!(events(&glog).is_empty() && pol_r.used().is_empty());
    }
}

// ---------------------------------------------------------------------------------------------------------
// Initiator
// ---------------------------------------------------------------------------------------------------------

#[test]
fn the_initiator_offers_its_ticket_in_msg1() {
    let (pol_i, _, _) = setup();
    let (mut peer, h) = spawn_init_t(Cfg::new(), &pol_i, 4);
    let m1 = read_n(&mut peer, MSG1_OFFER_LEN);
    assert_eq!(m1[70], 1, "offer = 1");
    let ext = OfferExt::decode(m1[71..].try_into().unwrap());
    assert_eq!((ext.ticket_id, ext.counter), (TID, 4));
    let sid: [u8; 16] = m1[4..20].try_into().unwrap();
    let want = offer_proof(&SECRET, CI_LAN, 4, &sid, &m1[21..38], &m1[38..70]);
    assert_eq!(ext.proof, want);
    drop(peer);
    assert!(h.join().unwrap().is_err());
}

/// Runs an initiator offering `counter` against a raw responder that answers with `answer(msg1)`, then
/// returns the failure, what the initiator wrote after msg1, and its policy.
fn initiator_vs(answer: impl FnOnce(&[u8]) -> Vec<u8>) -> (Outcome, Vec<u8>, Arc<FakeTickets>) {
    let (pol_i, _, _) = setup();
    let (mut peer, h) = spawn_init_t(Cfg::new(), &pol_i, 1);
    let m1 = read_n(&mut peer, MSG1_OFFER_LEN);
    peer.write_all(&answer(&m1)).unwrap();
    let r = h.join().unwrap();
    (r, drain(&mut peer), pol_i)
}

#[test]
fn a_bad_ack_proof_is_protocol_without_checking_tb_and_marks_nothing() {
    // Tb is valid in one case and wrong in the other: neither changes the outcome.
    for bad_tb in [false, true] {
        let (r, sent, pol) = initiator_vs(|m1| {
            let (mut m2, _) = raw_ticket_msg2(m1, &SECRET, ad(1, B));
            m2[54] ^= 1;
            if bad_tb {
                m2[86] ^= 1;
            }
            m2
        });
        let f = fail(&r);
        assert_eq!(f.error, HandshakeError::Protocol, "bad Tb: {bad_tb}");
        assert!(f.ticketed && !f.tags_verified);
        assert!(sent.is_empty(), "no Ta");
        assert!(pol.used().is_empty(), "nothing marked");
    }
    // An ack proof made with another ticket secret is just as bad.
    let (r, sent, pol) = initiator_vs(|m1| raw_ticket_msg2(m1, &[0x34; 32], ad(1, B)).0);
    assert_eq!(err_of(&r), HandshakeError::Protocol);
    assert!(sent.is_empty() && pol.used().is_empty());
}

#[test]
fn a_valid_ack_proof_is_marked_used_before_tb_is_checked() {
    let (r, sent, pol) = initiator_vs(|m1| {
        let (mut m2, _) = raw_ticket_msg2(m1, &SECRET, ad(1, B));
        m2[86] ^= 1;
        m2
    });
    let f = fail(&r);
    assert_eq!(f.error, HandshakeError::BadTag);
    assert!(f.ticketed && !f.tags_verified);
    assert!(sent.is_empty(), "no Ta after a bad Tb");
    assert_eq!(
        pol.used(),
        [TID],
        "the ack proof showed the peer holds the ticket"
    );
}

#[test]
fn type_one_after_an_offer_is_protocol_without_ta() {
    let (r, sent, pol) = initiator_vs(|_| [&MAGIC[..], &[0x01]].concat());
    let f = fail(&r);
    assert_eq!(f.error, HandshakeError::Protocol);
    assert!(f.ticketed && !f.tags_verified);
    assert!(sent.is_empty() && pol.used().is_empty());
}

#[test]
fn other_types_after_an_offer_are_protocol() {
    for ty in [0x00u8, 0x04, 0xff] {
        let (r, sent, _) = initiator_vs(|_| [&MAGIC[..], &[ty]].concat());
        assert_eq!(err_of(&r), HandshakeError::Protocol, "type {ty:#04x}");
        assert!(sent.is_empty());
    }
}

#[test]
fn type_three_is_rejected_and_changes_nothing() {
    let (r, sent, pol) = initiator_vs(|_| refusal());
    let f = fail(&r);
    assert_eq!(f.error, HandshakeError::Rejected);
    assert!(f.ticketed && !f.tags_verified);
    assert!(sent.is_empty());
    assert!(pol.used().is_empty() && pol.still_held() && events(&pol.log).is_empty());
}

#[test]
fn a_ticket_the_responder_does_not_hold_is_rejected_end_to_end() {
    let (pol_i, pol_r, glog) = setup();
    let o = run_ticket(Cfg::new(), [0x34; 32], 1, &pol_i, &pol_r, &glog);
    assert_eq!(err_of(&o.init), HandshakeError::Rejected);
    assert!(fail(&o.init).ticketed);
    assert_eq!(err_of(&o.resp), HandshakeError::Rejected);
    assert!(pol_i.used().is_empty() && pol_r.used().is_empty());
    assert!(pol_i.still_held() && pol_r.still_held());
}

#[test]
fn a_wrong_passcode_with_a_valid_ticket_is_a_ticketed_bad_tag_and_abandoned() {
    let (pol_i, pol_r, glog) = setup();
    let mut c = Cfg::new();
    c.pass_r = 2;
    let o = run_ticket(c, SECRET, 1, &pol_i, &pol_r, &glog);
    let (fi, fr) = (fail(&o.init), fail(&o.resp));
    assert_eq!((fi.error, fi.ticketed), (HandshakeError::BadTag, true));
    assert_eq!((fr.error, fr.ticketed), (HandshakeError::Abandoned, true));
    assert_eq!(
        events(&glog),
        ["accept_offer", "begin(true)", "started", "spend"]
    );
    assert_eq!((pol_i.used(), pol_r.used()), (vec![TID], vec![TID]));
}

#[test]
fn initiator_failures_after_the_tags_report_ticketed() {
    // Self: the address is this instance.
    let (pol_i, pol_r, glog) = setup();
    let mut c = Cfg::new();
    c.own_r = A;
    let o = run_ticket(c, SECRET, 1, &pol_i, &pol_r, &glog);
    let f = fail(&o.init);
    assert_eq!(
        (f.error, f.ticketed, f.tags_verified),
        (HandshakeError::SelfPeer, true, true)
    );
    assert_eq!(err_of(&o.resp), HandshakeError::SelfPeer);
    assert!(fail(&o.resp).ticketed);
    // Wrong peer.
    let (pol_i, pol_r, glog) = setup();
    let mut c = Cfg::new();
    c.expect = Some([0xEE; 16]);
    let o = run_ticket(c, SECRET, 1, &pol_i, &pol_r, &glog);
    let f = fail(&o.init);
    assert_eq!(
        (f.error, f.ticketed, f.tags_verified),
        (HandshakeError::WrongPeer, true, true)
    );
    // Ta cannot be written.
    let (pol_i, pol_r, glog) = setup();
    let mut c = Cfg::new();
    c.write_budget_i = Some(MSG1_OFFER_LEN);
    let o = run_ticket(c, SECRET, 1, &pol_i, &pol_r, &glog);
    let f = fail(&o.init);
    assert_eq!(f.error, HandshakeError::Io(io::ErrorKind::BrokenPipe));
    assert!(f.ticketed && f.tags_verified);
    // A short msg2.
    let (mut peer, h) = spawn_init_t(Cfg::new(), &pol_i, 2);
    read_n(&mut peer, MSG1_OFFER_LEN);
    peer.write_all(&[&MAGIC[..], &[0x02, 1, 2, 3]].concat())
        .unwrap();
    drop(peer);
    let f = fail(&h.join().unwrap());
    assert!(matches!(f.error, HandshakeError::Io(_)) && f.ticketed);
}

// ---------------------------------------------------------------------------------------------------------
// Tampering in transit: no byte of the exchange can change without a failure
// ---------------------------------------------------------------------------------------------------------

#[test]
fn flipping_any_byte_of_msg2_with_an_ack_proof_never_gives_two_sessions() {
    for i in 0..MSG2_LEN {
        let (pol_i, pol_r, glog) = setup();
        let mut c = Cfg::new();
        c.flip_i_read = Some(i);
        let o = run_ticket(c, SECRET, 1, &pol_i, &pol_r, &glog);
        assert!(o.init.is_err() && o.resp.is_err(), "msg2 byte {i}");
        assert!(o.a.is_none() && o.b.is_none());
    }
}

#[test]
fn flipping_any_byte_of_msg1_with_an_offer_never_gives_two_sessions() {
    for i in 0..MSG1_OFFER_LEN {
        let (pol_i, pol_r, glog) = setup();
        let mut c = Cfg::new();
        c.flip_r_read = Some(i);
        let o = run_ticket(c, SECRET, 1, &pol_i, &pol_r, &glog);
        assert!(o.init.is_err() && o.resp.is_err(), "msg1 byte {i}");
        // Whatever was changed, the responder never answered a tampered offer with Yb / Tb.
        assert!(pol_r.would_accept(2), "msg1 byte {i}: window");
    }
}

/// A real responder on its own thread, which also answers how many CPace computations that thread started.
fn spawn_counting_resp(pol: &Arc<FakeTickets>, glog: &Log) -> (End, thread::JoinHandle<usize>) {
    let (peer, mut b) = pipe();
    let (pol, gl) = (pol.clone(), glog.clone());
    let c = Cfg::new();
    let h = thread::spawn(move || {
        let mut g = FakeGate {
            log: gl,
            refuse: c.refuse,
        };
        let _ = respond(
            &mut b,
            c.ends_r,
            &key(c.pass_r),
            CI_LAN,
            c.accept,
            c.own_r,
            &*pol,
            &mut g,
        );
        crate::cpace::responder_computations()
    });
    (peer, h)
}

/// #357 M6: a refused offer costs the responder no CPace computation; an accepted one does.
#[test]
fn a_refused_offer_runs_no_cpace_computation_and_an_accepted_one_runs_one() {
    // The positive control: a good offer gets a msg2 (its magic is read) and the run was done once.
    let glog = log();
    let pol = FakeTickets::holding(log(), A);
    let (mut peer, h) = spawn_counting_resp(&pol, &glog);
    peer.write_all(&raw_offer(&SECRET, 1).0).unwrap();
    assert_eq!(read_n(&mut peer, 4), MAGIC.to_vec(), "msg2 came");
    drop(peer);
    assert_eq!(h.join().unwrap(), 1, "an accepted offer runs CPace once");

    // A garbage proof: the refusal comes, and no computation was started.
    let glog = log();
    let pol = FakeTickets::holding(log(), A);
    let (mut peer, h) = spawn_counting_resp(&pol, &glog);
    peer.write_all(&raw_offer(&[0x34; 32], 1).0).unwrap();
    assert_eq!(read_n(&mut peer, 5), refusal(), "the refusal came");
    assert_eq!(h.join().unwrap(), 0, "no CPace computation for a refusal");
}
