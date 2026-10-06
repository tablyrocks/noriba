//! v0.4.24: the About dialog's content (spec §4.2). `AboutInfo` is built
//! once when the modal opens (`app::current_about_info`); everything here
//! is pure so it is testable on any host.

use std::time::Instant;

use super::{Modal, ModalAnimation, ModalForm};

/// Shown for a value the build or the OS could not provide.
pub const ABOUT_UNKNOWN: &str = "unknown";

/// What the About dialog shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutInfo {
    /// `CARGO_PKG_VERSION`, e.g. `0.4.24`.
    pub version: String,
    /// Short commit hash from `build.rs`, or `unknown`.
    pub commit: String,
    /// The `rustc --version` line, or `unknown`.
    pub rustc: String,
    /// e.g. `Windows 11 (Build 26300)` / `macOS 26.3 (25D125)`.
    pub os: String,
    /// `std::env::consts::ARCH`, e.g. `x86_64`.
    pub arch: String,
}

impl AboutInfo {
    /// The four body lines, top to bottom (spec §4.1).
    pub fn body_lines(&self) -> Vec<String> {
        let rustc = if self.rustc.starts_with("rustc ") {
            self.rustc.clone()
        } else {
            format!("rustc {}", self.rustc)
        };
        vec![
            format!("noriba {}", self.version),
            format!("Commit {}", self.commit),
            rustc,
            format!("{} · {}", self.os, self.arch),
        ]
    }
}

impl Modal {
    /// The About dialog (v0.4.24). A scrim click may close it: there is
    /// nothing to lose.
    pub fn about(info: AboutInfo) -> Self {
        Self {
            form: ModalForm::About { info },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AboutInfo {
        AboutInfo {
            version: "0.4.24".into(),
            commit: "e952eb0".into(),
            rustc: "rustc 1.98.1 (abcdef012 2026-09-24)".into(),
            os: "Windows 11 (Build 26300)".into(),
            arch: "x86_64".into(),
        }
    }

    #[test]
    fn about_body_lines_are_version_commit_rustc_os() {
        assert_eq!(
            sample().body_lines(),
            vec![
                "noriba 0.4.24".to_string(),
                "Commit e952eb0".to_string(),
                "rustc 1.98.1 (abcdef012 2026-09-24)".to_string(),
                "Windows 11 (Build 26300) · x86_64".to_string(),
            ]
        );
    }

    #[test]
    fn about_body_lines_with_unknown_values() {
        let info = AboutInfo {
            commit: ABOUT_UNKNOWN.into(),
            rustc: ABOUT_UNKNOWN.into(),
            os: ABOUT_UNKNOWN.into(),
            ..sample()
        };
        assert_eq!(
            info.body_lines(),
            vec![
                "noriba 0.4.24".to_string(),
                "Commit unknown".to_string(),
                "rustc unknown".to_string(),
                "unknown · x86_64".to_string(),
            ]
        );
    }
}
