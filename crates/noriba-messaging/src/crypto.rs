//! Cryptographic primitives for noriba-messaging: the Argon2id master key and the project-name tag.

use argon2::{Algorithm, Argon2, Params, Version};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use zeroize::{Zeroize, Zeroizing};

/// Argon2id memory cost in KiB (64 MiB).
const KDF_MEMORY_KIB: u32 = 64 * 1024;
/// Argon2id time cost (passes over memory).
const KDF_PASSES: u32 = 3;
/// Argon2id parallelism (lanes).
const KDF_LANES: u32 = 1;
/// Salt prefix: domain-separates the master key derivation from any other
/// use of the passcode, and guarantees the salt meets Argon2's minimum length.
const KDF_SALT_PREFIX: &str = "noriba-master-key/v1/";
/// Domain-separation prefix of the project-name tag advertised over mDNS.
const PROJECT_TAG_PREFIX: &[u8] = b"noriba-project-tag/v1";

/// The shared secret of one project: everything in the handshake derives from it.
///
/// It is derived from the project name and passcode with Argon2id (a stretched
/// KDF). Nothing derived from the passcode is ever put on the wire or in
/// mDNS: the only advertised identifier, [`project_tag`], is a hash of the
/// project NAME alone. The newtype keeps the two inputs from being swapped at
/// a call site and zeroizes the key on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct MasterKey([u8; 32]);

impl MasterKey {
    /// Derives the master key with Argon2id: password = passcode,
    /// salt = `KDF_SALT_PREFIX || project_name`.
    ///
    /// Both inputs go through [`normalize_secret_input`] first, so the same
    /// text typed on another OS or IME gives the same key.
    ///
    /// This takes on the order of 100 ms, so call it once per host, not per
    /// connection.
    pub fn derive(project_name: &str, passcode: &str) -> Self {
        let project_name = normalize_secret_input(project_name);
        // The normalized copy is wiped on drop; the intermediate NFC buffers
        // are not (accepted, spec 4 item 12).
        let passcode = Zeroizing::new(normalize_secret_input(passcode));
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

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// Normalizes a typed project name or passcode: trims `char::is_whitespace`
/// (incl. U+3000) at both ends, then NFC. Case is kept and inner whitespace
/// is kept (spec 5.8).
pub fn normalize_secret_input(input: &str) -> String {
    // NFC can grow the text (UAX #15 bounds it at three times), so one allocation holds it and a regrow never
    // leaves an unwiped partial copy of a passcode.
    let mut out = String::with_capacity(input.len() * 3);
    out.extend(input.trim_matches(char::is_whitespace).nfc());
    out
}

/// Project identifier advertised in the mDNS TXT `project` and the subtype:
/// `hex(SHA-256("noriba-project-tag/v1" || normalize_secret_input(name)))`.
/// It is of the project NAME, not of the passcode (spec 5.6), so it gives a
/// LAN observer nothing to guess the passcode against.
pub fn project_tag(project_name: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(PROJECT_TAG_PREFIX);
    hasher.update(normalize_secret_input(project_name).as_bytes());
    hex::encode(hasher.finalize())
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

pub mod hex {
    pub fn encode(data: impl AsRef<[u8]>) -> String {
        data.as_ref().iter().map(|b| format!("{:02x}", b)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The advertised tag is 64 hex and is never the hex of a master key of
    /// that project, whichever passcode the key was derived with.
    #[test]
    fn project_tag_is_not_the_master_key() {
        let tag = project_tag("noriba");
        assert_eq!(tag.len(), 64);
        for passcode in ["secret123", "secret456"] {
            let key = MasterKey::derive("noriba", passcode);
            assert_ne!(tag, hex::encode(key.as_bytes()));
        }
    }

    /// Independent vectors, never computed by the Rust code:
    ///   PYTHONUTF8=1 py -3 -c "import hashlib,unicodedata; n='noriba'; print(hashlib.sha256(b'noriba-project-tag/v1'+unicodedata.normalize('NFC',n).encode()).hexdigest())"
    ///   noriba       -> 6fc43a488c6e30e7750e2b046c35dc54807b40b4c4060bd6bb74f96b71a2599a
    ///   プロジェクト -> b9dbf23a9e452adcf456480c3373a0dd9f590f024371d90aaaf9f8d79b99852f
    ///   Café         -> f267378ae3e89407923b10fc063bc17cd1fd0887764fe2acbb58bbf50c925f94
    #[test]
    fn project_tag_matches_independently_computed_vectors() {
        assert_eq!(
            project_tag("noriba"),
            "6fc43a488c6e30e7750e2b046c35dc54807b40b4c4060bd6bb74f96b71a2599a"
        );
        assert_eq!(
            project_tag("プロジェクト"),
            "b9dbf23a9e452adcf456480c3373a0dd9f590f024371d90aaaf9f8d79b99852f"
        );
        assert_eq!(
            project_tag("Café"),
            "f267378ae3e89407923b10fc063bc17cd1fd0887764fe2acbb58bbf50c925f94"
        );
    }

    #[test]
    fn nfc_and_nfd_names_give_the_same_tag_and_the_same_master_key() {
        // "プロジェクト" with the voiced marks decomposed (ジ = シ + U+3099, etc.).
        let nfc_jp = "プロジェクト";
        let nfd_jp = "フ\u{309a}ロシ\u{3099}ェクト";
        let nfc_cafe = "Caf\u{e9}";
        let nfd_cafe = "Cafe\u{301}";
        assert_ne!(nfc_jp, nfd_jp);
        assert_ne!(nfc_cafe, nfd_cafe);
        assert_eq!(project_tag(nfc_jp), project_tag(nfd_jp));
        assert_eq!(project_tag(nfc_cafe), project_tag(nfd_cafe));
        assert_eq!(
            MasterKey::derive(nfc_jp, nfc_cafe).as_bytes(),
            MasterKey::derive(nfd_jp, nfd_cafe).as_bytes()
        );
    }

    #[test]
    fn surrounding_whitespace_is_ignored_but_inner_whitespace_and_case_are_kept() {
        assert_eq!(project_tag("  noriba \u{3000}"), project_tag("noriba"));
        assert_eq!(
            MasterKey::derive(" noriba", "\u{3000}secret ").as_bytes(),
            MasterKey::derive("noriba", "secret").as_bytes()
        );
        assert_ne!(project_tag("no riba"), project_tag("noriba"));
        assert_ne!(project_tag("Noriba"), project_tag("noriba"));
        assert_ne!(
            MasterKey::derive("noriba", "Secret").as_bytes(),
            MasterKey::derive("noriba", "secret").as_bytes()
        );
        assert_ne!(
            MasterKey::derive("noriba", "sec ret").as_bytes(),
            MasterKey::derive("noriba", "secret").as_bytes()
        );
        assert_eq!(normalize_secret_input(" a b\u{3000}"), "a b");
    }

    #[test]
    fn master_key_is_deterministic_and_bound_to_project_and_passcode() {
        let a = MasterKey::derive("noriba", "secret123");
        let b = MasterKey::derive("noriba", "secret123");
        assert_eq!(a.as_bytes(), b.as_bytes());
        assert_ne!(
            a.as_bytes(),
            MasterKey::derive("noriba", "secret456").as_bytes()
        );
        assert_ne!(
            a.as_bytes(),
            MasterKey::derive("other", "secret123").as_bytes()
        );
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
    fn hex_encode_is_lowercase_two_digits_per_byte() {
        assert_eq!(hex::encode([0u8, 1, 0xab, 0xff]), "0001abff");
    }
}
