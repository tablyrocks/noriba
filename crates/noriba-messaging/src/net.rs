//! TCP networking, connection pooling, and mutual authentication handshake.

use crate::crypto::{self, MasterKey, derive_session_key, generate_nonce};
use crate::discovery::validate_role;
use crate::frame::{MAX_MESSAGE_FRAME, TAG_LEN};
use crate::handshake::{HandshakeError, HandshakeFailure, Session};
use crate::protocol::{MessagePayload, WIRE_VERSION, write_encrypted_frame};
use crate::route::{DialError, RouteError, ScopeRefusal};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// A TCP stream whose every read and write is bounded by one absolute
/// deadline. `read_exact` loops over `read`, so a peer that trickles a byte
/// at a time keeps renewing a per-read timeout; here each call re-arms the
/// socket timeout with whatever is left of the deadline and fails with
/// `TimedOut` once nothing is.
pub struct DeadlineStream {
    inner: TcpStream,
    deadline: Instant,
}

impl DeadlineStream {
    pub fn new(inner: TcpStream, deadline: Instant) -> Self {
        Self { inner, deadline }
    }

    /// Gives the socket back (its timeouts are whatever the last read or write armed).
    pub fn into_inner(self) -> TcpStream {
        self.inner
    }

    fn arm(&self) -> std::io::Result<()> {
        let remaining = self
            .deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::TimedOut, "peer deadline passed")
            })?;
        // A zero timeout means "none" to the socket API, so keep it positive.
        let remaining = remaining.max(Duration::from_millis(1));
        self.inner.set_read_timeout(Some(remaining))?;
        self.inner.set_write_timeout(Some(remaining))
    }
}

/// A socket timeout surfaces as `TimedOut` on Windows but as `WouldBlock`
/// (EAGAIN) on unix; `DeadlineStream` promises one kind. Its streams are
/// blocking, so `WouldBlock` can only mean the timeout.
fn timeout_as_timed_out(err: std::io::Error) -> std::io::Error {
    if err.kind() == std::io::ErrorKind::WouldBlock {
        std::io::Error::new(std::io::ErrorKind::TimedOut, err)
    } else {
        err
    }
}

impl Read for DeadlineStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.arm()?;
        self.inner.read(buf).map_err(timeout_as_timed_out)
    }
}

impl Write for DeadlineStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.arm()?;
        self.inner.write(buf).map_err(timeout_as_timed_out)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Proof label of a message connection, client side.
pub const LABEL_CLIENT: &str = "CLIENT";
/// Proof label of a message connection, server side.
pub const LABEL_SERVER: &str = "SERVER";
/// Proof label of a mirror connection, client side.
pub const LABEL_MIRROR_CLIENT: &str = "MIRROR-CLIENT";
/// Proof label of a mirror connection, server side.
pub const LABEL_MIRROR_SERVER: &str = "MIRROR-SERVER";

/// The kind of connection a handshake established. The kind is carried by the
/// proof labels, so a peer that only knows `LABEL_CLIENT` rejects a mirror
/// client at the proof step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandshakeKind {
    Message,
    Mirror,
}

/// Performs the server-side mutual authentication handshake for message
/// connections only. A mirror client is rejected before any server proof is
/// sent, exactly as a server that predates mirror connections does.
pub fn server_handshake<S: Read + Write>(
    stream: &mut S,
    master_key: &MasterKey,
) -> Result<[u8; 32], Box<dyn std::error::Error>> {
    server_handshake_inner(stream, master_key, false).map(|(session_key, _)| session_key)
}

/// Performs the server-side mutual authentication handshake and accepts a
/// message or a mirror client on the same listener. The client proof is
/// verified against `LABEL_CLIENT` first, then `LABEL_MIRROR_CLIENT`, and the
/// server proof uses the matching server label.
pub fn server_handshake_any<S: Read + Write>(
    stream: &mut S,
    master_key: &MasterKey,
) -> Result<([u8; 32], HandshakeKind), Box<dyn std::error::Error>> {
    server_handshake_inner(stream, master_key, true)
}

