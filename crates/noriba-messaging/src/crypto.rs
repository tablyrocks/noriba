//! Cryptographic operations and mutual authentication primitives for noriba-messaging.

use argon2::{Algorithm, Argon2, Params, Version};
use hkdf::Hkdf;
use hmac::digest::KeyInit;
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;
use zeroize::Zeroize;

type HmacSha256 = Hmac<Sha256>;

/// Argon2id memory cost in KiB (64 MiB).
const KDF_MEMORY_KIB: u32 = 64 * 1024;
/// Argon2id time cost (passes over memory).
const KDF_PASSES: u32 = 3;
/// Argon2id parallelism (lanes).
const KDF_LANES: u32 = 1;
/// Salt prefix: domain-separates the master key derivation from any other
/// use of the passcode, and guarantees the salt meets Argon2's minimum length.
const KDF_SALT_PREFIX: &str = "noriba-master-key/v1/";
/// HMAC message for the one-way project hash advertised over mDNS.
const PROJECT_HASH_INFO: &[u8] = b"noriba-project-hash/v1";

/// The shared secret of one project: everything in the handshake derives from it.
///
/// It is derived from the project name and passcode with Argon2id (a stretched
/// KDF, so a sniffed proof or the broadcast project hash is an expensive
/// offline oracle), and the only value ever put on the wire unauthenticated —
/// [`MasterKey::project_hash`] — is a one-way HMAC of the key, never the key
/// itself. The newtype keeps the two inputs from being swapped at a call site
/// and zeroizes the key on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct MasterKey([u8; 32]);

impl MasterKey {
    /// Derives the master key with Argon2id: password = passcode,
    /// salt = `KDF_SALT_PREFIX || project_name`.
    ///
    /// This takes on the order of 100 ms, so call it once per host, not per
    /// connection.
    pub fn derive(project_name: &str, passcode: &str) -> Self {
        let params = Params::new(KDF_MEMORY_KIB, KDF_PASSES, KDF_LANES, Some(32))
            .expect("Argon2 parameters are compile-time constants");
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let salt = format!("{KDF_SALT_PREFIX}{project_name}");
        let mut key = [0u8; 32];
        argon
            .hash_password_into(passcode.as_bytes(), salt.as_bytes(), &mut key)
            .expect("salt is at least the prefix length and the output is 32 bytes");
        Self(key)
    }

    /// Wraps raw key bytes (for tests and for a key already derived elsewhere).
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// One-way project identifier safe to advertise in the mDNS TXT record:
    /// `hex(HMAC-SHA256(master_key, PROJECT_HASH_INFO))`.
    pub fn project_hash(&self) -> String {
        let mut mac =
            <HmacSha256 as KeyInit>::new_from_slice(&self.0).expect("HMAC accepts any key length");
        mac.update(PROJECT_HASH_INFO);
        hex::encode(mac.finalize().into_bytes())
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl std::fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MasterKey(..)")
    }
}

impl Drop for MasterKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// Computes HMAC proof: `HMAC(Key, Nonce || Label)`
pub fn compute_proof(key: &MasterKey, nonce: &[u8; 32], label: &str) -> [u8; 32] {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(key.as_bytes()).expect("HMAC key");
    mac.update(nonce);
    mac.update(label.as_bytes());
    let mut proof = [0u8; 32];
    proof.copy_from_slice(&mac.finalize().into_bytes());
    proof
}

/// Constant-time verification of proof.
pub fn verify_proof(key: &MasterKey, nonce: &[u8; 32], label: &str, expected: &[u8; 32]) -> bool {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(key.as_bytes()).expect("HMAC key");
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
    key: &MasterKey,
    server_nonce: &[u8; 32],
    client_nonce: &[u8; 32],
) -> [u8; 32] {
    let mut ikm = Vec::with_capacity(96);
    ikm.extend_from_slice(key.as_bytes());
    ikm.extend_from_slice(server_nonce);
    ikm.extend_from_slice(client_nonce);

    let hk = Hkdf::<Sha256>::new(None, &ikm);
    let mut okm = [0u8; 32];
    hk.expand(b"noriba-session-key", &mut okm)
        .expect("32 bytes is valid length for HKDF-SHA256");
    ikm.zeroize();
    okm
}

