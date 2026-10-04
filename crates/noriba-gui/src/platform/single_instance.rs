use std::hash::{DefaultHasher, Hasher};
use std::path::Path;

/// Result status when attempting to acquire single instance ownership.
pub enum SingleInstanceStatus {
    /// This process is the primary instance. Keep the guard alive until application exit.
    Acquired(SingleInstanceGuard),
    /// Another instance is already running; its window was activated. This process should exit 0.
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

/// Generates a deterministic 16-hex-character hash key from an executable path.
///
/// On Windows, paths are normalized to lowercase, forward slashes are converted to backslashes,
/// and UNC prefix `\\?\` is stripped to ensure consistent hashing regardless of casing
/// or formatting differences.
pub fn exe_hash_key(exe_path: &Path) -> String {
    let mut normalized = exe_path.to_string_lossy().to_string();
    if cfg!(target_os = "windows") {
        normalized = normalized.to_lowercase();
        normalized = normalized.replace('/', "\\");
        if let Some(stripped) = normalized.strip_prefix(r"\\?\") {
            normalized = stripped.to_string();
        }
    }
    let mut hasher = DefaultHasher::new();
    hasher.write(normalized.as_bytes());
    format!("{:016x}", hasher.finish())
}

/// Attempts to acquire the single-instance guard for the running executable.
/// If another instance exists, activates it and returns `SingleInstanceStatus::AlreadyRunning`.
pub fn acquire_single_instance() -> anyhow::Result<SingleInstanceStatus> {
    #[cfg(target_os = "windows")]
    {
        let exe = std::env::current_exe()?;
        let key = exe_hash_key(&exe);
        super::windows::single_instance::acquire_single_instance_impl(&key)
    }
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe()?;
        let key = exe_hash_key(&exe);
        super::macos::single_instance::acquire_single_instance_impl(&key)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Ok(SingleInstanceStatus::Acquired(SingleInstanceGuard {
            _inner: (),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_exe_hash_key_is_deterministic() {
        let p1 = Path::new("C:/noriba/target/debug/noriba.exe");
        let p2 = Path::new("C:/noriba/target/debug/noriba.exe");
        assert_eq!(exe_hash_key(p1), exe_hash_key(p2));
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn test_exe_hash_key_case_insensitive_on_windows() {
        let p1 = Path::new("C:/noriba/target/debug/noriba.exe");
        let p2 = Path::new("c:/NORIBA/target/DEBUG/NORIBA.EXE");
        assert_eq!(exe_hash_key(p1), exe_hash_key(p2));
    }

    #[test]
    fn test_exe_hash_key_different_paths() {
        let p1 = Path::new("C:/noriba/debug/noriba.exe");
        let p2 = Path::new("C:/noriba/release/noriba.exe");
        assert_ne!(exe_hash_key(p1), exe_hash_key(p2));
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn test_exe_hash_key_unc_prefix_on_windows() {
        let p1 = Path::new(r"\\?\C:\noriba\target\debug\noriba.exe");
        let p2 = Path::new("C:/noriba/target/debug/noriba.exe");
        assert_eq!(exe_hash_key(p1), exe_hash_key(p2));
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn test_exe_hash_key_forward_slash_unc_prefix_on_windows() {
        let p1 = Path::new("//?/C:/noriba/target/debug/noriba.exe");
        let p2 = Path::new("C:/noriba/target/debug/noriba.exe");
        assert_eq!(exe_hash_key(p1), exe_hash_key(p2));
    }

    #[test]
    fn test_exe_hash_key_length() {
        let p = Path::new("C:/noriba/target/debug/noriba.exe");
        assert_eq!(exe_hash_key(p).len(), 16);
    }

    #[test]
    fn test_acquire_single_instance_stub() {
        let status = acquire_single_instance().expect("single instance acquire succeeds");
        match status {
            SingleInstanceStatus::Acquired(_) => {}
            SingleInstanceStatus::AlreadyRunning => panic!("first acquire should return Acquired"),
        }
    }
}
