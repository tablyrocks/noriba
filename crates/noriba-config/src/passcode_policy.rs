//! Project passcode policy (spec 5.8): a length floor, a common-password
//! blocklist and a project-name check, decided in one place.
//!
//! Why a weak passcode matters even with CPace: the handshake gives no
//! offline guessing, but an online attacker still gets a counted number of
//! guesses per window, so the passcode must not be one of the first things a
//! guesser tries (spec 4).
//!
//! Checks run in this order and the first failure wins: empty (no passcode),
//! `TooShort`, `Common`, `ContainsProjectName`.

use std::collections::HashSet;
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

/// Minimum passcode length, in Unicode scalar values of the key form.
const MIN_PASSCODE_CHARS: usize = 10;
/// Project names shorter than this (in the comparison form) are not searched
/// for inside the passcode: a 3-letter name would refuse too many passcodes.
const MIN_NAME_CHARS_FOR_CONTAINS: usize = 4;

/// Error text of every `noriba-cli` messaging command when the stored
/// passcode of the project fails [`check`].
pub const POLICY_CLI_ERROR: &str = "the project passcode does not meet the requirements (10+ characters, not a common password, not the project name); change it in the project settings";

/// Why a passcode is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyError {
    /// Fewer than 10 characters after trimming and NFC.
    TooShort,
    /// Listed in the embedded common-password blocklist.
    Common,
    /// Contains the project name (4 or more characters).
    ContainsProjectName,
}

/// A passcode that passed (or is absent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyVerdict {
    /// Empty after trimming: the project does not use messaging.
    NoPasscode,
    /// Meets every requirement.
    Ok,
}

/// Trim (`char::is_whitespace`) + NFC, no case folding.
///
/// This must equal `noriba_messaging::crypto::normalize_secret_input`.
/// `noriba-config` cannot depend on `noriba-messaging` (crate hierarchy), so
/// the two lines are duplicated here and the cross-crate test added with the
/// passcode generator (plan Task 12) pins them equal.
pub fn key_form(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    out.extend(s.trim_matches(char::is_whitespace).nfc());
    out
}

/// [`key_form`] plus Unicode lowercase: the form used to compare names and to
/// look a passcode up in the blocklist.
pub fn comparison_form(s: &str) -> String {
    key_form(s).to_lowercase()
}

/// The embedded blocklist: lines starting with `#` are header comments (no entry
/// starts with `#`, the build script and a test enforce it), every
/// other line is one entry already in comparison form.
fn blocklist() -> &'static HashSet<&'static str> {
    static LIST: OnceLock<HashSet<&'static str>> = OnceLock::new();
    LIST.get_or_init(|| {
        include_str!("passcode_blocklist.txt")
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect()
    })
}

/// Decide whether `passcode` may protect the project named `project_name`.
pub fn check(passcode: &str, project_name: &str) -> Result<PolicyVerdict, PolicyError> {
    // Every String holding the passcode is wiped on drop (spec 4 item 12);
    // the intermediate NFC iterator buffers inside `key_form` and any regrowth
    // of those Strings are not wiped (accepted, same as `MasterKey::derive`).
    let key = Zeroizing::new(key_form(passcode));
    if key.is_empty() {
        return Ok(PolicyVerdict::NoPasscode);
    }
    if key.chars().count() < MIN_PASSCODE_CHARS {
        return Err(PolicyError::TooShort);
    }
    let cmp = Zeroizing::new(key.to_lowercase());
    if blocklist().contains(cmp.as_str()) {
        return Err(PolicyError::Common);
    }
    let name = comparison_form(project_name);
    if name.chars().count() >= MIN_NAME_CHARS_FOR_CONTAINS && cmp.contains(name.as_str()) {
        return Err(PolicyError::ContainsProjectName);
    }
    Ok(PolicyVerdict::Ok)
}

/// Whether two project names are the same project for the duplicate-name
/// check: equal in the comparison form (trim, NFC, Unicode lowercase).
pub fn names_collide(a: &str, b: &str) -> bool {
    comparison_form(a) == comparison_form(b)
}

#[cfg(test)]
#[path = "passcode_policy_tests.rs"]
mod tests;