fn server_handshake_inner<S: Read + Write>(
    stream: &mut S,
    master_key: &MasterKey,
    accept_mirror: bool,
) -> Result<([u8; 32], HandshakeKind), Box<dyn std::error::Error>> {
    let server_nonce = generate_nonce();

    // 1. Send ServerNonce (32B)
    stream.write_all(&server_nonce)?;

    // 2. Read ClientNonce (32B) + ClientProof (32B)
    let mut client_response = [0u8; 64];
    stream.read_exact(&mut client_response)?;
    let mut client_nonce = [0u8; 32];
    let mut client_proof = [0u8; 32];
    client_nonce.copy_from_slice(&client_response[0..32]);
    client_proof.copy_from_slice(&client_response[32..64]);

    // 3. Verify ClientProof: HMAC(MasterKey, ServerNonce || label). The kind
    //    is decided here, before any server proof is written.
    let kind = if crypto::verify_proof(master_key, &server_nonce, LABEL_CLIENT, &client_proof) {
        HandshakeKind::Message
    } else if accept_mirror
        && crypto::verify_proof(
            master_key,
            &server_nonce,
            LABEL_MIRROR_CLIENT,
            &client_proof,
        )
    {
        HandshakeKind::Mirror
    } else {
        return Err("Client authentication failed: proof mismatch".into());
    };

    // 4. Send ServerProof: HMAC(MasterKey, ClientNonce || server label)
    let server_label = match kind {
        HandshakeKind::Message => LABEL_SERVER,
        HandshakeKind::Mirror => LABEL_MIRROR_SERVER,
    };
    let server_proof = crypto::compute_proof(master_key, &client_nonce, server_label);
    stream.write_all(&server_proof)?;

    // 5. Derive temporary session key
    let session_key = derive_session_key(master_key, &server_nonce, &client_nonce);
    Ok((session_key, kind))
}

/// Performs the client-side mutual authentication handshake for a message
/// connection.
pub fn client_handshake<S: Read + Write>(
    stream: &mut S,
    master_key: &MasterKey,
) -> Result<[u8; 32], Box<dyn std::error::Error>> {
    client_handshake_kind(stream, master_key, HandshakeKind::Message)
}

/// Performs the client-side mutual authentication handshake for the given kind
/// of connection; the proof labels are the ones `kind` selects.
pub fn client_handshake_kind<S: Read + Write>(
    stream: &mut S,
    master_key: &MasterKey,
    kind: HandshakeKind,
) -> Result<[u8; 32], Box<dyn std::error::Error>> {
    let (client_label, server_label) = match kind {
        HandshakeKind::Message => (LABEL_CLIENT, LABEL_SERVER),
        HandshakeKind::Mirror => (LABEL_MIRROR_CLIENT, LABEL_MIRROR_SERVER),
    };

    // 1. Read ServerNonce (32B)
    let mut server_nonce = [0u8; 32];
    stream.read_exact(&mut server_nonce)?;

    // 2. Compute ClientProof and generate ClientNonce
    let client_nonce = generate_nonce();
    let client_proof = crypto::compute_proof(master_key, &server_nonce, client_label);

    let mut response = [0u8; 64];
    response[0..32].copy_from_slice(&client_nonce);
    response[32..64].copy_from_slice(&client_proof);
    stream.write_all(&response)?;

    // 3. Read and verify ServerProof (32B)
    let mut server_proof = [0u8; 32];
    stream.read_exact(&mut server_proof)?;
    if !crypto::verify_proof(master_key, &client_nonce, server_label, &server_proof) {
        return Err("Server authentication failed: proof mismatch".into());
    }

    // 4. Derive temporary session key
    let session_key = derive_session_key(master_key, &server_nonce, &client_nonce);
    Ok(session_key)
}

/// Connects to a target peer, performs handshake, and delivers the message
/// payload. `timeout` is one absolute budget for the connect, the handshake
/// and the frame together (`DeadlineStream`): a peer that answers a byte at
/// a time cannot hold the sender past it.
pub fn send_message(
    target_addr: SocketAddr,
    master_key: &MasterKey,
    payload: &MessagePayload,
    timeout: Duration,
) -> Result<(), Box<dyn std::error::Error>> {
    let deadline = Instant::now() + timeout;
    let raw = TcpStream::connect_timeout(&target_addr, timeout)?;
    let mut stream = DeadlineStream::new(raw, deadline);

    let session_key = client_handshake(&mut stream, master_key)?;
    write_encrypted_frame(&mut stream, &session_key, payload)?;
    Ok(())
}

/// Why a message was not sent: it ended before the first byte of the payload frame could leave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotSentReason {
    /// The candidate address is outside the LAN scope (spec 5.4).
    Scope(ScopeRefusal),
    /// The OS route to the candidate does not stay on the LAN.
    Route(RouteError),
    /// The TCP connection could not be opened.
    Connect,
    /// The handshake failed (any `HandshakeError` but `NoBudget`).
    Handshake(HandshakeError),
    /// No send budget could be held, so no connection was made.
    NoBudget,
    /// The address is paused after an authentication failure.
    Paused,
    /// The encoded payload does not fit one message frame (`MAX_MESSAGE_FRAME`); nothing was written.
    TooLarge,
}

