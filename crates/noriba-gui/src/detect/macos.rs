//! Real detection probe for macOS.

use std::path::Path;

use super::probe::DetectionProbe;

#[derive(Debug, Default, Clone, Copy)]
pub struct MacosDetectionProbe;

impl DetectionProbe for MacosDetectionProbe {
    /// Always false: noriba launches only the login shell on macOS
    /// (`ShellChoice::is_available`), so a Homebrew `pwsh` must not
    /// produce a `PowerShell 7` profile that would open zsh instead.
    fn has_powershell7(&self) -> bool {
        false
    }

    fn has_powershell5(&self) -> bool {
        false
    }

    fn wsl_distros(&self) -> Vec<String> {
        Vec::new()
    }

    fn has_agent_on_host(&self, command: &str) -> bool {
        if is_command_in_path(command) {
            return true;
        }

        // Check common Homebrew, Cargo, and local bin paths if not in PATH
        let home = std::env::var_os("HOME");
        let fallback_dirs: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"];

        for dir in fallback_dirs {
            let candidate = Path::new(dir).join(command);
            if candidate.is_file() {
                return true;
            }
        }

        if let Some(home_path) = home {
            let home_dir = Path::new(&home_path);
            let user_fallback_dirs = [
                home_dir.join(".cargo").join("bin"),
                home_dir.join(".local").join("bin"),
            ];
            for dir in &user_fallback_dirs {
                let candidate = dir.join(command);
                if candidate.is_file() {
                    return true;
                }
            }
        }

        false
    }

    fn has_agent_in_wsl(&self, _distro: &str, _command: &str) -> bool {
        false
    }

    fn has_login_shell(&self) -> bool {
        std::env::var_os("SHELL").is_some()
            || Path::new("/bin/zsh").exists()
            || Path::new("/bin/bash").exists()
    }
}

/// Checks whether an executable filename is present in $PATH.
fn is_command_in_path(file_name: &str) -> bool {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(file_name);
            if candidate.is_file() {
                return true;
            }
        }
    }
    false
}
