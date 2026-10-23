//! Resolve, probe and classify a path clicked in the terminal (Issue #3).
//! `classify` follows the design's chapter 6 item 1 order exactly.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::code::looks_binary;
use crate::resolve::{DocumentKind, absolutize, document_kind, wsl_to_windows};

/// Extensions of binary files that may be opened with the default app after a
/// confirmation (case-insensitive). Growing this list needs the owner's approval.
pub const OPEN_ALLOWLIST: &[&str] = &[
    "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf", "zip", "mp3", "m4a", "aac", "wav", "flac",
    "ogg", "mp4", "m4v", "mov", "webm", "mkv", "avi",
];

/// How many leading bytes `probe` reads to sniff for a binary file.
const PROBE_BYTES: u64 = 8 * 1024;

/// The written path as an absolute path. A relative path without a cwd gives
/// `None`; so does a WSL terminal without a distro, and text holding a control
/// character (terminal output is untrusted). A UNC / device path (the text or
/// the result starts with two path separators) is never resolved, so probing
/// cannot open an SMB connection; only the WSL prefixes are exempt.
pub fn resolve_link_path(
    text: &str,
    cwd: Option<&str>,
    wsl_distro: Option<&str>,
    is_wsl: bool,
) -> Option<PathBuf> {
    if is_unc_shape(text) {
        return None;
    }
    let resolved = resolve_unchecked(text, cwd, wsl_distro, is_wsl)?;
    if is_unc_shape(&resolved.to_string_lossy()) {
        return None;
    }
    Some(resolved)
}

/// True for text starting with two path separators (`\` or `/`, any mix) that
/// is not a `\\wsl.localhost\` / `\\wsl$\` prefix (ASCII case-insensitive).
fn is_unc_shape(s: &str) -> bool {
    let norm = s.replace('/', "\\").to_ascii_lowercase();
    norm.starts_with("\\\\")
        && !(norm.starts_with("\\\\wsl.localhost\\") || norm.starts_with("\\\\wsl$\\"))
}

fn resolve_unchecked(
    text: &str,
    cwd: Option<&str>,
    wsl_distro: Option<&str>,
    is_wsl: bool,
) -> Option<PathBuf> {
    if text.is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    if is_wsl {
        let distro = wsl_distro?;
        if text.starts_with('/') {
            return Some(absolutize(text, Path::new(""), Some(distro)));
        }
        // The cwd of a WSL terminal is a Linux path: translate it once.
        let cwd_win = wsl_to_windows(cwd?, distro)?;
        return Some(absolutize(text, Path::new(&cwd_win), Some(distro)));
    }
    if Path::new(text).is_absolute() {
        return Some(PathBuf::from(text));
    }
    Some(absolutize(text, Path::new(cwd?), None))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    Missing,
    Dir { package: bool },
    File { binary: bool },
}

