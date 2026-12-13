//! Bare-path handshake tests (#357 Task 7): two real peers over an in-memory duplex pipe, plus hand-written
//! raw peers for the malformed-wire cases. No sockets, no sleeps: timeouts are injected through the pipe.

use super::test_support::*;
use super::*;
use crate::cpace::CI_LAN;
use std::io::{self, Write};
use std::thread;
use std::time::Duration;

// ---------------------------------------------------------------------------------------------------------
// Pairing
// ---------------------------------------------------------------------------------------------------------

/// Audit 11: each session's two directions hold different keys, so a frame is never readable by the side
/// that wrote it (a reflected frame fails to decrypt).
#[test]
fn a_frame_reflected_back_to_its_writer_fails_to_decrypt() {
    for kind in [Kind::Message, Kind::Mirror] {
        let mut c = Cfg::new();
        c.kind = kind;
        let o = run(c);
        let (mut si, mut sr) = (o.init.ok().unwrap(), o.resp.ok().unwrap());
        let mut wire = Vec::new();
        si.send.write(&mut wire, b"reflect me").unwrap();
        let err = si.recv.read(&mut io::Cursor::new(wire)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        let mut wire = Vec::new();
        sr.send.write(&mut wire, b"reflect me").unwrap();
        let err = sr.recv.read(&mut io::Cursor::new(wire)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }
}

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
