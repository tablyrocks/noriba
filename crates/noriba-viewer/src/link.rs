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
/// or bidi / format character (terminal output is untrusted). A path whose
/// text or result fails [`link_path_shape_ok`] is never resolved, so probing
/// cannot open an SMB connection or mount an automounted share. On Windows a
/// non-WSL result must start with a drive (`C:\`): a drive-less OSC 7 cwd
/// counts as unknown.
pub fn resolve_link_path(
    text: &str,
    cwd: Option<&str>,
    home: Option<&str>,
    wsl_distro: Option<&str>,
    is_wsl: bool,
) -> Option<PathBuf> {
    if !link_path_shape_ok(text) {
        return None;
    }
    let resolved = resolve_unchecked(text, cwd, home, wsl_distro, is_wsl)?;
    let normalized = normalize_lexically(&resolved);
    // The joined path is judged before normalization as well: a UNC cwd
    // (`//host/share` + `a.md`) would otherwise reach the check only after
    // unix normalization folded its leading separators.
    (link_path_shape_ok(&resolved.to_string_lossy())
        && link_path_shape_ok(&normalized.to_string_lossy())
        && rooted_on_this_os(&normalized))
    .then_some(normalized)
}

/// Whether `c` is a bidi control or an invisible format character that could
/// make a confirmation show something other than what opens: U+200B..U+200F,
/// U+2028..U+202E, U+2060..U+2064, U+2066..U+2069, U+FEFF, the Arabic letter
/// mark, the Mongolian vowel separator, the interlinear annotation marks and
/// the tag characters. The one source of truth for the terminal link checks,
/// the web URL parser (`web::is_hidden_char`) and the message content
/// sanitizer (`noriba-gui`'s `messaging::sanitize_content`, #42).
pub fn is_hidden_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{E0000}'..='\u{E007F}'
    )
}

/// Whether `s` contains a character `is_hidden_format_char` names.
pub fn has_hidden_format_char(s: &str) -> bool {
    s.chars().any(is_hidden_format_char)
}

/// Lexically normalizes `path` by dropping `.` and popping on `..` without
/// traversing symlinks or accessing the filesystem.
pub fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if let Some(std::path::Component::Normal(_)) = out.components().next_back() {
                    out.pop();
                } else if out.as_os_str().is_empty()
                    || out
                        .components()
                        .all(|c| matches!(c, std::path::Component::ParentDir))
                {
                    out.push(comp);
                }
            }
            _ => out.push(comp),
        }
    }
    out
}

/// The string-shape rules every link path (as written, resolved and
/// canonical) must pass, on any OS: no UNC / device path (two leading
/// separators, `\` or `/` in any mix) except `\\wsl.localhost\` / `\\wsl$\`,
/// no NT object-manager prefix (`\??\`), and nothing under the macOS
/// automounter's `/net` / `/Network` (ASCII case-insensitive).
pub fn link_path_shape_ok(s: &str) -> bool {
    // Judge the text as written too: on unix `Path::components` folds the
    // leading `//` of `//host/share` into one root, so the normalized form
    // alone would let a UNC path through (v0.5.22, macOS Gate 1).
    let raw = s.replace('/', "\\").to_ascii_lowercase();
    let normalized = normalize_lexically(Path::new(s));
    let norm = normalized
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    let unc = [&raw, &norm]
        .iter()
        .any(|p| p.starts_with("\\\\") && !is_wsl_unc(p));
    let nt = norm.starts_with("\\??\\");
    let autofs = ["\\net", "\\network"]
        .iter()
        .any(|top| norm == *top || norm.starts_with(&format!("{top}\\")));
    !(unc || nt || autofs)
}

/// `norm` (separators as `\`, lowercase) starts with a WSL UNC prefix.
fn is_wsl_unc(norm: &str) -> bool {
    norm.starts_with("\\\\wsl.localhost\\") || norm.starts_with("\\\\wsl$\\")
}

/// Windows: the path starts with a drive and a root (`C:\`), or is a WSL UNC
/// path. Other OSes: always true (the shape rules already ran).
#[cfg(windows)]
fn rooted_on_this_os(p: &Path) -> bool {
    use std::path::{Component, Prefix};
    if is_wsl_unc(&p.to_string_lossy().replace('/', "\\").to_ascii_lowercase()) {
        return true;
    }
    let disk = matches!(
        p.components().next(),
        Some(Component::Prefix(pre)) if matches!(pre.kind(), Prefix::Disk(_))
    );
    disk && p.is_absolute()
}