impl From<DialError> for NotSentReason {
    fn from(e: DialError) -> Self {
        match e {
            DialError::Scope(s) => Self::Scope(s),
            DialError::Route(r) => Self::Route(r),
            DialError::Io(_) => Self::Connect,
        }
    }
}

impl From<HandshakeFailure> for NotSentReason {
    fn from(f: HandshakeFailure) -> Self {
        match f.error {
            HandshakeError::NoBudget => Self::NoBudget,
            error => Self::Handshake(error),
        }
    }
}

/// What a send attempt on one destination came to (spec 5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendOutcome {
    /// It ended before the payload frame was started: nothing can have reached the peer.
    NotSent(NotSentReason),
    /// Writing the frame failed: a byte may have left, so the message may or may not have arrived. The
    /// session's writer is poisoned by the failed write: drop the connection, never call `send_over` on it again.
    Unknown,
    /// The whole frame was written (whether the receiver delivered it is not known).
    Written,
}

/// Writes one `MessagePayload` frame on an established session: `Written`, or `Unknown` once the frame write
/// started and failed. A payload whose ciphertext would exceed `MAX_MESSAGE_FRAME` is refused first
/// (`NotSent(TooLarge)`): nothing is written, no nonce is spent and the session stays usable.
pub fn send_over<W: Write>(
    session: &mut Session,
    stream: &mut W,
    payload: &MessagePayload,
) -> SendOutcome {
    let json = serde_json::to_vec(payload).expect("a MessagePayload always serializes");
    if json.len().saturating_add(TAG_LEN) > MAX_MESSAGE_FRAME {
        return SendOutcome::NotSent(NotSentReason::TooLarge);
    }
    match session.send.write(stream, &json) {
        Ok(()) => SendOutcome::Written,
        Err(_) => SendOutcome::Unknown,
    }
}

/// Why a received message frame was dropped. Every variant means the connection is to be closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReceiveError {
    #[error("i/o error: {0}")]
    Io(std::io::ErrorKind),
    #[error("payload is not a message")]
    Malformed,
    #[error("unsupported wire version {0}")]
    UnsupportedVersion(u32),
    /// `target_id` is missing or not a hyphenated UUID, or `target_role` fails `validate_role`.
    #[error("malformed target")]
    BadTarget,
}

/// A 36-character hyphenated UUID (8-4-4-4-12 ASCII hex, either case): the only form the receiving App
/// matches (`tid.into_uuid().to_string().eq_ignore_ascii_case(target)`, app/messaging.rs). Braced, simple,
/// URN and prefix forms can never be delivered, so they are dropped here.
fn is_hyphenated_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// A received payload is addressed to one exact peer: `target_id` is required (the sender always sets it,
/// invariants "Message Routing & Injection") and is a hyphenated UUID; `target_role`, when present, passes
/// `discovery::validate_role`, the single source of role validation (#44).
fn target_is_well_formed(p: &MessagePayload) -> bool {
    p.target_id.as_deref().is_some_and(is_hyphenated_uuid)
        && p.target_role
            .as_deref()
            .is_none_or(|r| validate_role(r).is_ok())
}

/// Reads one frame and returns its payload, after dropping an unsupported `v` or a malformed target (see
/// `target_is_well_formed`): such a payload never reaches the caller's queue.
pub fn receive_message(
    session: &mut Session,
    stream: &mut impl Read,
) -> Result<MessagePayload, ReceiveError> {
    let plaintext = session
        .recv
        .read(stream)
        .map_err(|e| ReceiveError::Io(e.kind()))?;
    let payload: MessagePayload =
        serde_json::from_slice(&plaintext).map_err(|_| ReceiveError::Malformed)?;
    if payload.v != WIRE_VERSION {
        return Err(ReceiveError::UnsupportedVersion(payload.v));
    }
    if !target_is_well_formed(&payload) {
        return Err(ReceiveError::BadTarget);
    }
    Ok(payload)
}