pub mod hex {
    pub fn encode(data: impl AsRef<[u8]>) -> String {
        data.as_ref().iter().map(|b| format!("{:02x}", b)).collect()
    }

    /// Decodes lowercase or uppercase hex; `None` for an odd length or a non-hex digit.
    pub fn decode(text: &str) -> Option<Vec<u8>> {
        let bytes = text.as_bytes();
        if !bytes.len().is_multiple_of(2) {
            return None;
        }
        bytes
            .chunks(2)
            .map(|pair| {
                let hi = (pair[0] as char).to_digit(16)?;
                let lo = (pair[1] as char).to_digit(16)?;
                Some((hi * 16 + lo) as u8)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mutual_proof_verification() {
        let key = MasterKey::derive("noriba", "secret123");
        let nonce = generate_nonce();
        let proof = compute_proof(&key, &nonce, "CLIENT");

        assert!(verify_proof(&key, &nonce, "CLIENT", &proof));
        assert!(!verify_proof(&key, &nonce, "SERVER", &proof));

        let wrong_key = MasterKey::derive("noriba", "wrong_secret");
        assert!(!verify_proof(&wrong_key, &nonce, "CLIENT", &proof));
    }

    #[test]
    fn test_session_key_derivation() {
        let key = MasterKey::from_bytes([7u8; 32]);
        let s_nonce = generate_nonce();
        let c_nonce = generate_nonce();

        let k1 = derive_session_key(&key, &s_nonce, &c_nonce);
        let k2 = derive_session_key(&key, &s_nonce, &c_nonce);
        assert_eq!(k1, k2);
        assert_ne!(k1, *key.as_bytes());
    }

    /// The broadcast project hash must never reveal the master key: a LAN
    /// observer reads the mDNS TXT record, so the hash has to be one-way.
    #[test]
    fn project_hash_is_not_the_master_key() {
        let key = MasterKey::derive("noriba", "secret123");
        let hash = key.project_hash();
        assert_eq!(hash.len(), 64);
        assert_ne!(hash, hex::encode(key.as_bytes()));
        assert_ne!(hex::decode(&hash).expect("hex"), key.as_bytes().to_vec());
    }

    #[test]
    fn project_hash_is_deterministic_and_bound_to_project_and_passcode() {
        let a = MasterKey::derive("noriba", "secret123");
        let b = MasterKey::derive("noriba", "secret123");
        let other_passcode = MasterKey::derive("noriba", "secret456");
        let other_project = MasterKey::derive("other", "secret123");
        assert_eq!(a.project_hash(), b.project_hash());
        assert_eq!(a.as_bytes(), b.as_bytes());
        assert_ne!(a.project_hash(), other_passcode.project_hash());
        assert_ne!(a.project_hash(), other_project.project_hash());
    }

    /// Guards against the call-site argument swap the v0.5.4 review found:
    /// the two inputs are different roles (salt vs password) and must not
    /// be interchangeable.
    #[test]
    fn derive_distinguishes_project_name_from_passcode() {
        let a = MasterKey::derive("alpha", "beta");
        let b = MasterKey::derive("beta", "alpha");
        assert_ne!(a.as_bytes(), b.as_bytes());
    }

    #[test]
    fn master_key_debug_output_redacts_the_key() {
        let key = MasterKey::derive("noriba", "secret123");
        let shown = format!("{key:?}");
        assert!(!shown.contains(&hex::encode(key.as_bytes())));
        assert!(!shown.contains("secret123"));
    }

    #[test]
    fn hex_round_trip() {
        let bytes = [0u8, 1, 0xab, 0xff];
        let text = hex::encode(bytes);
        assert_eq!(text, "0001abff");
        assert_eq!(hex::decode(&text).expect("decode"), bytes.to_vec());
        assert!(hex::decode("abc").is_none());
        assert!(hex::decode("zz").is_none());
    }
}