#[cfg(not(windows))]
fn rooted_on_this_os(_: &Path) -> bool {
    true
}

/// A canonical path from `std::fs::canonicalize` as a plain path: `\\?\C:\x`
/// becomes `C:\x` and `\\?\UNC\h\s` becomes `\\h\s` (which the UNC rule then
/// judges); any other verbatim form is `None`. Other text is kept.
fn plain_canonical(s: &str) -> Option<String> {
    let Some(rest) = s.strip_prefix(r"\\?\") else {
        return Some(s.to_string());
    };
    if rest
        .get(..4)
        .is_some_and(|p| p.eq_ignore_ascii_case(r"UNC\"))
    {
        return Some(format!(r"\\{}", &rest[4..]));
    }
    let b = rest.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\')
        .then(|| rest.to_string())
}

const MAX_SYMLINK_DEPTH: usize = 40;

/// Walks the path components with `symlink_metadata`, resolves symlinks via
/// `read_link` without following network targets, and verifies every link
/// target passes `link_path_shape_ok`. Refuses before any network contact.
fn check_symlinks_safely(path: &Path) -> Option<PathBuf> {
    let mut current = normalize_lexically(path);
    let mut depth = 0;

    'outer: loop {
        if !link_path_shape_ok(&current.to_string_lossy()) || !rooted_on_this_os(&current) {
            return None;
        }

        let comps: Vec<_> = current.components().collect();
        let mut built = PathBuf::new();

        for (i, comp) in comps.iter().enumerate() {
            match comp {
                std::path::Component::Prefix(_) | std::path::Component::RootDir => {
                    built.push(comp);
                }
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    if let Some(std::path::Component::Normal(_)) = built.components().next_back() {
                        built.pop();
                    }
                }
                std::path::Component::Normal(name) => {
                    built.push(name);

                    let meta = match std::fs::symlink_metadata(&built) {
                        Ok(m) => m,
                        Err(_) => {
                            // Does not exist or cannot access; stop resolving symlinks.
                            return Some(current);
                        }
                    };

                    if meta.file_type().is_symlink() {
                        depth += 1;
                        if depth > MAX_SYMLINK_DEPTH {
                            return None;
                        }

                        let target = std::fs::read_link(&built).ok()?;
                        let parent = built.parent().unwrap_or_else(|| Path::new(""));
                        let raw_next = if target.is_relative() {
                            parent.join(&target)
                        } else {
                            target
                        };

                        let norm_target = normalize_lexically(&raw_next);
                        if !link_path_shape_ok(&norm_target.to_string_lossy())
                            || !rooted_on_this_os(&norm_target)
                        {
                            return None;
                        }

                        let mut remainder = PathBuf::new();
                        for next_comp in &comps[i + 1..] {
                            remainder.push(next_comp);
                        }

                        current = normalize_lexically(&norm_target.join(remainder));
                        continue 'outer;
                    }
                }
            }
        }

        return Some(current);
    }
}

/// Blocking: `path` with every symlink / junction resolved, as a plain path
/// that passes the same rules as [`resolve_link_path`]; `None` when it does
/// not exist, cannot be read or resolves somewhere refused (a UNC share, a
/// device). Call it only from the probe thread.
pub fn canonical_link_path(path: &Path) -> Option<PathBuf> {
    let normalized = normalize_lexically(path);
    if !link_path_shape_ok(&normalized.to_string_lossy()) || !rooted_on_this_os(&normalized) {
        return None;
    }
    let safe = check_symlinks_safely(&normalized)?;
    let canon = std::fs::canonicalize(&safe).ok()?;
    let plain = match canon.to_str() {
        Some(s) => PathBuf::from(plain_canonical(s)?),
        // Not UTF-8: keep the bytes; a verbatim Windows form fails below.
        None => canon,
    };
    (link_path_shape_ok(&plain.to_string_lossy()) && rooted_on_this_os(&plain)).then_some(plain)
}