/// Binds a TCP listener to a dynamic port (Port 0).
pub fn bind_dynamic_listener() -> Result<(TcpListener, u16), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("0.0.0.0:0")?;
    let port = listener.local_addr()?.port();
    Ok((listener, port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::read_encrypted_frame;
    use std::thread;

    #[test]
    fn test_handshake_and_send_roundtrip() {
        let (listener, port) = bind_dynamic_listener().expect("bind dynamic listener");
        let master_key = MasterKey::from_bytes([77u8; 32]);
        let payload = MessagePayload::new("TEST-HOST", Some("term-1".into()), None, "ls -la");

        let client_key = master_key.clone();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept connection");
            let session_key = server_handshake(&mut stream, &master_key).expect("server handshake");
            read_encrypted_frame(&mut stream, &session_key).expect("read payload")
        });

        let target_addr: SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
        send_message(target_addr, &client_key, &payload, Duration::from_secs(3))
            .expect("send message");

        let received = handle.join().expect("join thread");
        assert_eq!(received.content, "ls -la");
        assert_eq!(received.target_id, Some("term-1".to_string()));
    }

    #[test]
    fn test_handshake_wrong_key_rejected() {
        let (listener, port) = bind_dynamic_listener().expect("bind listener");
        let server_key = MasterKey::from_bytes([77u8; 32]);
        let client_wrong_key = MasterKey::from_bytes([88u8; 32]);

        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            assert!(server_handshake(&mut stream, &server_key).is_err());
        });

        let target_addr: SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
        let payload = MessagePayload::new("TEST", None, None, "bad");
        assert!(
            send_message(
                target_addr,
                &client_wrong_key,
                &payload,
                Duration::from_secs(3)
            )
            .is_err()
        );

        handle.join().expect("join");
    }

    /// Regression test for the v0.5.4 review's Critical 1: the mDNS TXT
    /// record carries `project_hash`, so a client that only knows the
    /// broadcast hash must be rejected by the server.
    #[test]
    fn client_using_broadcast_project_hash_as_key_is_rejected() {
        let (listener, port) = bind_dynamic_listener().expect("bind listener");
        let server_key = MasterKey::derive("noriba", "secret123");
        let broadcast_hash = server_key.project_hash();

        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            assert!(server_handshake(&mut stream, &server_key).is_err());
        });

        let mut attacker_bytes = [0u8; 32];
        attacker_bytes.copy_from_slice(&crypto::hex::decode(&broadcast_hash).expect("hex"));
        let attacker_key = MasterKey::from_bytes(attacker_bytes);

        let target_addr: SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
        let payload = MessagePayload::new("ATTACKER", None, None, "rm -rf ~");
        assert!(
            send_message(target_addr, &attacker_key, &payload, Duration::from_secs(3)).is_err()
        );

        handle.join().expect("join");
    }
    /// A peer that trickles one byte at a time must not be able to extend the
    /// handshake forever: the deadline is absolute, not per read.
    #[test]
    fn deadline_stream_fails_a_read_once_the_deadline_passed_even_while_bytes_trickle() {
        let (listener, port) = bind_dynamic_listener().expect("bind listener");
        let trickler = thread::spawn(move || {
            let (mut peer, _) = listener.accept().expect("accept");
            for _ in 0..20 {
                if peer.write_all(&[0u8]).is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        });

        let target_addr: SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
        let raw = TcpStream::connect(target_addr).expect("connect");
        let mut stream = DeadlineStream::new(raw, Instant::now() + Duration::from_millis(300));
        let started = Instant::now();
        let mut buf = [0u8; 64];
        let err = stream
            .read_exact(&mut buf)
            .expect_err("the deadline cuts the read");
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut, "{err:?}");
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "{:?}",
            started.elapsed()
        );
        drop(stream);
        trickler.join().unwrap();
    }

    /// Gate 2 re-review B: the sender's side had per-read timeouts only, so
    /// a peer advertised under the public hash that trickles its "nonce" a
    /// byte at a time held the worker for 32 reads × timeout. One absolute
    /// deadline covers connect, handshake and frame.
    #[test]
    fn send_message_is_cut_at_its_absolute_deadline_while_the_server_trickles() {
        let (listener, port) = bind_dynamic_listener().expect("bind listener");
        let trickler = thread::spawn(move || {
            let (mut peer, _) = listener.accept().expect("accept");
            for _ in 0..40 {
                if peer.write_all(&[7u8]).is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        });

        let target_addr: SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
        let key = MasterKey::from_bytes([9u8; 32]);
        let payload = MessagePayload::new("ME", Some("t".into()), None, "x");
        let started = Instant::now();
        let err = send_message(target_addr, &key, &payload, Duration::from_millis(300))
            .expect_err("a trickling server never completes the handshake");
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "{err} after {:?}",
            started.elapsed()
        );
        let io = err
            .downcast_ref::<std::io::Error>()
            .unwrap_or_else(|| panic!("an io error, got {err}"));
        assert_eq!(io.kind(), std::io::ErrorKind::TimedOut, "{io:?}");
        trickler.join().unwrap();
    }

    #[test]
    fn a_mirror_client_is_recognised_by_a_server_that_accepts_any_kind() {
        let (listener, port) = bind_dynamic_listener().expect("bind listener");
        let master_key = MasterKey::from_bytes([42u8; 32]);
        let server_key = master_key.clone();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            server_handshake_any(&mut stream, &server_key).expect("server handshake")
        });

        let target_addr: SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
        let mut raw = TcpStream::connect(target_addr).expect("connect");
        let client_session = client_handshake_kind(&mut raw, &master_key, HandshakeKind::Mirror)
            .expect("client handshake");

        let (server_session, kind) = handle.join().expect("join");
        assert_eq!(kind, HandshakeKind::Mirror);
        assert_eq!(client_session, server_session);
    }

    #[test]
    fn a_message_client_still_yields_the_message_kind() {
        let (listener, port) = bind_dynamic_listener().expect("bind listener");
        let master_key = MasterKey::from_bytes([43u8; 32]);
        let server_key = master_key.clone();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            server_handshake_any(&mut stream, &server_key).expect("server handshake")
        });

        let target_addr: SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
        let mut raw = TcpStream::connect(target_addr).expect("connect");
        let client_session = client_handshake(&mut raw, &master_key).expect("client handshake");

        let (server_session, kind) = handle.join().expect("join");
        assert_eq!(kind, HandshakeKind::Message);
        assert_eq!(client_session, server_session);
    }

    #[test]
    fn an_old_server_rejects_a_mirror_client() {
        let (listener, port) = bind_dynamic_listener().expect("bind listener");
        let master_key = MasterKey::from_bytes([44u8; 32]);
        let server_key = master_key.clone();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            server_handshake(&mut stream, &server_key).is_err()
        });

        let target_addr: SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
        let mut raw = TcpStream::connect(target_addr).expect("connect");
        let client_rejected =
            client_handshake_kind(&mut raw, &master_key, HandshakeKind::Mirror).is_err();

        assert!(handle.join().expect("join"), "old server must reject");
        assert!(
            client_rejected,
            "mirror client must fail against an old server"
        );
    }

    #[test]
    fn server_handshake_any_rejects_a_wrong_key_and_an_unknown_label() {
        // A mirror client holding another key: both sides fail.
        let (listener, port) = bind_dynamic_listener().expect("bind listener");
        let server_key = MasterKey::from_bytes([45u8; 32]);
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            server_handshake_any(&mut stream, &server_key).is_err()
        });
        let target_addr: SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
        let mut raw = TcpStream::connect(target_addr).expect("connect");
        let wrong = MasterKey::from_bytes([46u8; 32]);
        let client_failed = client_handshake_kind(&mut raw, &wrong, HandshakeKind::Mirror).is_err();
        assert!(
            handle.join().expect("join"),
            "the server must reject a wrong key"
        );
        assert!(client_failed, "the client must fail against a wrong key");

        // The right key under a third label: refused, and no server proof is written.
        let (listener, port) = bind_dynamic_listener().expect("bind listener");
        let master_key = MasterKey::from_bytes([47u8; 32]);
        let server_key = master_key.clone();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let rejected = server_handshake_any(&mut stream, &server_key).is_err();
            drop(stream);
            rejected
        });
        let target_addr: SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
        let mut raw = TcpStream::connect(target_addr).expect("connect");
        raw.set_read_timeout(Some(Duration::from_secs(5)))
            .expect("read timeout");
        let mut server_nonce = [0u8; 32];
        raw.read_exact(&mut server_nonce).expect("server nonce");
        let proof = crypto::compute_proof(&master_key, &server_nonce, "THIRD-LABEL");
        let mut response = [0u8; 64];
        response[0..32].copy_from_slice(&generate_nonce());
        response[32..64].copy_from_slice(&proof);
        raw.write_all(&response).expect("client response");
        assert!(
            handle.join().expect("join"),
            "the server must reject the label"
        );
        let mut rest = Vec::new();
        let _ = raw.read_to_end(&mut rest);
        assert!(rest.is_empty(), "no server proof was written: {rest:?}");
    }
}
