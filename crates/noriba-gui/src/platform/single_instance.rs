//! v0.4.21 single instance: one main window per executable path. The first
//! process holds an OS lock keyed on its executable (Windows: a `Local\`
//! named mutex, macOS: an `flock` on a file in `$TMPDIR`); a second launch of
//! the same executable asks the first one to come forward and exits 0.
//! The first process brings itself forward (Windows: a registered window
//! message handled by `wnd_proc`, macOS: a distributed notification), since
//! only the process that owns the window may reliably take the foreground.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

/// Result status when attempting to acquire single instance ownership.
pub enum SingleInstanceStatus {
    /// This process is the primary instance. Keep the guard alive until application exit.
    Acquired(SingleInstanceGuard),
    /// Another instance is already running and was asked to come forward.
    /// This process should exit 0.
    AlreadyRunning,
}

/// RAII guard representing single instance ownership.
pub struct SingleInstanceGuard {
    #[cfg(target_os = "windows")]
    pub(crate) _inner: super::windows::single_instance::SingleInstanceGuardImpl,
    #[cfg(target_os = "macos")]
    pub(crate) _inner: super::macos::single_instance::SingleInstanceGuardImpl,
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    pub(crate) _inner: (),
}

/// The key the running primary was acquired with; the macOS view listens for
/// activation requests addressed to it.
static ACTIVATION_KEY: Mutex<Option<String>> = Mutex::new(None);