/// Blocking filesystem look; call it only from the probe thread.
/// `is_package` is the macOS bundle test (other OSes pass one returning false).
/// An existing file that cannot be read (permission denied etc.) reports
/// `Missing`. A non-regular file (FIFO, device) is never opened: it reports
/// `File { binary: true }`.
pub fn probe(path: &Path, is_package: fn(&Path) -> bool) -> Probe {
    let Ok(meta) = std::fs::metadata(path) else {
        return Probe::Missing;
    };
    if meta.is_dir() {
        return Probe::Dir {
            package: is_package(path),
        };
    }
    if !meta.is_file() {
        return Probe::File { binary: true };
    }
    let mut head = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(PROBE_BYTES).read_to_end(&mut head));
    match read {
        Ok(_) => Probe::File {
            binary: looks_binary(&head),
        },
        Err(_) => Probe::Missing,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalKind {
    Url,
    Folder,
    Image,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefuseReason {
    NotFound,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkAction {
    Viewer {
        path: PathBuf,
        line: Option<u32>,
    },
    /// `target` is the URL or the full path as displayed.
    Confirm {
        kind: ExternalKind,
        target: String,
    },
    Refuse {
        reason: RefuseReason,
        shown: String,
    },
}

fn allowlisted(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| OPEN_ALLOWLIST.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn classify(path: &Path, probe: &Probe, line: Option<u32>) -> LinkAction {
    let shown = path.display().to_string();
    let binary = match probe {
        // 1. missing
        Probe::Missing => {
            return LinkAction::Refuse {
                reason: RefuseReason::NotFound,
                shown,
            };
        }
        // 2. a package / bundle directory
        Probe::Dir { package: true } => {
            return LinkAction::Refuse {
                reason: RefuseReason::Unsupported,
                shown,
            };
        }
        // 3. a plain folder (never reaches the image branch)
        Probe::Dir { package: false } => {
            return LinkAction::Confirm {
                kind: ExternalKind::Folder,
                target: shown,
            };
        }
        Probe::File { binary } => *binary,
    };
    match document_kind(path) {
        // 4. Markdown / PDF
        Some(DocumentKind::Markdown | DocumentKind::Pdf) => LinkAction::Viewer {
            path: path.to_path_buf(),
            line,
        },
        // 5. image
        None => LinkAction::Confirm {
            kind: ExternalKind::Image,
            target: shown,
        },
        // 6. text source (scripts are only shown, never run)
        Some(DocumentKind::Code) if !binary => LinkAction::Viewer {
            path: path.to_path_buf(),
            line,
        },
        // 7. allowlisted binary
        Some(DocumentKind::Code) if allowlisted(path) => LinkAction::Confirm {
            kind: ExternalKind::File,
            target: shown,
        },
        // 8. everything else
        Some(DocumentKind::Code) => LinkAction::Refuse {
            reason: RefuseReason::Unsupported,
            shown,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_pkg(_: &Path) -> bool {
        false
    }

    #[cfg(windows)]
    const CWD: &str = "C:\\w";
    #[cfg(not(windows))]
    const CWD: &str = "/w";

    #[test]
    fn resolves_relative_paths_against_the_cwd() {
        let got = resolve_link_path("docs/a.md", Some(CWD), None, false).unwrap();
        assert_eq!(got, Path::new(CWD).join("docs").join("a.md"));
    }

    #[test]
    fn relative_path_without_a_cwd_is_not_resolved() {
        assert_eq!(resolve_link_path("docs/a.md", None, None, false), None);
    }

    #[test]
    fn text_with_control_characters_is_not_resolved() {
        for text in ["a\u{1b}b.md", "a\tb.md", "a\u{9b}b.md"] {
            assert_eq!(resolve_link_path(text, Some(CWD), None, false), None);
        }
    }

    #[test]
    fn wsl_paths_need_a_distro() {
        assert_eq!(
            resolve_link_path("/home/u/a.md", Some("/home/u"), None, true),
            None
        );
        let want = Some(PathBuf::from(r"\\wsl.localhost\Ubuntu\home\u\a.md"));
        assert_eq!(
            resolve_link_path("a.md", Some("/home/u"), Some("Ubuntu"), true),
            want
        );
        assert_eq!(
            resolve_link_path("/home/u/a.md", Some("/home/u"), Some("Ubuntu"), true),
            want
        );
        assert_eq!(resolve_link_path("a.md", None, Some("Ubuntu"), true), None);
    }

    #[test]
    fn unc_and_device_paths_are_not_resolved() {
        for text in [
            r"\\host\share\a.md",
            "//host/share/a.md",
            r"\\?\C:\a.md",
            r"\\.\pipe\x",
            r"\/host\share",
        ] {
            assert_eq!(
                resolve_link_path(text, Some(CWD), None, false),
                None,
                "{text}"
            );
        }
        assert_eq!(
            resolve_link_path("a.md", Some(r"\\host\share"), None, false),
            None
        );
        assert_eq!(
            resolve_link_path("a.md", Some("//host/share"), None, false),
            None
        );
    }

    #[test]
    fn wsl_unc_paths_are_still_resolved() {
        for text in [r"\\wsl.localhost\Ubuntu\home\u\a.md", r"\\WSL$\Ubuntu\a.md"] {
            assert_eq!(
                resolve_link_path(text, Some(CWD), None, false),
                Some(PathBuf::from(text)),
                "{text}"
            );
        }
    }

    #[test]
    fn classify_missing_is_refused_not_found() {
        assert_eq!(
            classify(Path::new("a.md"), &Probe::Missing, None),
            LinkAction::Refuse {
                reason: RefuseReason::NotFound,
                shown: "a.md".into()
            }
        );
    }

    #[test]
    fn classify_package_dir_is_refused() {
        assert_eq!(
            classify(Path::new("x.app"), &Probe::Dir { package: true }, None),
            LinkAction::Refuse {
                reason: RefuseReason::Unsupported,
                shown: "x.app".into()
            }
        );
    }

    #[test]
    fn classify_plain_dir_asks_to_open_a_folder() {
        // A directory named like an image must still be a folder.
        for name in ["docs", "v1.2", "pics.png"] {
            assert_eq!(
                classify(Path::new(name), &Probe::Dir { package: false }, None),
                LinkAction::Confirm {
                    kind: ExternalKind::Folder,
                    target: name.into()
                }
            );
        }
    }

    #[test]
    fn classify_markdown_and_pdf_go_to_the_viewer() {
        for (name, binary) in [("a.md", false), ("a.pdf", true)] {
            assert_eq!(
                classify(Path::new(name), &Probe::File { binary }, Some(7)),
                LinkAction::Viewer {
                    path: PathBuf::from(name),
                    line: Some(7)
                }
            );
        }
    }

    #[test]
    fn classify_image_asks_to_open() {
        assert_eq!(
            classify(Path::new("a.png"), &Probe::File { binary: true }, None),
            LinkAction::Confirm {
                kind: ExternalKind::Image,
                target: "a.png".into()
            }
        );
    }

    #[test]
    fn classify_text_source_goes_to_the_viewer() {
        for name in ["a.ps1", "a.sh", "a.rs"] {
            assert_eq!(
                classify(Path::new(name), &Probe::File { binary: false }, Some(3)),
                LinkAction::Viewer {
                    path: PathBuf::from(name),
                    line: Some(3)
                }
            );
        }
    }

    #[test]
    fn classify_allowlisted_binary_asks_to_open() {
        for name in ["a.DOCX", "a.zip"] {
            assert_eq!(
                classify(Path::new(name), &Probe::File { binary: true }, None),
                LinkAction::Confirm {
                    kind: ExternalKind::File,
                    target: name.into()
                }
            );
        }
    }

    #[test]
    fn classify_other_binaries_are_refused() {
        for name in ["a.exe", "a.docm", "a.dmg", "a.iso", "a.webloc", "noext"] {
            assert_eq!(
                classify(Path::new(name), &Probe::File { binary: true }, None),
                LinkAction::Refuse {
                    reason: RefuseReason::Unsupported,
                    shown: name.into()
                },
                "{name}"
            );
        }
    }

    #[test]
    fn probe_reports_missing_dir_and_binary() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::write(p.join("t.txt"), b"abc").unwrap();
        std::fs::write(p.join("b.bin"), b"\0\x01").unwrap();
        assert_eq!(probe(&p.join("nope"), no_pkg), Probe::Missing);
        assert_eq!(probe(p, no_pkg), Probe::Dir { package: false });
        assert_eq!(probe(p, |_| true), Probe::Dir { package: true });
        assert_eq!(
            probe(&p.join("t.txt"), no_pkg),
            Probe::File { binary: false }
        );
        assert_eq!(
            probe(&p.join("b.bin"), no_pkg),
            Probe::File { binary: true }
        );
    }

    #[test]
    fn probe_reads_only_the_first_8_kib() {
        let dir = tempfile::tempdir().unwrap();
        let mut bytes = vec![b'a'; 8 * 1024];
        bytes.push(0);
        std::fs::write(dir.path().join("late.txt"), bytes).unwrap();
        assert_eq!(
            probe(&dir.path().join("late.txt"), no_pkg),
            Probe::File { binary: false }
        );
    }
}
