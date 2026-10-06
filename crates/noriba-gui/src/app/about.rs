//! v0.4.24: gathers the About dialog's content from the build and the OS
//! (spec §4.2) and opens the dialog.

use super::App;
use crate::state::modal::{ABOUT_UNKNOWN, AboutInfo, Modal};

/// The About content for this build on this machine. Cheap: no GPU or
/// monitor enumeration (unlike the crash report's `SystemEnv`).
pub fn current_about_info() -> AboutInfo {
    AboutInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        commit: option_env!("NORIBA_GIT_COMMIT")
            .unwrap_or(ABOUT_UNKNOWN)
            .to_string(),
        rustc: option_env!("RUSTC_VERSION")
            .unwrap_or(ABOUT_UNKNOWN)
            .to_string(),
        os: os_label(),
        arch: std::env::consts::ARCH.to_string(),
    }
}

impl App {
    /// Open the About dialog (menu > About noriba). Ignored while another
    /// modal is open, like every menu command.
    pub fn open_about(&mut self) {
        if !self.state.modal_stack.is_empty() {
            return;
        }
        self.push_modal(Modal::about(current_about_info()));
    }
}

#[cfg(target_os = "windows")]
fn os_label() -> String {
    crate::crash::system_env::windows_os_label()
}

#[cfg(target_os = "macos")]
fn os_label() -> String {
    crate::crash::system_env_macos::os_version_label()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_and_arch_come_from_the_build() {
        let info = current_about_info();
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(info.arch, std::env::consts::ARCH);
        assert!(!info.os.is_empty());
        assert!(info.rustc.starts_with("rustc "), "{}", info.rustc);
    }

    #[test]
    fn embedded_commit_is_a_prefix_of_git_head() {
        // Only meaningful in a git checkout with git on PATH (always true
        // for development and `qa run`); otherwise the build embeds
        // nothing and the dialog says `unknown`.
        let Ok(out) = std::process::Command::new("git")
            .args(["rev-parse", "HEAD"])
            .output()
        else {
            return;
        };
        if !out.status.success() {
            return;
        }
        let head = String::from_utf8(out.stdout).unwrap().trim().to_string();
        let commit = current_about_info().commit;
        assert_ne!(commit, ABOUT_UNKNOWN, "build.rs did not embed a commit");
        assert!(
            head.starts_with(&commit),
            "HEAD {head} vs embedded {commit}"
        );
    }
}
