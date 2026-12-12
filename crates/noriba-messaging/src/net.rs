//! TCP networking helpers: the deadline stream, the send / receive of message frames on an established
//! session (the handshake itself lives in `handshake.rs`).

use crate::discovery::validate_role;
use crate::frame::{MAX_MESSAGE_FRAME, TAG_LEN};
use crate::handshake::{HandshakeError, HandshakeFailure, Session};
use crate::protocol::{MessagePayload, WIRE_VERSION};
use crate::route::{DialError, RouteError, ScopeRefusal};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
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

    /// Moves the absolute deadline (later reads and writes use it). A server gives a connection a short
    /// deadline for its first message and a longer one for the rest once that message is complete.
    pub fn set_deadline(&mut self, deadline: Instant) {
        self.deadline = deadline;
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
        loop {
            self.arm()?;
            match self.inner.read(buf).map_err(timeout_as_timed_out) {
                // A socket receive timeout can fire a few ms before the deadline (seen on Windows): read on until
                // the deadline has passed, so a caller never sees budget left after a step that timed out.
                Err(e)
                    if e.kind() == std::io::ErrorKind::TimedOut
                        && Instant::now() < self.deadline => {}
                result => return result,
            }
        }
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
    /// The registry was cut over (the credential epoch ended) before the body was written: after the handshake, or
    /// earlier when the stream could not be registered. The body was not written, so nothing can have reached the
    /// peer; the end proves nothing about the address.
    Cutover,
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

/// Whether the encoded payload fits one message frame (`MAX_MESSAGE_FRAME`, tag included). A caller checks it
/// before it dials, so an oversized message costs no connection and no budget; `send_over` checks it again.
pub fn payload_fits(payload: &MessagePayload) -> bool {
    let json = serde_json::to_vec(payload).expect("a MessagePayload always serializes");
    json.len().saturating_add(TAG_LEN) <= MAX_MESSAGE_FRAME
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
    use std::net::SocketAddr;
    use std::thread;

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

    #[test]
    fn deadline_stream_never_times_out_before_its_deadline() {
        // A socket receive timeout can fire a little early (seen on Windows); the caller then sees budget left
        // after a step that "used" all of it. Many short silent reads make an early one likely if the stream
        // passes it on.
        let (listener, port) = bind_dynamic_listener().expect("bind listener");
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let silent = thread::spawn(move || {
            let (_peer, _) = listener.accept().expect("accept");
            let _ = wait.recv();
        });
        let raw = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let mut stream = DeadlineStream::new(raw, Instant::now());
        let mut buf = [0u8; 1];
        for ms in (5..=60).cycle().step_by(7).take(60) {
            let deadline = Instant::now() + Duration::from_millis(ms);
            stream.set_deadline(deadline);
            let err = stream.read(&mut buf).expect_err("the peer is silent");
            assert_eq!(err.kind(), std::io::ErrorKind::TimedOut, "{err:?}");
            let now = Instant::now();
            assert!(
                now >= deadline,
                "a {ms} ms read timed out {:?} early",
                deadline - now
            );
        }
        drop(done);
        drop(stream);
        silent.join().unwrap();
    }

    #[test]
    fn deadline_stream_uses_the_deadline_it_was_moved_to() {
        let (listener, port) = bind_dynamic_listener().expect("bind listener");
        let peer = thread::spawn(move || {
            let (mut peer, _) = listener.accept().expect("accept");
            thread::sleep(Duration::from_millis(200));
            let _ = peer.write_all(&[7u8]);
            thread::sleep(Duration::from_millis(300));
        });
        let raw = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let mut stream = DeadlineStream::new(raw, Instant::now() + Duration::from_millis(50));
        let mut b = [0u8; 1];
        let err = stream
            .read_exact(&mut b)
            .expect_err("the first deadline passes");
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut, "{err:?}");
        stream.set_deadline(Instant::now() + Duration::from_secs(2));
        stream
            .read_exact(&mut b)
            .expect("the moved deadline lets the byte in");
        assert_eq!(b[0], 7);
        peer.join().unwrap();
    }
}
