//! Cryptographic operations and mutual authentication primitives for noriba-messaging.

use hkdf::Hkdf;
use hmac::digest::KeyInit;
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// Generates project hash: `HMAC-SHA256(ProjectName, Passcode)` as lowercase hex.
pub fn compute_project_hash(project_name: &str, passcode: &str) -> String {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(passcode.as_bytes())
        .expect("HMAC can take any key");
    mac.update(project_name.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

/// Derives 32-byte shared master key: `HMAC-SHA256(Passcode, ProjectName)`
pub fn derive_master_key(project_name: &str, passcode: &str) -> [u8; 32] {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(passcode.as_bytes())
        .expect("HMAC key");
    mac.update(project_name.as_bytes());
    let mut key = [0u8; 32];
    key.copy_from_slice(&mac.finalize().into_bytes());
    key
}

/// Computes HMAC proof: `HMAC(Key, Nonce || Label)`
pub fn compute_proof(key: &[u8; 32], nonce: &[u8; 32], label: &str) -> [u8; 32] {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(key)
        .expect("HMAC key");
    mac.update(nonce);
    mac.update(label.as_bytes());
    let mut proof = [0u8; 32];
    proof.copy_from_slice(&mac.finalize().into_bytes());
    proof
}

/// Constant-time verification of proof.
pub fn verify_proof(key: &[u8; 32], nonce: &[u8; 32], label: &str, expected: &[u8; 32]) -> bool {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(key)
        .expect("HMAC key");
    mac.update(nonce);
    mac.update(label.as_bytes());
    mac.verify_slice(expected).is_ok()
}

/// Generates a cryptographically secure 32-byte random nonce.
pub fn generate_nonce() -> [u8; 32] {
    let mut nonce = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut nonce);
    nonce
}

/// Derives a 32-byte symmetric AEAD session key from `(Key, ServerNonce, ClientNonce)` using HKDF-SHA256.
pub fn derive_session_key(
    key: &[u8; 32],
    server_nonce: &[u8; 32],
    client_nonce: &[u8; 32],
) -> [u8; 32] {
    let mut ikm = Vec::with_capacity(96);
    ikm.extend_from_slice(key);
    ikm.extend_from_slice(server_nonce);
    ikm.extend_from_slice(client_nonce);

    let hk = Hkdf::<Sha256>::new(None, &ikm);
    let mut okm = [0u8; 32];
    hk.expand(b"noriba-session-key", &mut okm)
        .expect("32 bytes is valid length for HKDF-SHA256");
    okm
}

pub mod hex {
    pub fn encode(data: impl AsRef<[u8]>) -> String {
        data.as_ref().iter().map(|b| format!("{:02x}", b)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_hash_deterministic() {
        let h1 = compute_project_hash("noriba", "secret123");
        let h2 = compute_project_hash("noriba", "secret123");
        let h3 = compute_project_hash("noriba", "secret456");
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);
        assert_eq!(h1.len(), 64);
    }

    #[test]
    fn test_mutual_proof_verification() {
        let key = derive_master_key("noriba", "secret123");
        let nonce = generate_nonce();
        let proof = compute_proof(&key, &nonce, "CLIENT");

        assert!(verify_proof(&key, &nonce, "CLIENT", &proof));
        assert!(!verify_proof(&key, &nonce, "SERVER", &proof));

        let wrong_key = derive_master_key("noriba", "wrong_secret");
        assert!(!verify_proof(&wrong_key, &nonce, "CLIENT", &proof));
    }

    #[test]
    fn test_session_key_derivation() {
        let key = derive_master_key("noriba", "secret123");
        let s_nonce = generate_nonce();
        let c_nonce = generate_nonce();

        let k1 = derive_session_key(&key, &s_nonce, &c_nonce);
        let k2 = derive_session_key(&key, &s_nonce, &c_nonce);
        assert_eq!(k1, k2);
    }
}
