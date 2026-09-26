//! v0.5.0-mac.1a: resolve the user's login shell for `ShellChoice::LoginShell`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// macOS default login shell since Catalina.
const FALLBACK_LOGIN_SHELL: &str = "/bin/zsh";

/// Pure resolver. Priority: user database (`getpwuid_r`) → `$SHELL` →
/// `/bin/zsh`. Empty values are treated as absent. The user database
/// wins because apps launched from Finder / Dock may not inherit a
/// meaningful `$SHELL`.
pub fn resolve_login_shell(passwd_shell: Option<PathBuf>, env_shell: Option<OsString>) -> PathBuf {
    passwd_shell
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(|| env_shell.filter(|s| !s.is_empty()).map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(FALLBACK_LOGIN_SHELL))
}

/// The current user's login shell, resolved from the live environment.
pub fn current_login_shell() -> PathBuf {
    #[cfg(unix)]
    let passwd = passwd_shell();
    #[cfg(not(unix))]
    let passwd = None;
    resolve_login_shell(passwd, std::env::var_os("SHELL"))
}

/// Display-name fallback for a login shell: its file name (`zsh`,
/// `bash`, `fish`, …), or `"Shell"` when there is none.
pub fn login_shell_display_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "Shell".to_string())
}

/// Read `pw_shell` for the current uid via the thread-safe `getpwuid_r`.
#[cfg(unix)]
fn passwd_shell() -> Option<PathBuf> {
    use std::ffi::{CStr, OsStr};
    use std::os::unix::ffi::OsStrExt;

    let mut buf = vec![0 as libc::c_char; 4096];
    // SAFETY: `passwd` is a plain C struct; all-zero is a valid initial
    // value that `getpwuid_r` overwrites on success.
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut result: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: every pointer refers to live, correctly sized storage owned
    // by this frame; `buf.len()` is the true capacity of `buf`.
    let rc = unsafe {
        libc::getpwuid_r(
            libc::getuid(),
            &mut pwd,
            buf.as_mut_ptr(),
            buf.len(),
            &mut result,
        )
    };
    if rc != 0 || result.is_null() || pwd.pw_shell.is_null() {
        return None;
    }
    // SAFETY: on success `pw_shell` points to a NUL-terminated string
    // inside `buf`, which outlives this borrow.
    let bytes = unsafe { CStr::from_ptr(pwd.pw_shell) }.to_bytes();
    if bytes.is_empty() {
        None
    } else {
        Some(PathBuf::from(OsStr::from_bytes(bytes)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_login_shell_prefers_passwd_entry() {
        let got = resolve_login_shell(
            Some(PathBuf::from("/opt/homebrew/bin/fish")),
            Some(OsString::from("/bin/bash")),
        );
        assert_eq!(got, PathBuf::from("/opt/homebrew/bin/fish"));
    }

    #[test]
    fn resolve_login_shell_uses_env_when_passwd_missing() {
        let got = resolve_login_shell(None, Some(OsString::from("/bin/bash")));
        assert_eq!(got, PathBuf::from("/bin/bash"));
    }

    #[test]
    fn resolve_login_shell_falls_back_to_zsh_when_nothing_known() {
        assert_eq!(resolve_login_shell(None, None), PathBuf::from("/bin/zsh"));
    }

    /// Review Focus #4: empty values must never produce an empty exe path.
    #[test]
    fn resolve_login_shell_skips_empty_values() {
        assert_eq!(
            resolve_login_shell(Some(PathBuf::new()), Some(OsString::from("/bin/bash"))),
            PathBuf::from("/bin/bash")
        );
        assert_eq!(
            resolve_login_shell(Some(PathBuf::new()), Some(OsString::new())),
            PathBuf::from("/bin/zsh")
        );
    }

    #[test]
    fn login_shell_display_name_is_file_name() {
        assert_eq!(login_shell_display_name(Path::new("/bin/zsh")), "zsh");
        assert_eq!(
            login_shell_display_name(Path::new("/opt/homebrew/bin/fish")),
            "fish"
        );
    }

    #[test]
    fn login_shell_display_name_falls_back_to_shell() {
        assert_eq!(login_shell_display_name(Path::new("")), "Shell");
        assert_eq!(login_shell_display_name(Path::new("/")), "Shell");
    }
}