fn resolve_unchecked(
    text: &str,
    cwd: Option<&str>,
    home: Option<&str>,
    wsl_distro: Option<&str>,
    is_wsl: bool,
) -> Option<PathBuf> {
    if !text_ok(text) {
        return None;
    }
    let expanded = expand_tilde(text, home);
    let text = match &expanded {
        Some(Tilde::Unknown) => return None,
        Some(Tilde::Expanded(path)) => {
            // The home must be absolute: an expansion never falls back to the cwd.
            let absolute = if is_wsl {
                path.starts_with('/')
            } else {
                Path::new(path).is_absolute()
                    || is_wsl_unc(&path.replace('/', "\\").to_ascii_lowercase())
            };
            if !text_ok(path) || !absolute {
                return None;
            }
            path.as_str()
        }
        None => text,
    };
    if is_wsl {
        let distro = wsl_distro?;
        if text.starts_with('/') {
            return Some(absolutize(text, Path::new(""), Some(distro)));
        }
        // The cwd of a WSL terminal is a Linux path: translate it once.
        let cwd_win = wsl_to_windows(cwd?, distro)?;
        return Some(absolutize(text, Path::new(&cwd_win), Some(distro)));
    }
    if Path::new(text).is_absolute() || is_wsl_unc(&text.replace('/', "\\").to_ascii_lowercase()) {
        return Some(PathBuf::from(text));
    }
    Some(absolutize(text, Path::new(cwd?), None))
}

/// Non-empty text with no control, bidi or invisible format character.
fn text_ok(text: &str) -> bool {
    !(text.is_empty() || text.chars().any(char::is_control) || has_hidden_format_char(text))
}

/// The result of expanding a leading `~` (Issue #107).
#[derive(Debug, PartialEq, Eq)]
enum Tilde {
    /// The text with the home directory in place of `~`.
    Expanded(String),
    /// The text needs a home directory that is not known.
    Unknown,
}

/// Expands `~`, `~/rest` and `~\rest` against `home`; `None` when `text` does
/// not start that way (`~user/...` is left alone). Trailing separators of the
/// home are dropped before joining with `\` when the home holds one, `/`
/// otherwise.
fn expand_tilde(text: &str, home: Option<&str>) -> Option<Tilde> {
    let rest = if text == "~" {
        ""
    } else {
        text.strip_prefix("~/")
            .or_else(|| text.strip_prefix("~\\"))?
    };
    let Some(home) = home else {
        return Some(Tilde::Unknown);
    };
    let trimmed = home.trim_end_matches(['/', '\\']);
    if rest.is_empty() {
        // A root home (`/`, `C:\`) keeps its separator.
        let base = if trimmed.is_empty() || trimmed.ends_with(':') {
            home
        } else {
            trimmed
        };
        return Some(Tilde::Expanded(base.to_string()));
    }
    let sep = if home.contains('\\') { '\\' } else { '/' };
    Some(Tilde::Expanded(format!("{trimmed}{sep}{rest}")))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    Missing,
    Dir { package: bool },
    File { binary: bool },
}

/// What `probe` found, and where: `path` is the canonical path (symlinks
/// resolved, see [`canonical_link_path`]) that `classify`, the confirmation
/// and the opener must use, or the probed path itself when it is `Missing`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probed {
    pub path: PathBuf,
    pub probe: Probe,
}

/// Blocking filesystem look; call it only from the probe thread.
/// `is_package` is the macOS bundle test (other OSes pass one returning
/// false); it and everything else judge the canonical path, never a link.
/// An existing file that cannot be read (permission denied etc.), or one that
/// resolves somewhere refused, reports `Missing`. A non-regular file (FIFO,
/// device) is never opened: it reports `File { binary: true }`.
pub fn probe(path: &Path, is_package: fn(&Path) -> bool) -> Probed {
    let Some(real) = canonical_link_path(path) else {
        return Probed {
            path: path.to_path_buf(),
            probe: Probe::Missing,
        };
    };
    let found = probe_canonical(&real, is_package);
    Probed {
        path: real,
        probe: found,
    }
}

fn probe_canonical(path: &Path, is_package: fn(&Path) -> bool) -> Probe {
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

/// `path` must be the canonical path `probe` returned.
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
        DocumentKind::Markdown | DocumentKind::Pdf => LinkAction::Viewer {
            path: path.to_path_buf(),
            line,
        },
        // 5. image (including `.svg`) and Mermaid diagrams: no lines, so the line is dropped
        DocumentKind::Image | DocumentKind::Mermaid => LinkAction::Viewer {
            path: path.to_path_buf(),
            line: None,
        },
        // 6. text source (scripts are only shown, never run)
        DocumentKind::Code if !binary => LinkAction::Viewer {
            path: path.to_path_buf(),
            line,
        },
        // 7. allowlisted binary
        DocumentKind::Code if allowlisted(path) => LinkAction::Confirm {
            kind: ExternalKind::File,
            target: shown,
        },
        // 8. everything else
        DocumentKind::Code => LinkAction::Refuse {
            reason: RefuseReason::Unsupported,
            shown,
        },
    }
}

