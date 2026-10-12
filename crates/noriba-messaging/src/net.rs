//! TCP networking, connection pooling, and mutual authentication handshake.

use crate::crypto::{self, MasterKey, derive_session_key, generate_nonce};
use crate::protocol::{MessagePayload, write_encrypted_frame};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// Performs the server-side mutual authentication handshake.
pub fn server_handshake(
    stream: &mut TcpStream,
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
pub fn client_handshake(
    stream: &mut TcpStream,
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

/// Connects to a target peer, performs handshake, and delivers the message payload.
pub fn send_message(
    target_addr: SocketAddr,
    master_key: &MasterKey,
    payload: &MessagePayload,
    timeout: Duration,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut stream = TcpStream::connect_timeout(&target_addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;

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
}
