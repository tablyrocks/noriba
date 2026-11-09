//! Tilde expansion of clicked link paths (Issue #107).

use std::path::{Path, PathBuf};

use super::resolve_link_path;

#[cfg(windows)]
const CWD: &str = r"C:\w";
#[cfg(not(windows))]
const CWD: &str = "/w";

#[cfg(windows)]
const HOME: &str = r"C:\Users\test";
#[cfg(not(windows))]
const HOME: &str = "/Users/test";

#[test]
fn tilde_alone_resolves_to_home() {
    assert_eq!(
        resolve_link_path("~", Some(CWD), Some(HOME), None, false),
        Some(PathBuf::from(HOME))
    );
}

#[test]
fn tilde_slash_resolves_against_home() {
    assert_eq!(
        resolve_link_path("~/notes/a.md", Some(CWD), Some(HOME), None, false),
        Some(Path::new(HOME).join("notes").join("a.md"))
    );
    // A trailing separator on the home is not doubled.
    let home_slash = format!("{HOME}/");
    assert_eq!(
        resolve_link_path("~/a.md", Some(CWD), Some(&home_slash), None, false),
        Some(Path::new(HOME).join("a.md"))
    );
    // `..` after the expansion is folded lexically.
    assert_eq!(
        resolve_link_path("~/x/../a.md", Some(CWD), Some(HOME), None, false),
        Some(Path::new(HOME).join("a.md"))
    );
}

#[cfg(windows)]
#[test]
fn tilde_backslash_resolves_against_home() {
    assert_eq!(
        resolve_link_path(
            r"~\notes\a.md",
            Some(CWD),
            Some(r"C:\Users\test"),
            None,
            false
        ),
        Some(PathBuf::from(r"C:\Users\test\notes\a.md"))
    );
    // A home written with `/` still joins.
    assert_eq!(
        resolve_link_path(r"~\a.md", Some(CWD), Some("C:/Users/test"), None, false),
        Some(PathBuf::from(r"C:\Users\test\a.md"))
    );
}

#[test]
fn tilde_without_home_returns_none() {
    for text in ["~", "~/a.md", r"~\a.md"] {
        assert_eq!(
            resolve_link_path(text, Some(CWD), None, None, false),
            None,
            "{text}"
        );
    }
}

#[test]
fn tilde_user_does_not_expand() {
    let got = resolve_link_path("~alice/a.md", Some(CWD), Some(HOME), None, false);
    assert_ne!(got, Some(Path::new(HOME).join("alice").join("a.md")));
    assert_eq!(got, Some(Path::new(CWD).join("~alice").join("a.md")));
}

#[test]
fn tilde_with_a_relative_home_returns_none() {
    // The expansion never falls back to joining the cwd.
    assert_eq!(
        resolve_link_path("~/a.md", Some(CWD), Some("rel/home"), None, false),
        None
    );
}

#[test]
fn tilde_with_an_unc_home_returns_none() {
    for home in [r"\\host\share\u", "//host/share/u"] {
        assert_eq!(
            resolve_link_path("~/a.md", Some(CWD), Some(home), None, false),
            None,
            "{home}"
        );
    }
}

#[test]
fn wsl_tilde_resolves_to_wsl_unc() {
    let want = Some(PathBuf::from(r"\\wsl.localhost\Ubuntu\home\u\a.md"));
    assert_eq!(
        resolve_link_path(
            "~/a.md",
            Some("/home/u"),
            Some("/home/u"),
            Some("Ubuntu"),
            true
        ),
        want
    );
    // The cwd is not needed once the home is known.
    assert_eq!(
        resolve_link_path("~/a.md", None, Some("/home/u/"), Some("Ubuntu"), true),
        want
    );
    assert_eq!(
        resolve_link_path("~", None, Some("/home/u"), Some("Ubuntu"), true),
        Some(PathBuf::from(r"\\wsl.localhost\Ubuntu\home\u"))
    );
}

#[test]
fn wsl_tilde_without_home_returns_none() {
    assert_eq!(
        resolve_link_path("~/a.md", Some("/home/u"), None, Some("Ubuntu"), true),
        None
    );
    // A home that is not a Linux absolute path is unknown too.
    assert_eq!(
        resolve_link_path(
            "~/a.md",
            Some("/home/u"),
            Some("home/u"),
            Some("Ubuntu"),
            true
        ),
        None
    );
}

#[test]
fn tilde_with_bidi_returns_none() {
    assert_eq!(
        resolve_link_path("~/a\u{202E}b.md", Some(CWD), Some(HOME), None, false),
        None
    );
    // A home carrying a hidden or control character is refused as well.
    for home in [format!("{HOME}\u{202E}x"), format!("{HOME}\u{1b}x")] {
        assert_eq!(
            resolve_link_path("~/a.md", Some(CWD), Some(&home), None, false),
            None,
            "{home:?}"
        );
    }
}
