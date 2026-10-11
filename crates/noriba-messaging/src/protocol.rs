//! Wire protocol, payload structures, and AEAD framing for noriba-messaging.

use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Nonce,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

/// Wire format version.
pub const WIRE_VERSION: u32 = 1;

/// Payload delivered across the encrypted stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessagePayload {
    pub v: u32,
    pub sender_host: String,
    pub sender_term: Option<String>,
    pub target_id: Option<String>,
    pub target_role: Option<String>,
    pub content: String,
    #[serde(default)]
    pub no_enter: bool,
}

impl MessagePayload {
    pub fn new(
        sender_host: impl Into<String>,
        target_id: Option<String>,
        target_role: Option<String>,
        content: impl Into<String>,
    ) -> Self {
        Self {
            v: WIRE_VERSION,
            sender_host: sender_host.into(),
            sender_term: None,
            target_id,
            target_role,
            content: content.into(),
            no_enter: false,
        }
    }
}

/// Encrypts and writes a message payload to a stream using ChaCha20-Poly1305.
pub fn write_encrypted_frame<W: Write>(
    writer: &mut W,
    session_key: &[u8; 32],
    payload: &MessagePayload,
) -> Result<(), Box<dyn std::error::Error>> {
    let json_bytes = serde_json::to_vec(payload)?;

    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let cipher = <ChaCha20Poly1305 as KeyInit>::new_from_slice(session_key)
        .map_err(|e| format!("Cipher init error: {:?}", e))?;
    let ciphertext = cipher
        .encrypt(nonce, json_bytes.as_ref())
        .map_err(|e| format!("Encryption error: {:?}", e))?;

    // Wire frame: [4B len of ciphertext (BE)] + [12B nonce] + [ciphertext]
    let total_len = (ciphertext.len() as u32).to_be_bytes();
    writer.write_all(&total_len)?;
    writer.write_all(&nonce_bytes)?;
    writer.write_all(&ciphertext)?;
    writer.flush()?;
    Ok(())
}

/// Reads and decrypts a message payload from a stream using ChaCha20-Poly1305.
pub fn read_encrypted_frame<R: Read>(
    reader: &mut R,
    session_key: &[u8; 32],
) -> Result<MessagePayload, Box<dyn std::error::Error>> {
    let mut len_bytes = [0u8; 4];
    reader.read_exact(&mut len_bytes)?;
    let cipher_len = u32::from_be_bytes(len_bytes) as usize;

    if cipher_len > 10 * 1024 * 1024 {
        return Err("Payload exceeds maximum size limit of 10MB".into());
    }

    let mut nonce_bytes = [0u8; 12];
    reader.read_exact(&mut nonce_bytes)?;
    let nonce = Nonce::from_slice(&nonce_bytes);

    let mut ciphertext = vec![0u8; cipher_len];
    reader.read_exact(&mut ciphertext)?;

    let cipher = <ChaCha20Poly1305 as KeyInit>::new_from_slice(session_key)
        .map_err(|e| format!("Cipher init error: {:?}", e))?;
    let plaintext = cipher
        .decrypt(nonce, ciphertext.as_ref())
        .map_err(|e| format!("Decryption error (tampered or wrong key): {:?}", e))?;

    let payload: MessagePayload = serde_json::from_slice(&plaintext)?;
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let key = [42u8; 32];
        let payload = MessagePayload::new("MY-PC", Some("term-1".into()), None, "echo hello");

        let mut buf = Vec::new();
        write_encrypted_frame(&mut buf, &key, &payload).expect("write frame");

        let mut cursor = Cursor::new(buf);
        let decoded = read_encrypted_frame(&mut cursor, &key).expect("read frame");
        assert_eq!(payload, decoded);
    }

    #[test]
    fn test_tampered_ciphertext_fails() {
        let key = [42u8; 32];
        let payload = MessagePayload::new("MY-PC", None, Some("builder".into()), "cargo test");

        let mut buf = Vec::new();
        write_encrypted_frame(&mut buf, &key, &payload).expect("write frame");

        // Tamper with ciphertext byte (after 4B len + 12B nonce)
        let last_idx = buf.len() - 1;
        buf[last_idx] ^= 0xFF;

        let mut cursor = Cursor::new(buf);
        assert!(read_encrypted_frame(&mut cursor, &key).is_err());
    }
}
