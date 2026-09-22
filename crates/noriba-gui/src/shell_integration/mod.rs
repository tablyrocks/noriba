//! v0.4.6: shell integration hook scripts embedded at build time.
//!
//! OSC 7 (cwd tracking, v0.3.2) and OSC 133 (session status, v0.4.6)
//! share the same prompt hook in each shell, so both live in a single
//! script per shell family.

pub const PS_INTEGRATION: &str = include_str!("./powershell.ps1");
pub const WSL_INTEGRATION: &str = include_str!("./wsl.sh");

/// Build the byte payload written to a WSL PTY after spawn. The WSL
/// script's `\n` line breaks are collapsed to `;` (bash / zsh treat both
/// as statement separators) so the shell executes it as a single
/// installer command; a trailing CR (POSIX tty Enter) triggers
/// execution and the script's own `clear` hides the echo.
///
/// Returns an empty `Vec` when integration is disabled so the caller
/// can hand back `ShellInit::None` without special-casing the length.
pub fn wsl_installer_bytes(integration_enabled: bool) -> Vec<u8> {
    if !integration_enabled {
        return Vec::new();
    }
    let mut single_line = WSL_INTEGRATION.replace('\n', "; ");
    // The final `; clear` in wsl.sh becomes `; clear;` after replacement
    // when a trailing newline exists; trim once and re-append the CR.
    while single_line.ends_with("; ") {
        single_line.pop();
        single_line.pop();
    }
    single_line.push('\r');
    single_line.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_installer_bytes_disabled_is_empty() {
        assert!(wsl_installer_bytes(false).is_empty());
    }

    #[test]
    fn wsl_installer_bytes_enabled_ends_with_cr_and_has_no_newline() {
        let b = wsl_installer_bytes(true);
        let s = std::str::from_utf8(&b).unwrap();
        assert!(s.ends_with('\r'), "must end with CR (POSIX Enter)");
        assert!(!s.contains('\n'), "must be single line");
        assert!(
            s.contains("clear"),
            "must contain the trailing clear command"
        );
    }
}
