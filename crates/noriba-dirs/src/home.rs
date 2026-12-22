//! macOS: every folder is built from the home directory, as in `dirs` 6.0
//! (ADR 0046). Other systems are not noriba targets and share this code only so
//! that the crate compiles everywhere.

use std::path::PathBuf;

const SUPPORT: &str = "Library/Application Support";

/// `$HOME`, else the password database (`getpwuid_r`), as the standard library
/// does it.
pub fn home_dir() -> Option<PathBuf> {
    std::env::home_dir().and_then(crate::absolute)
}

/// `<home>/Library/Application Support`.
pub fn config_dir() -> Option<PathBuf> {
    crate::under_home(home_dir(), SUPPORT)
}

/// `<home>/Library/Application Support`.
pub fn data_local_dir() -> Option<PathBuf> {
    crate::under_home(home_dir(), SUPPORT)
}

/// `<home>/Downloads`.
pub fn download_dir() -> Option<PathBuf> {
    crate::under_home(home_dir(), "Downloads")
}