#[cfg(test)]
mod tilde_tests;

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
        let got = resolve_link_path("docs/a.md", Some(CWD), None, None, false).unwrap();
        assert_eq!(got, Path::new(CWD).join("docs").join("a.md"));
    }

    #[test]
    fn relative_path_without_a_cwd_is_not_resolved() {
        assert_eq!(
            resolve_link_path("docs/a.md", None, None, None, false),
            None
        );
    }

    #[test]
    fn text_with_control_characters_is_not_resolved() {
        for text in ["a\u{1b}b.md", "a\tb.md", "a\u{9b}b.md"] {
            assert_eq!(resolve_link_path(text, Some(CWD), None, None, false), None);
        }
    }

    #[test]
    fn wsl_paths_need_a_distro() {
        assert_eq!(
            resolve_link_path("/home/u/a.md", Some("/home/u"), None, None, true),
            None
        );
        let want = Some(PathBuf::from(r"\\wsl.localhost\Ubuntu\home\u\a.md"));
        assert_eq!(
            resolve_link_path("a.md", Some("/home/u"), None, Some("Ubuntu"), true),
            want
        );
        assert_eq!(
            resolve_link_path("/home/u/a.md", Some("/home/u"), None, Some("Ubuntu"), true),
            want
        );
        assert_eq!(
            resolve_link_path("a.md", None, None, Some("Ubuntu"), true),
            None
        );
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
                resolve_link_path(text, Some(CWD), None, None, false),
                None,
                "{text}"
            );
        }
        assert_eq!(
            resolve_link_path("a.md", Some(r"\\host\share"), None, None, false),
            None
        );
        assert_eq!(
            resolve_link_path("a.md", Some("//host/share"), None, None, false),
            None
        );
    }

    #[test]
    fn wsl_unc_paths_are_still_resolved() {
        for text in [r"\\wsl.localhost\Ubuntu\home\u\a.md", r"\\WSL$\Ubuntu\a.md"] {
            assert_eq!(
                resolve_link_path(text, Some(CWD), None, None, false),
                Some(PathBuf::from(text)),
                "{text}"
            );
        }
    }

    #[test]
    fn nt_object_manager_prefixes_are_not_resolved() {
        // `\??\UNC\h\s` reaches the object manager as SMB on Windows.
        for text in [r"\??\UNC\h\s\a.md", "/??/C:/x", r"\??/C:\x", r"/??\UNC\h\s"] {
            assert_eq!(
                resolve_link_path(text, Some(CWD), None, None, false),
                None,
                "{text}"
            );
        }
        // A drive-less cwd joined with such text must not slip through.
        assert_eq!(
            resolve_link_path(r"\??\UNC\h\s\a.md", Some("/x"), None, None, false),
            None
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_drive_less_cwd_is_unknown_on_windows() {
        // An OSC 7 `file:///x` cwd has no drive: relative text resolves to nothing.
        assert_eq!(
            resolve_link_path("a.md", Some("/x"), None, None, false),
            None
        );
        assert_eq!(
            resolve_link_path(r"x\a.md", Some(r"\x"), None, None, false),
            None
        );
        // A drive-relative path is not absolute either.
        assert_eq!(
            resolve_link_path("C:a.md", Some(CWD), None, None, false),
            None
        );
        // A root-relative path takes the cwd's drive.
        assert_eq!(
            resolve_link_path(r"\docs\a.md", Some(CWD), None, None, false),
            Some(PathBuf::from(r"C:\docs\a.md"))
        );
    }

    #[test]
    fn text_with_bidi_or_format_characters_is_not_resolved() {
        for c in [
            '\u{200B}', '\u{200F}', '\u{202A}', '\u{202E}', '\u{2060}', '\u{2064}', '\u{2066}',
            '\u{2069}', '\u{FEFF}',
        ] {
            let text = format!("docs/a{c}b.md");
            assert_eq!(
                resolve_link_path(&text, Some(CWD), None, None, false),
                None,
                "{:?}",
                c
            );
            assert!(has_hidden_format_char(&text));
        }
        assert!(!has_hidden_format_char("docs/東京.md"));
    }

    #[test]
    fn the_hidden_character_set_is_one_source_for_links_and_web_urls() {
        // The Arabic letter mark and the line / paragraph separators hide
        // text in both checks; the web check adds only control characters.
        for c in ['\u{061C}', '\u{2028}', '\u{2029}', '\u{180E}', '\u{E0041}'] {
            assert!(is_hidden_format_char(c), "{c:?}");
            assert!(has_hidden_format_char(&format!("a{c}b")), "{c:?}");
            assert!(crate::web::is_hidden_char(c), "{c:?}");
        }
        assert!(crate::web::is_hidden_char('\u{0007}'));
        assert!(!is_hidden_format_char('\u{0007}'));
        assert!(!is_hidden_format_char('東'));
    }

    #[test]
    fn macos_autofs_paths_are_not_resolved() {
        for text in [
            "/net/host/a.md",
            "/Network/Servers/h/a.md",
            "/NET/host/a.md",
            "/net",
            "/./net/host/a.md",
            "/Users/../net/host/a.md",
            "../../net/host/a.md",
        ] {
            assert_eq!(
                resolve_link_path(text, Some("/Users/test"), None, None, false),
                None,
                "{text}"
            );
        }
        assert!(!link_path_shape_ok("/./net/host/a.md"));
        assert!(!link_path_shape_ok("/Users/../net/host/a.md"));
        assert!(resolve_link_path("a.md", Some("/net/host"), None, None, false).is_none());
        // Only the top-level directories count.
        #[cfg(not(windows))]
        assert_eq!(
            resolve_link_path("/w/net/a.md", Some("/w"), None, None, false),
            Some(PathBuf::from("/w/net/a.md"))
        );
    }

    #[test]
    fn verbatim_canonical_paths_are_made_plain_or_refused() {
        assert_eq!(
            plain_canonical(r"\\?\C:\w\a.md").as_deref(),
            Some(r"C:\w\a.md")
        );
        assert_eq!(
            plain_canonical(r"\\?\UNC\wsl.localhost\Ubuntu\a.md").as_deref(),
            Some(r"\\wsl.localhost\Ubuntu\a.md")
        );
        assert_eq!(
            plain_canonical(r"\\?\UNC\evil\share\a.md").as_deref(),
            Some(r"\\evil\share\a.md")
        );
        assert_eq!(plain_canonical(r"\\?\GLOBALROOT\Device\X"), None);
        assert_eq!(plain_canonical(r"\\?\日本"), None);
        assert_eq!(plain_canonical("/w/a.md").as_deref(), Some("/w/a.md"));
        // After the strip a UNC target is still refused, a WSL one is not.
        assert!(!link_path_shape_ok(r"\\evil\share\a.md"));
        assert!(link_path_shape_ok(r"\\wsl.localhost\Ubuntu\a.md"));
    }

    #[test]
    fn classify_images_open_in_the_viewer_without_a_line() {
        for (name, binary) in [
            ("a.png", true),
            ("a.svg", false),
            ("a.SVG", true),
            ("a.webp", true),
        ] {
            assert_eq!(
                classify(Path::new(name), &Probe::File { binary }, Some(3)),
                LinkAction::Viewer {
                    path: PathBuf::from(name),
                    line: None
                },
                "{name}"
            );
        }
    }

    /// Makes `link -> target`; `false` when this host does not allow it
    /// (Windows without the symlink privilege / developer mode).
    fn symlink(target: &Path, link: &Path, dir: bool) -> bool {
        #[cfg(unix)]
        let made = {
            let _ = dir;
            std::os::unix::fs::symlink(target, link)
        };
        #[cfg(windows)]
        let made = if dir {
            std::os::windows::fs::symlink_dir(target, link)
        } else {
            std::os::windows::fs::symlink_file(target, link)
        };
        match made {
            Ok(()) => true,
            Err(e) => {
                eprintln!("skipped: cannot create a symlink here ({e})");
                false
            }
        }
    }

    #[test]
    fn a_symlink_is_probed_and_classified_by_its_target() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::write(p.join("payload"), b"\xcf\xfa\xed\xfe\0\0binary").unwrap();
        std::fs::write(p.join("real.mp4"), b"\0\0\0\x18ftypmp42").unwrap();
        if !symlink(&p.join("payload"), &p.join("demo.mp4"), false)
            || !symlink(&p.join("real.mp4"), &p.join("clip.bin"), false)
        {
            return;
        }
        let got = probe(&p.join("demo.mp4"), no_pkg);
        let payload = canonical_link_path(&p.join("payload")).unwrap();
        assert_eq!(got.path, payload);
        assert_eq!(got.probe, Probe::File { binary: true });
        assert_eq!(
            classify(&got.path, &got.probe, None),
            LinkAction::Refuse {
                reason: RefuseReason::Unsupported,
                shown: payload.display().to_string()
            }
        );
        // The target decides both ways: an allowlisted target behind any name.
        let got = probe(&p.join("clip.bin"), no_pkg);
        let real = canonical_link_path(&p.join("real.mp4")).unwrap();
        assert_eq!(
            classify(&got.path, &got.probe, None),
            LinkAction::Confirm {
                kind: ExternalKind::File,
                target: real.display().to_string()
            }
        );
    }

    #[test]
    fn a_symlink_pointing_to_unc_or_autofs_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let unc_target = Path::new(r"\\evil\share\file.txt");
        let autofs_target = Path::new("/net/evil/file.txt");
        let link_unc = p.join("link_unc");
        let link_autofs = p.join("link_autofs");
        let link_chain = p.join("link_chain");

        if symlink(unc_target, &link_unc, false) {
            assert_eq!(canonical_link_path(&link_unc), None, "link_unc");
            assert_eq!(probe(&link_unc, no_pkg).probe, Probe::Missing);
        }
        if symlink(autofs_target, &link_autofs, false) {
            assert_eq!(canonical_link_path(&link_autofs), None, "link_autofs");
            assert_eq!(probe(&link_autofs, no_pkg).probe, Probe::Missing);
        }
        if symlink(&link_unc, &link_chain, false) {
            assert_eq!(canonical_link_path(&link_chain), None, "link_chain");
            assert_eq!(probe(&link_chain, no_pkg).probe, Probe::Missing);
        }
    }

    #[test]
    fn a_symlink_loop_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let link_a = p.join("loop_a");
        let link_b = p.join("loop_b");
        if symlink(&link_b, &link_a, false) && symlink(&link_a, &link_b, false) {
            assert_eq!(canonical_link_path(&link_a), None);
            assert_eq!(probe(&link_a, no_pkg).probe, Probe::Missing);
        }
    }

    #[test]
    fn a_symlink_to_a_package_directory_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::create_dir(p.join("Evil.app")).unwrap();
        if !symlink(&p.join("Evil.app"), &p.join("docs"), true) {
            return;
        }
        fn app_ext(path: &Path) -> bool {
            path.extension().is_some_and(|e| e == "app")
        }
        let got = probe(&p.join("docs"), app_ext);
        assert_eq!(got.probe, Probe::Dir { package: true });
        assert!(got.path.ends_with("Evil.app"), "{}", got.path.display());
        assert!(matches!(
            classify(&got.path, &got.probe, None),
            LinkAction::Refuse {
                reason: RefuseReason::Unsupported,
                ..
            }
        ));
    }

    #[test]
    fn probe_returns_the_canonical_path_and_keeps_a_missing_one() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("d")).unwrap();
        std::fs::write(dir.path().join("t.txt"), b"abc").unwrap();
        let dotted = dir.path().join("d").join("..").join("t.txt");
        let got = probe(&dotted, no_pkg);
        assert_eq!(
            got.path,
            canonical_link_path(&dir.path().join("t.txt")).unwrap()
        );
        assert!(!got.path.to_string_lossy().starts_with(r"\\?\"));
        let missing = dir.path().join("nope.md");
        assert_eq!(
            probe(&missing, no_pkg),
            Probed {
                path: missing.clone(),
                probe: Probe::Missing
            }
        );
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
        assert_eq!(probe(&p.join("nope"), no_pkg).probe, Probe::Missing);
        assert_eq!(probe(p, no_pkg).probe, Probe::Dir { package: false });
        assert_eq!(probe(p, |_| true).probe, Probe::Dir { package: true });
        assert_eq!(
            probe(&p.join("t.txt"), no_pkg).probe,
            Probe::File { binary: false }
        );
        assert_eq!(
            probe(&p.join("b.bin"), no_pkg).probe,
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
            probe(&dir.path().join("late.txt"), no_pkg).probe,
            Probe::File { binary: false }
        );
    }
}
