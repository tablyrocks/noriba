//! TCP networking, connection pooling, and mutual authentication handshake.

use crate::crypto::{self, MasterKey, derive_session_key, generate_nonce};
use crate::protocol::{MessagePayload, write_encrypted_frame};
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

/// Performs the server-side mutual authentication handshake.
pub fn server_handshake<S: Read + Write>(
    stream: &mut S,
    master_key: &MasterKey,
) -> Result<[u8; 32], Box<dyn std::error::Error>> {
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

    // 3. Verify ClientProof: HMAC(MasterKey, ServerNonce || "CLIENT")
    if !crypto::verify_proof(master_key, &server_nonce, "CLIENT", &client_proof) {
        return Err("Client authentication failed: proof mismatch".into());
    }

    // 4. Send ServerProof: HMAC(MasterKey, ClientNonce || "SERVER")
    let server_proof = crypto::compute_proof(master_key, &client_nonce, "SERVER");
    stream.write_all(&server_proof)?;

    // 5. Derive temporary session key
    let session_key = derive_session_key(master_key, &server_nonce, &client_nonce);
    Ok(session_key)
}

/// Performs the client-side mutual authentication handshake.
pub fn client_handshake<S: Read + Write>(
    stream: &mut S,
    master_key: &MasterKey,
) -> Result<[u8; 32], Box<dyn std::error::Error>> {
    // 1. Read ServerNonce (32B)
    let mut server_nonce = [0u8; 32];
    stream.read_exact(&mut server_nonce)?;

    // 2. Compute ClientProof and generate ClientNonce
    let client_nonce = generate_nonce();
    let client_proof = crypto::compute_proof(master_key, &server_nonce, "CLIENT");

    let mut response = [0u8; 64];
    response[0..32].copy_from_slice(&client_nonce);
    response[32..64].copy_from_slice(&client_proof);
    stream.write_all(&response)?;

    // 3. Read and verify ServerProof (32B)
    let mut server_proof = [0u8; 32];
    stream.read_exact(&mut server_proof)?;
    if !crypto::verify_proof(master_key, &client_nonce, "SERVER", &server_proof) {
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
}
