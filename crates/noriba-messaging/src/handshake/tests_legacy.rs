//! Interop with pre-NRB2 peers and message payloads over a `Session` (#357 Task 9a): a fake legacy server
//! that opens with its 32-byte nonce, a fake legacy client that waits for one, `send_over` / `receive_message`
//! and the `NotSentReason` mappings. Built on the shared in-memory pipe; no sockets, no sleeps beyond a short
//! responder timeout.

use super::test_support::*;
use super::*;
use crate::frame::TAG_LEN;
use crate::net::{NotSentReason, ReceiveError, SendOutcome, receive_message, send_over};
use crate::protocol::{MessagePayload, WIRE_VERSION};
use crate::route::{DialError, RouteError, ScopeRefusal};
use crate::ticket::OFFER_EXT_LEN;
use rand::RngCore;
use std::io::{self, Write};
use std::time::Duration;

// ---------------------------------------------------------------------------------------------------------
// Fake legacy peers (the old HMAC handshake opens with 32 random server-nonce bytes, `net.rs`
// `server_handshake_inner` step 1; the old client waits for them and writes nothing first)
// ---------------------------------------------------------------------------------------------------------

/// 32 random bytes whose first `prefix.len()` bytes are forced; with no prefix the magic is made impossible.
fn legacy_nonce(prefix: &[u8]) -> [u8; 32] {
    let mut n = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut n);
    n[..prefix.len()].copy_from_slice(prefix);
    if prefix.is_empty() && &n[..4] == MAGIC {
        n[0] ^= 1;
    }
    n
}

fn ticketed_plan() -> OfferPlan {
    OfferPlan::Ticketed {
        ticket: TicketCopy {
            id: [9; 16],
            secret: Zeroizing::new([3; 32]),
            peer: B,
        },
        counter: 1,
    }
}

const TIMEOUT: Duration = Duration::from_secs(5);

#[test]
fn a_legacy_server_nonce_first_is_a_protocol_error_never_a_bad_tag_and_spends_no_lease() {
    let (mut peer, h, send) = spawn_init(Cfg::new(), TIMEOUT);
    read_n(&mut peer, MSG1_LEN);
    peer.write_all(&legacy_nonce(&[])).unwrap();
    let f = fail(&h.join().unwrap());
    assert_eq!(f.error, HandshakeError::Protocol);
    assert!(!f.tags_verified);
    assert_eq!(events(&send), ["refund"], "no lease spent");
}

#[test]
fn a_legacy_nonce_that_happens_to_start_with_the_magic_ends_in_io_before_any_tag_is_compared() {
    let (mut peer, h, send) = spawn_init(Cfg::new(), TIMEOUT);
    read_n(&mut peer, MSG1_LEN);
    // The 2^-32 accident: NRB2 and a valid type byte, but the old server writes only 32 bytes and closes.
    peer.write_all(&legacy_nonce(b"NRB2\x01")).unwrap();
    drop(peer);
    let f = fail(&h.join().unwrap());
    assert_eq!(
        f.error,
        HandshakeError::Io(io::ErrorKind::UnexpectedEof),
        "msg2 is cut short, Tb is never compared"
    );
    assert_ne!(f.error, HandshakeError::BadTag);
    assert_eq!(events(&send), ["refund"], "no lease spent");
}

#[test]
fn a_legacy_nonce_that_reads_as_a_refusal_is_rejected_and_the_bare_try_that_follows_counts_nothing()
{
    // The 2^-40 accident: the first five bytes are NRB2 0x03 on a connection that offered a ticket.
    let (mut peer, h) = spawn_init_with(Cfg::new(), TIMEOUT, ticketed_plan());
    read_n(&mut peer, MSG1_LEN + OFFER_EXT_LEN);
    peer.write_all(&legacy_nonce(b"NRB2\x03")).unwrap();
    drop(peer);
    let f = fail(&h.join().unwrap());
    assert_eq!(f.error, HandshakeError::Rejected);
    assert!(f.ticketed, "a ticketed attempt is never counted");
    assert!(!f.tags_verified);

    // Refinement 10: the caller then makes its one bare try on a new connection. The legacy server writes
    // a fresh nonce, which is not NRB2: Protocol, no count, no lease spent, and nothing stops the address.
    let (mut peer, h, send) = spawn_init(Cfg::new(), TIMEOUT);
    read_n(&mut peer, MSG1_LEN);
    peer.write_all(&legacy_nonce(&[])).unwrap();
    let f = fail(&h.join().unwrap());
    assert_eq!(f.error, HandshakeError::Protocol);
    assert_eq!(events(&send), ["refund"], "no lease spent");

    // A bare try that meets NRB2 0x03 again is a protocol violation, not a refusal (a bare offer allows 0x01).
    let (mut peer, h, send) = spawn_init(Cfg::new(), TIMEOUT);
    read_n(&mut peer, MSG1_LEN);
    peer.write_all(&legacy_nonce(b"NRB2\x03")).unwrap();
    let f = fail(&h.join().unwrap());
    assert_eq!(f.error, HandshakeError::Protocol);
    assert_eq!(events(&send), ["refund"], "no lease spent");
}

