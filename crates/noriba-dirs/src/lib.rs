//! Per-user folders (config, local data, home, downloads), asked of the OS
//! without the `dirs` crate (ADR 0046).
//!
//! The values match `dirs` 6.0 in any normal environment. The one deliberate
//! difference: an empty or relative path is `None`, so this crate never returns
//! a path below the current working directory (what a caller does with `None`
//! is the caller's choice).

use std::path::PathBuf;

#[cfg_attr(target_os = "windows", path = "windows.rs")]
#[cfg_attr(not(target_os = "windows"), path = "home.rs")]
mod imp;

pub use imp::{config_dir, data_local_dir, download_dir, home_dir};

/// `path` itself if it is a non-empty absolute path, else `None`.
pub fn absolute(path: PathBuf) -> Option<PathBuf> {
    path.is_absolute().then_some(path)
}

/// `rel` below `home`; `None` unless `home` is an absolute path.
pub fn under_home(home: Option<PathBuf>, rel: &str) -> Option<PathBuf> {
    Some(absolute(home?)?.join(rel))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_keeps_an_absolute_path() {
        let abs = std::env::temp_dir();
        assert_eq!(absolute(abs.clone()), Some(abs));
    }

    #[test]
    fn absolute_rejects_empty_and_relative_paths() {
        assert_eq!(absolute(PathBuf::new()), None);
        assert_eq!(absolute(PathBuf::from("rel")), None);
    }

    #[test]
    fn under_home_joins_below_an_absolute_home() {
        let home = std::env::temp_dir();
        let rel = "Library/Application Support";
        assert_eq!(under_home(Some(home.clone()), rel), Some(home.join(rel)));
    }

    #[test]
    fn under_home_without_a_usable_home_is_none() {
        let rel = "Library/Application Support";
        assert_eq!(under_home(None, rel), None);
        assert_eq!(under_home(Some(PathBuf::new()), rel), None);
        assert_eq!(under_home(Some("rel".into()), rel), None);
    }

    /// The Known Folders must equal the variables Windows sets for them, so
    /// that upgrading users keep reading the same directories. The tests only
    /// read the environment, never set it.
    #[cfg(target_os = "windows")]
    #[test]
    fn config_dir_matches_appdata_env() {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            assert_eq!(config_dir(), Some(PathBuf::from(appdata)));
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn data_local_dir_matches_localappdata_env() {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            assert_eq!(data_local_dir(), Some(PathBuf::from(local)));
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn home_dir_matches_userprofile_env() {
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            assert_eq!(home_dir(), Some(PathBuf::from(profile)));
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn download_dir_is_absolute() {
        assert!(download_dir().is_some_and(|dir| dir.is_absolute()));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn folders_are_built_from_home() {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return;
        };
        if !home.is_absolute() {
            return;
        }
        let support = home.join("Library/Application Support");
        assert_eq!(config_dir(), Some(support.clone()));
        assert_eq!(data_local_dir(), Some(support));
        assert_eq!(download_dir(), Some(home.join("Downloads")));
        assert_eq!(home_dir(), Some(home));
    }
}
