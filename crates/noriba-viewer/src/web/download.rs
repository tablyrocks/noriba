//! Download file-name rules for the in-app browser (#169): a suggested name
//! from the network is untrusted, so it is reduced to a plain file name that
//! behaves the same on Windows and macOS. Pure Rust.

use std::path::{Path, PathBuf};

use crate::link::has_hidden_format_char;

/// Last extensions that run or install something when opened. Matching is
/// case-insensitive; the check is against the sanitized name.
pub const EXECUTABLE_EXTENSIONS: &[&str] = &[
    "exe",
    "msi",
    "msix",
    "msixbundle",
    "appx",
    "appxbundle",
    "bat",
    "cmd",
    "com",
    "ps1",
    "psm1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "hta",
    "lnk",
    "scr",
    "pif",
    "cpl",
    "jar",
    "reg",
    "url",
    "app",
    "pkg",
    "mpkg",
    "dmg",
    "command",
    "terminal",
    "tool",
    "sh",
    "workflow",
    "webloc",
];

const RESERVED_STEMS: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Reduce a suggested file name to a safe plain name. Never empty: falls
/// back to `"download"`.
pub fn sanitize_file_name(suggested: &str) -> String {
    // Only what follows the last path separator or drive colon.
    let base = suggested
        .rsplit(['/', '\\', ':'])
        .next()
        .unwrap_or_default();
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !has_hidden_format_char(c.encode_utf8(&mut [0; 4])))
        .collect();
    let cleaned = cleaned
        .trim_start_matches('.')
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    if cleaned.is_empty() {
        return "download".to_owned();
    }
    let stem = cleaned.split('.').next().unwrap_or_default();
    if RESERVED_STEMS.iter().any(|r| r.eq_ignore_ascii_case(stem)) {
        format!("_{cleaned}")
    } else {
        cleaned.to_owned()
    }
}

/// True when the last extension of an already sanitized name is in
/// [`EXECUTABLE_EXTENSIONS`].
pub fn is_executable(sanitized: &str) -> bool {
    match sanitized.rsplit_once('.') {
        Some((_, ext)) => EXECUTABLE_EXTENSIONS
            .iter()
            .any(|e| e.eq_ignore_ascii_case(ext)),
        None => false,
    }
}

/// `dir/name`, or `dir/stem (N).ext` with the smallest `N >= 1` that
/// `exists` does not report as taken.
pub fn unique_path(dir: &Path, name: &str, exists: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(name);
    if !exists(&first) {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    (1u32..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !exists(p))
        .expect("an unbounded counter always finds a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_separators_dots_controls_bidi_and_reserved_names() {
        for (raw, want) in [
            ("../../etc/passwd", "passwd"),
            ("..\\..\\a.txt", "a.txt"),
            (".bashrc", "bashrc"),
            ("a.exe.", "a.exe"),
            ("a.exe . ", "a.exe"),
            ("re\u{202E}fdp.exe", "refdp.exe"),
            ("a\u{0}b\u{1f}.pdf", "ab.pdf"),
            ("CON", "_CON"),
            ("nul.txt", "_nul.txt"),
            ("COM1.log", "_COM1.log"),
            ("", "download"),
            ("...", "download"),
            ("C:report.pdf", "report.pdf"),
        ] {
            assert_eq!(sanitize_file_name(raw), want, "{raw:?}");
        }
    }

    #[test]
    fn executable_types_are_matched_case_insensitively_after_sanitizing() {
        assert!(is_executable(&sanitize_file_name("Setup.EXE.")));
        assert!(is_executable("tool.Command") && is_executable("x.dmg") && is_executable("y.ps1"));
        assert!(!is_executable("report.pdf") && !is_executable("exe"));
    }

    #[test]
    fn unique_path_appends_a_number_before_the_extension() {
        let taken = |p: &Path| {
            matches!(
                p.file_name().unwrap().to_str().unwrap(),
                "a.pdf" | "a (1).pdf"
            )
        };
        assert_eq!(
            unique_path(Path::new("D"), "a.pdf", taken),
            Path::new("D").join("a (2).pdf")
        );
        assert_eq!(
            unique_path(Path::new("D"), "b", |_| false),
            Path::new("D").join("b")
        );
    }
}