#[test]
fn a_legacy_client_waiting_for_a_nonce_times_the_responder_out_with_no_lease_spent() {
    let r = spawn_resp(Cfg::new(), |b| b.timeout = Duration::from_millis(200));
    let RawResp { mut peer, h, gate } = r;
    // The old client writes nothing until it has read a nonce, and a new responder writes none.
    let f = fail(&h.join().unwrap());
    assert_eq!(f.error, HandshakeError::Io(io::ErrorKind::TimedOut));
    assert_eq!(f.stage, Stage::BeforeMsg1Byte);
    assert!(!f.tags_verified);
    assert!(events(&gate).is_empty(), "no slot taken, no lease spent");
    assert!(drain(&mut peer).is_empty(), "the responder wrote nothing");
}

// ---------------------------------------------------------------------------------------------------------
// send_over / receive_message
// ---------------------------------------------------------------------------------------------------------

/// An established message session on each side, with the stream ends behind them.
fn pair() -> (Session, End, Session, End) {
    let Out {
        init, resp, a, b, ..
    } = run(Cfg::new());
    (
        init.expect("initiator session"),
        a.expect("initiator stream"),
        resp.expect("responder session"),
        b.expect("responder stream"),
    )
}

fn payload(content: &str) -> MessagePayload {
    let mut p = MessagePayload::new("HOST", Some(UUID.into()), None, content);
    p.sender_role = Some("builder".into());
    p
}

/// A writer that accepts `left` bytes and then fails.
struct FailAfter {
    left: usize,
    wrote: Vec<u8>,
}

impl Write for FailAfter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let n = data.len().min(self.left);
        self.wrote.extend_from_slice(&data[..n]);
        self.left -= n;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn send_over_reports_written_after_the_frame_and_the_receiver_reads_it_back() {
    let (mut si, mut a, mut sr, mut b) = pair();
    let p = payload("ls -la");
    assert_eq!(send_over(&mut si, &mut a, &p), SendOutcome::Written);
    assert_eq!(receive_message(&mut sr, &mut b).ok(), Some(p));
}

#[test]
fn send_over_reports_unknown_when_the_writer_fails_after_the_first_payload_byte() {
    let (mut si, _a, _sr, _b) = pair();
    // 4 length bytes and one ciphertext byte leave; the rest fails.
    let mut w = FailAfter {
        left: 5,
        wrote: Vec::new(),
    };
    assert_eq!(
        send_over(&mut si, &mut w, &payload("x")),
        SendOutcome::Unknown
    );
    assert_eq!(w.wrote.len(), 5);
}

#[test]
fn send_over_reports_unknown_for_any_write_error_because_a_byte_may_have_left() {
    let (mut si, _a, _sr, _b) = pair();
    let mut w = FailAfter {
        left: 0,
        wrote: Vec::new(),
    };
    assert_eq!(
        send_over(&mut si, &mut w, &payload("x")),
        SendOutcome::Unknown
    );
}

/// The content length that makes the JSON plaintext exactly `total` bytes.
fn content_for_plaintext(total: usize) -> String {
    let base = serde_json::to_vec(&payload("")).unwrap().len();
    "a".repeat(total - base)
}

#[test]
fn send_over_refuses_a_payload_over_the_message_frame_cap_before_writing_anything() {
    let (mut si, mut a, mut sr, mut b) = pair();
    let fits = payload(&content_for_plaintext(MAX_MESSAGE_FRAME - TAG_LEN));
    let too_big = payload(&content_for_plaintext(MAX_MESSAGE_FRAME - TAG_LEN + 1));

    let mut sink = Vec::new();
    assert_eq!(
        send_over(&mut si, &mut sink, &too_big),
        SendOutcome::NotSent(NotSentReason::TooLarge)
    );
    assert!(sink.is_empty(), "nothing was written");

    // The refusal spent no nonce and poisoned nothing: the largest allowed payload still goes through.
    assert_eq!(send_over(&mut si, &mut a, &fits), SendOutcome::Written);
    assert_eq!(receive_message(&mut sr, &mut b).ok(), Some(fits));
}

#[test]
fn receive_message_drops_an_unsupported_version_before_returning() {
    for v in [0, WIRE_VERSION + 1, u32::MAX] {
        let (mut si, mut a, mut sr, mut b) = pair();
        let mut p = payload("hi");
        p.v = v;
        si.send
            .write(&mut a, &serde_json::to_vec(&p).unwrap())
            .unwrap();
        assert_eq!(
            receive_message(&mut sr, &mut b).err(),
            Some(ReceiveError::UnsupportedVersion(v))
        );
    }
}

const UUID: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";

/// Sends `p` as a raw frame (no sender-side checks) and returns what the receiver makes of it.
fn receive_raw(p: &MessagePayload) -> Result<MessagePayload, ReceiveError> {
    let (mut si, mut a, mut sr, mut b) = pair();
    si.send
        .write(&mut a, &serde_json::to_vec(p).unwrap())
        .unwrap();
    receive_message(&mut sr, &mut b)
}