/// The key this process acquired as the primary instance, if any.
pub fn activation_key() -> Option<String> {
    ACTIVATION_KEY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Test-only: pretend this process acquired `key` (macOS activation tests).
#[doc(hidden)]
pub fn set_activation_key_for_test(key: Option<&str>) {
    *ACTIVATION_KEY
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = key.map(str::to_owned);
}

/// Normalize an executable path for keying. On Windows the comparison is
/// case-insensitive, `/` and `\` are the same, and the `\\?\` / `\\?\UNC\`
/// prefixes that `canonicalize` adds are removed.
fn normalized_exe_path(exe_path: &Path) -> String {
    let mut normalized = exe_path.to_string_lossy().into_owned();
    if cfg!(target_os = "windows") {
        normalized = normalized.to_lowercase().replace('/', "\\");
        if let Some(rest) = normalized.strip_prefix(r"\\?\unc\") {
            normalized = format!(r"\\{rest}");
        } else if let Some(rest) = normalized.strip_prefix(r"\\?\") {
            normalized = rest.to_owned();
        }
    }
    normalized
}

/// 64-bit FNV-1a: stable across Rust releases (unlike `DefaultHasher`), so
/// a binary rebuilt with another toolchain at the same path keeps its key.
pub(crate) fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// A deterministic 16-hex-character key for an executable path, after the
/// normalization of `normalized_exe_path`. The path is taken as given; see
/// `instance_key_for_exe` for the canonicalizing form used at startup.
pub fn exe_hash_key(exe_path: &Path) -> String {
    format!(
        "{:016x}",
        fnv1a_64(normalized_exe_path(exe_path).as_bytes())
    )
}

/// The startup key for `exe`: the path is canonicalized first, so a
/// symlink, junction, `subst` drive or 8.3 short name of the same file gets
/// the same key; if canonicalization fails the path is used as given.
pub fn instance_key_for_exe(exe: &Path) -> String {
    let canonical = std::fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    exe_hash_key(&canonical)
}

/// Attempts to acquire the single-instance guard for the running executable.
/// If another instance exists, asks it to come forward and returns
/// `SingleInstanceStatus::AlreadyRunning`.
pub fn acquire_single_instance() -> anyhow::Result<SingleInstanceStatus> {
    let key = instance_key_for_exe(&std::env::current_exe()?);
    acquire_single_instance_with_key(&key)
}

/// `acquire_single_instance` for an explicit key. Tests use a unique key so
/// they never contend with (or activate) a real noriba.
#[doc(hidden)]
pub fn acquire_single_instance_with_key(key: &str) -> anyhow::Result<SingleInstanceStatus> {
    #[cfg(target_os = "windows")]
    let status = super::windows::single_instance::acquire_single_instance_impl(key)?;
    #[cfg(target_os = "macos")]
    let status = super::macos::single_instance::acquire_single_instance_impl(key)?;
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let status = SingleInstanceStatus::Acquired(SingleInstanceGuard { _inner: () });
    if matches!(status, SingleInstanceStatus::Acquired(_)) {
        *ACTIVATION_KEY
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(key.to_owned());
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn exe_hash_key_is_deterministic_and_16_hex_chars() {
        let p = Path::new("C:/noriba/target/debug/noriba.exe");
        assert_eq!(exe_hash_key(p), exe_hash_key(p));
        assert_eq!(exe_hash_key(p).len(), 16);
        assert!(exe_hash_key(p).bytes().all(|b| b.is_ascii_hexdigit()));
    }

    #[test]
    fn exe_hash_key_uses_a_fixed_fnv1a_hash() {
        // Pinned values: the key must not change with the Rust toolchain.
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
        let p = Path::new("/usr/local/bin/noriba");
        assert_eq!(
            exe_hash_key(p),
            format!("{:016x}", fnv1a_64(normalized_exe_path(p).as_bytes()))
        );
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn exe_hash_key_case_insensitive_on_windows() {
        let p1 = Path::new("C:/noriba/target/debug/noriba.exe");
        let p2 = Path::new("c:/NORIBA/target/DEBUG/NORIBA.EXE");
        assert_eq!(exe_hash_key(p1), exe_hash_key(p2));
    }

    #[test]
    fn exe_hash_key_different_paths() {
        let p1 = Path::new("C:/noriba/debug/noriba.exe");
        let p2 = Path::new("C:/noriba/release/noriba.exe");
        assert_ne!(exe_hash_key(p1), exe_hash_key(p2));
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn exe_hash_key_strips_verbatim_prefixes_on_windows() {
        let plain = Path::new("C:/noriba/target/debug/noriba.exe");
        assert_eq!(
            exe_hash_key(Path::new(r"\\?\C:\noriba\target\debug\noriba.exe")),
            exe_hash_key(plain)
        );
        assert_eq!(
            exe_hash_key(Path::new("//?/C:/noriba/target/debug/noriba.exe")),
            exe_hash_key(plain)
        );
        assert_eq!(
            exe_hash_key(Path::new(r"\\?\UNC\server\share\noriba.exe")),
            exe_hash_key(Path::new(r"\\server\share\noriba.exe"))
        );
    }

    #[test]
    fn instance_key_for_exe_resolves_a_link_to_its_target() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("noriba-bin");
        std::fs::write(&target, b"x").expect("write target");
        // A symlink (Homebrew's bin -> Cellar) names the same file.
        #[cfg(unix)]
        {
            let link = dir.path().join("noriba-link");
            std::os::unix::fs::symlink(&target, &link).expect("symlink");
            assert_eq!(instance_key_for_exe(&link), instance_key_for_exe(&target));
        }
        // A path through `..` names the same file.
        let dotted = dir.path().join("sub").join("..").join("noriba-bin");
        std::fs::create_dir(dir.path().join("sub")).expect("sub dir");
        assert_eq!(instance_key_for_exe(&dotted), instance_key_for_exe(&target));
        // A missing file falls back to the path as given.
        let missing = dir.path().join("missing");
        assert_eq!(instance_key_for_exe(&missing), exe_hash_key(&missing));
    }

    #[test]
    fn acquiring_a_unique_key_records_it_as_the_activation_key() {
        let key = format!(
            "unit-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        );
        let key = key.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
        let status = acquire_single_instance_with_key(&key).expect("acquire");
        assert!(matches!(status, SingleInstanceStatus::Acquired(_)));
        assert_eq!(activation_key().as_deref(), Some(key.as_str()));
        drop(status);
        set_activation_key_for_test(None);
        #[cfg(target_os = "macos")]
        let _ = std::fs::remove_file(super::super::macos::single_instance::lock_path(&key));
    }
}
