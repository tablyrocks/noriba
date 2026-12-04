//! #332: where project passcodes live once they leave `workspace.toml`.
//!
//! `PasscodeStore` is the seam between the app and an OS credential store
//! (Windows Credential Manager, macOS keychain). This module holds the pure
//! parts that compile on every OS: the trait, `StoreError`, the macOS table
//! codec (`table`), the macOS single-item state (`mac_table_state`) and
//! `FakeStore` (`fake`).
//!
//! `fake::FakeStore` is deliberately `pub` and not behind `#[cfg(test)]`:
//! `App::new_test_app` and integration tests in this crate build on it, and
//! tests never touch a real credential store.
//!
//! A `StoreError` carries a status code at most, never a passcode.

use std::collections::HashMap;

use uuid::Uuid;

pub mod fake;
pub mod mac_table_state;
#[cfg(target_os = "macos")]
mod macos;
pub mod table;
#[cfg(windows)]
mod windows;
pub mod worker;

pub use fake::{FakeCall, FakeStore};
#[cfg(target_os = "macos")]
pub use macos::MacKeychainStore;
#[cfg(windows)]
pub use windows::WindowsCredentialStore;
pub use worker::{StoreJob, StoreOutcome, StoreWorker};

/// An OS credential store holding one passcode per project id.
pub trait PasscodeStore: Send + 'static {
    /// Every passcode the store holds for `ids`. Missing entries are absent.
    fn load(&mut self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, StoreError>;
    /// Store or replace one passcode.
    fn set(&mut self, id: Uuid, passcode: &str) -> Result<(), StoreError>;
    /// Remove one passcode; a missing entry is not an error.
    fn remove(&mut self, id: Uuid) -> Result<(), StoreError>;
    /// Drop every entry whose id is not in `keep` (orphans of deleted projects).
    fn retain(&mut self, keep: &[Uuid]) -> Result<(), StoreError>;
}

/// Why a store call failed. Never holds a passcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    /// The user denied access (macOS errSecUserCanceled, -128).
    Denied,
    /// The stored table has a version this noriba does not know.
    UnknownFormat,
    /// The marker says "in the store" but the store has no entry.
    Missing,
    /// Any other OS failure, by status code (never the value).
    Os(i32),
}

impl StoreError {
    /// Short text safe for logs and notifications.
    pub fn code_text(&self) -> String {
        match self {
            StoreError::Denied => "denied".to_string(),
            StoreError::UnknownFormat => "unknown format".to_string(),
            StoreError::Missing => "missing".to_string(),
            StoreError::Os(n) => format!("OS error {n}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_text_names_each_error() {
        assert_eq!(StoreError::Denied.code_text(), "denied");
        assert_eq!(StoreError::UnknownFormat.code_text(), "unknown format");
        assert_eq!(StoreError::Missing.code_text(), "missing");
        assert_eq!(StoreError::Os(-25300).code_text(), "OS error -25300");
    }
}