fn addressed(id: Option<&str>, role: Option<&str>) -> MessagePayload {
    let mut p = payload("hi");
    p.target_id = id.map(str::to_string);
    p.target_role = role.map(str::to_string);
    p
}

#[test]
fn receive_message_drops_a_malformed_target_before_returning() {
    let long_id = "x".repeat(300);
    let long_role = "r".repeat(300);
    let role65 = "r".repeat(65);
    let no_hyphens = UUID.replace('-', "");
    let braced = format!("{{{UUID}}}");
    let urn = format!("urn:uuid:{UUID}");
    let non_hex = UUID.replacen('b', "g", 1);
    let ids: [(Option<&str>, Option<&str>); 17] = [
        // target_id is required and a hyphenated UUID
        (None, None),
        (None, Some("builder")),
        (Some(""), None),
        (Some("term-1"), None),
        (Some("term\n1"), None),
        (Some(&UUID[..8]), None),
        (Some(&no_hyphens), None),
        (Some(&braced), None),
        (Some(&urn), None),
        (Some(&non_hex), None),
        (Some(&long_id), None),
        // target_role passes validate_role when present
        (Some(UUID), Some("")),
        (Some(UUID), Some("bui lder")),
        (Some(UUID), Some("bui@lder")),
        (Some(UUID), Some("bui[lder")),
        (Some(UUID), Some("bui\u{1b}lder")),
        (Some(UUID), Some(&role65)),
    ];
    for (id, role) in ids {
        assert_eq!(
            receive_raw(&addressed(id, role)).err(),
            Some(ReceiveError::BadTarget),
            "{id:?} / {role:?}"
        );
    }
    assert_eq!(
        receive_raw(&addressed(Some(UUID), Some(&long_role))).err(),
        Some(ReceiveError::BadTarget)
    );
}

#[test]
fn receive_message_accepts_a_uuid_in_either_case_with_or_without_a_valid_role_and_rejects_garbage()
{
    let upper = UUID.to_uppercase();
    let role64 = "r".repeat(64);
    for (id, role) in [
        (UUID, None),
        (upper.as_str(), None),
        (UUID, Some("builder")),
        (UUID, Some(role64.as_str())),
    ] {
        let (mut si, mut a, mut sr, mut b) = pair();
        let p = addressed(Some(id), role);
        assert_eq!(send_over(&mut si, &mut a, &p), SendOutcome::Written);
        assert_eq!(receive_message(&mut sr, &mut b).ok(), Some(p));
    }

    let (mut si, mut a, mut sr, mut b) = pair();
    si.send.write(&mut a, b"not json").unwrap();
    assert_eq!(
        receive_message(&mut sr, &mut b).err(),
        Some(ReceiveError::Malformed)
    );
}

#[test]
fn receive_message_reports_a_read_failure_as_io() {
    let (_si, _a, mut sr, mut b) = pair();
    drop(_a);
    drop(_si);
    assert_eq!(
        receive_message(&mut sr, &mut b).err(),
        Some(ReceiveError::Io(io::ErrorKind::UnexpectedEof))
    );
}

// ---------------------------------------------------------------------------------------------------------
// NotSent mappings
// ---------------------------------------------------------------------------------------------------------

#[test]
fn a_dial_error_maps_to_the_not_sent_reason_that_names_it() {
    assert_eq!(
        NotSentReason::from(DialError::Scope(ScopeRefusal::OwnListener)),
        NotSentReason::Scope(ScopeRefusal::OwnListener)
    );
    assert_eq!(
        NotSentReason::from(DialError::Route(RouteError::LeavesLan)),
        NotSentReason::Route(RouteError::LeavesLan)
    );
    assert_eq!(
        NotSentReason::from(DialError::Io(io::ErrorKind::ConnectionRefused.into())),
        NotSentReason::Connect
    );
}

#[test]
fn a_handshake_failure_maps_to_a_not_sent_reason_for_every_error() {
    let all = [
        HandshakeError::BadTag,
        HandshakeError::Abandoned,
        HandshakeError::SelfPeer,
        HandshakeError::WrongPeer,
        HandshakeError::Rejected,
        HandshakeError::Refused,
        HandshakeError::Protocol,
        HandshakeError::Io(io::ErrorKind::TimedOut),
    ];
    for error in all {
        let f = HandshakeFailure {
            error,
            ticketed: false,
            stage: Stage::AfterMsg1,
            tags_verified: false,
        };
        assert_eq!(NotSentReason::from(f), NotSentReason::Handshake(error));
    }
    let no_budget = HandshakeFailure {
        error: HandshakeError::NoBudget,
        ticketed: false,
        stage: Stage::AfterMsg1,
        tags_verified: false,
    };
    assert_eq!(NotSentReason::from(no_budget), NotSentReason::NoBudget);
}
