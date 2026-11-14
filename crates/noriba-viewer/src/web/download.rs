//! Download file-name rules for the in-app browser (#169): a suggested name
//! from the network is untrusted, so it is reduced to a plain file name that
//! behaves the same on Windows and macOS. Pure Rust.

use std::path::{Path, PathBuf};

use crate::link::is_hidden_format_char;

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
    // Windows Attachment Manager high-risk types and Chromium's dangerous
    // types: they run code, mount an image or open a shortcut that does.
    "msc",
    "chm",
    "iso",
    "img",
    "vhd",
    "vhdx",
    "appref-ms",
    "settingcontent-ms",
    "library-ms",
    "searchconnector-ms",
    "search-ms",
    "xll",
    "application",
    "scf",
    "inf",
    "msp",
    "mst",
    "gadget",
    "diagcab",
    "xbap",
    "wsc",
    "sct",
    "ws",
    "hlp",
    "website",
    "inetloc",
    "fileloc",
    "afploc",
    "ftploc",
    "scpt",
    "scptd",
    "applescript",
    "mobileconfig",
    "shortcut",
];

/// Device names Windows reserves in every directory, with or without an
/// extension (compared case-insensitively on the stem trimmed of spaces).
const RESERVED_STEMS: &[&str] = &[
    "CON",
    "PRN",
    "AUX",
    "NUL",
    "COM1",
    "COM2",
    "COM3",
    "COM4",
    "COM5",
    "COM6",
    "COM7",
    "COM8",
    "COM9",
    "LPT1",
    "LPT2",
    "LPT3",
    "LPT4",
    "LPT5",
    "LPT6",
    "LPT7",
    "LPT8",
    "LPT9",
    "CONIN$",
    "CONOUT$",
    "COM\u{b9}",
    "COM\u{b2}",
    "COM\u{b3}",
    "LPT\u{b9}",
    "LPT\u{b2}",
    "LPT\u{b3}",
];

/// Longest result, in UTF-16 code units (NTFS) and in UTF-8 bytes (APFS).
const MAX_NAME_UNITS: usize = 255;
/// Longest extension (dot excluded, in chars) that is kept when cutting.
const MAX_KEPT_EXT_CHARS: usize = 16;
/// Attempts [`unique_path`] makes before giving up.
const MAX_UNIQUE_ATTEMPTS: u32 = 10_000;

fn is_reserved(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ');
    RESERVED_STEMS.iter().any(|r| {
        r.chars()
            .flat_map(char::to_uppercase)
            .eq(stem.chars().flat_map(char::to_uppercase))
    })
}

/// Length of `s` in UTF-16 code units and UTF-8 bytes.
fn units(s: &str) -> (usize, usize) {
    (s.encode_utf16().count(), s.len())
}

/// Longest prefix of `s` (on a char boundary) within both budgets.
fn cut_to(s: &str, utf16: usize, utf8: usize) -> &str {
    let (mut u16n, mut u8n) = (0, 0);
    for (i, c) in s.char_indices() {
        u16n += c.len_utf16();
        u8n += c.len_utf8();
        if u16n > utf16 || u8n > utf8 {
            return &s[..i];
        }
    }
    s
}

fn trim_tail(s: &str) -> &str {
    s.trim_end_matches(|c: char| c == '.' || c.is_whitespace())
}

/// Cap `name` at [`MAX_NAME_UNITS`] in both encodings, cutting the stem and
/// keeping a short extension. Never returns an empty stem or a trailing
/// dot / space.
fn cap_length(name: &str) -> String {
    let (u16n, u8n) = units(name);
    if u16n <= MAX_NAME_UNITS && u8n <= MAX_NAME_UNITS {
        return name.to_owned();
    }
    let (stem, dot_ext) = split_short_ext(name);
    fit(stem, "", dot_ext)
}

/// Split off a short extension (with its dot); a long one stays in the stem.
fn split_short_ext(name: &str) -> (&str, &str) {
    match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && e.chars().count() <= MAX_KEPT_EXT_CHARS => {
            (s, &name[s.len()..])
        }
        _ => (name, ""),
    }
}

/// `stem + middle + dot_ext`, with the stem cut (on a char boundary, no
/// trailing dot / space, `"download"` if nothing is left) so the whole fits
/// both budgets. `middle` and `dot_ext` are kept whole.
fn fit(stem: &str, middle: &str, dot_ext: &str) -> String {
    let (m16, m8) = units(middle);
    let (e16, e8) = units(dot_ext);
    let cut = trim_tail(cut_to(
        stem,
        MAX_NAME_UNITS.saturating_sub(m16 + e16),
        MAX_NAME_UNITS.saturating_sub(m8 + e8),
    ));
    let cut = if cut.is_empty() { "download" } else { cut };
    format!("{cut}{middle}{dot_ext}")
}

/// Reduce a suggested file name to a safe plain name. Never empty: falls
/// back to `"download"`. The result is at most 255 UTF-16 code units and
/// 255 UTF-8 bytes.
pub fn sanitize_file_name(suggested: &str) -> String {
    // Only what follows the last path separator.
    let base = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    // ':' (NTFS streams, drive-relative names) and the Windows-invalid
    // characters become '_' on every OS; controls and hidden format
    // characters are dropped.
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !is_hidden_format_char(*c))
        .map(|c| match c {
            ':' | '<' | '>' | '"' | '|' | '?' | '*' => '_',
            c => c,
        })
        .collect();
    let cleaned = trim_tail(cleaned.trim_start_matches('.'));
    if cleaned.is_empty() {
        return "download".to_owned();
    }
    let prefixed = if is_reserved(cleaned) {
        format!("_{cleaned}")
    } else {
        cleaned.to_owned()
    };
    let capped = cap_length(&prefixed);
    // Cutting can expose a reserved stem ("CON   x" -> "CON"); the prefix
    // makes the stem safe and the cap is applied again.
    if is_reserved(&capped) {
        cap_length(&format!("_{capped}"))
    } else {
        capped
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
/// `exists` does not report as taken. Gives up with `None` after 10,000
/// attempts. The stem is cut when needed so the numbered name stays within
/// the 255 UTF-16 unit / 255 UTF-8 byte caps and keeps its extension. The answer is only a hint: the caller must still create the file
/// with `create_new` semantics and retry on a race.
pub fn unique_path(dir: &Path, name: &str, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let first = dir.join(name);
    if !exists(&first) {
        return Some(first);
    }
    let (stem, dot_ext) = split_short_ext(name);
    (1..=MAX_UNIQUE_ATTEMPTS)
        .map(|n| dir.join(fit(stem, &format!(" ({n})"), dot_ext)))
        .find(|p| !exists(p))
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
            ("C:report.pdf", "C_report.pdf"),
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
    fn the_attachment_manager_and_chromium_dangerous_types_are_executable() {
        for name in [
            "invoice.msc",
            "a.chm",
            "d.ISO",
            "d.img",
            "d.vhd",
            "d.vhdx",
            "x.appref-ms",
            "x.settingcontent-ms",
            "x.library-ms",
            "x.searchConnector-ms",
            "x.search-ms",
            "x.xll",
            "x.application",
            "x.scf",
            "x.inf",
            "x.msp",
            "x.mst",
            "x.gadget",
            "x.diagcab",
            "x.xbap",
            "x.wsc",
            "x.sct",
            "x.ws",
            "x.hlp",
            "x.website",
            "x.inetloc",
            "x.fileloc",
            "x.afploc",
            "x.ftploc",
            "x.scpt",
            "x.scptd",
            "x.applescript",
            "x.mobileconfig",
            "x.shortcut",
        ] {
            assert!(is_executable(name), "{name}");
        }
        assert!(!is_executable("notes.txt") && !is_executable("photo.png"));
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
            Some(Path::new("D").join("a (2).pdf"))
        );
        assert_eq!(
            unique_path(Path::new("D"), "b", |_| false),
            Some(Path::new("D").join("b"))
        );
    }

    fn file_name_of(p: &Path) -> String {
        p.file_name().unwrap().to_str().unwrap().to_owned()
    }

    #[test]
    fn unique_path_keeps_a_capped_ascii_name_within_the_caps() {
        let name = sanitize_file_name(&format!("{}.pdf", "a".repeat(400)));
        assert_eq!(name.len(), 255);
        let got = unique_path(Path::new("D"), &name, |p| file_name_of(p) == name).unwrap();
        let got = file_name_of(&got);
        assert_within_caps(&got);
        assert_eq!(got, format!("{} (1).pdf", "a".repeat(247)));
    }

    #[test]
    fn unique_path_keeps_a_capped_multibyte_name_within_the_caps() {
        let name = sanitize_file_name(&format!("{}.txt", "\u{3042}".repeat(200)));
        let taken = |p: &Path| {
            let n = file_name_of(p);
            n == name || n.ends_with(" (1).txt") || n.ends_with(" (2).txt")
        };
        let got = file_name_of(&unique_path(Path::new("D"), &name, taken).unwrap());
        assert_within_caps(&got);
        assert_eq!(got, format!("{} (3).txt", "\u{3042}".repeat(82)));
    }

    #[test]
    fn unique_path_numbers_up_to_the_cap_stay_within_the_caps() {
        let name = sanitize_file_name(&format!("{}.pdf", "a".repeat(400)));
        let taken = |p: &Path| !file_name_of(p).ends_with(" (10000).pdf");
        let got = file_name_of(&unique_path(Path::new("D"), &name, taken).unwrap());
        assert_within_caps(&got);
        assert!(got.ends_with(" (10000).pdf"), "{got:?}");
    }

    #[test]
    fn unique_path_gives_up_after_the_attempt_cap() {
        let calls = std::cell::Cell::new(0u32);
        let always_taken = |_: &Path| {
            calls.set(calls.get() + 1);
            true
        };
        assert_eq!(unique_path(Path::new("D"), "a.pdf", always_taken), None);
        assert_eq!(calls.get(), MAX_UNIQUE_ATTEMPTS + 1);
    }

    #[test]
    fn sanitize_maps_colon_and_windows_invalid_characters() {
        for (raw, want) in [
            ("a.pdf:Zone.Identifier", "a.pdf_Zone.Identifier"),
            ("C:report.pdf", "C_report.pdf"),
            ("Chapter 1: Intro.pdf", "Chapter 1_ Intro.pdf"),
            ("a<b>c\"d|e?f*g.txt", "a_b_c_d_e_f_g.txt"),
            ("dir\\sub/x:y.txt", "x_y.txt"),
        ] {
            assert_eq!(sanitize_file_name(raw), want, "{raw:?}");
        }
    }

    #[test]
    fn sanitize_catches_reserved_names_with_spaces_case_and_extras() {
        for (raw, want) in [
            ("NUL .txt", "_NUL .txt"),
            ("conin$", "_conin$"),
            ("CONOUT$.log", "_CONOUT$.log"),
            ("COM\u{b9}.txt", "_COM\u{b9}.txt"),
            ("lpt\u{b3}", "_lpt\u{b3}"),
            ("Com9", "_Com9"),
            ("COM0.txt", "COM0.txt"),
            ("CONSOLE", "CONSOLE"),
        ] {
            assert_eq!(sanitize_file_name(raw), want, "{raw:?}");
        }
    }

    fn assert_within_caps(name: &str) {
        assert!(name.len() <= 255, "{} bytes", name.len());
        assert!(name.encode_utf16().count() <= 255);
        assert!(!name.is_empty() && !name.starts_with('.'));
        assert!(!name.ends_with('.') && !name.ends_with(' '));
    }

    #[test]
    fn sanitize_caps_length_keeping_a_short_extension() {
        let long = format!("{}.pdf", "a".repeat(400));
        let got = sanitize_file_name(&long);
        assert_within_caps(&got);
        assert!(got.ends_with(".pdf") && got.len() == 255);

        // 3-byte chars: the byte budget bites first, cut on a boundary.
        let cjk = format!("{}.txt", "\u{3042}".repeat(200));
        let got = sanitize_file_name(&cjk);
        assert_within_caps(&got);
        assert_eq!(got, format!("{}.txt", "\u{3042}".repeat(83)));

        // 4-byte chars: surrogate pairs in UTF-16.
        let emoji = format!("{}.png", "\u{1F600}".repeat(200));
        let got = sanitize_file_name(&emoji);
        assert_within_caps(&got);
        assert!(got.ends_with(".png"));
    }

    #[test]
    fn sanitize_caps_length_without_keeping_a_long_extension() {
        let long_ext = format!("a.{}", "b".repeat(400));
        assert_within_caps(&sanitize_file_name(&long_ext));
        let longer = format!("{}.{}", "a".repeat(400), "b".repeat(17));
        assert_within_caps(&sanitize_file_name(&longer));
    }

    #[test]
    fn sanitize_keeps_a_16_char_extension_but_drops_a_17_char_one() {
        let ext16 = "e".repeat(16);
        let got = sanitize_file_name(&format!("{}.{ext16}", "a".repeat(400)));
        assert_within_caps(&got);
        assert!(got.ends_with(&format!(".{ext16}")), "{got:?}");
        assert_eq!(got.len(), 255);

        let ext17 = "e".repeat(17);
        let got = sanitize_file_name(&format!("{}.{ext17}", "a".repeat(400)));
        assert_within_caps(&got);
        assert!(!got.ends_with(&format!(".{ext17}")), "{got:?}");
        assert_eq!(got, "a".repeat(255));
    }

    #[test]
    fn sanitize_cut_never_leaves_an_empty_stem_or_trailing_dot_or_space() {
        let dots = format!("a{}b.pdf", ".".repeat(400));
        assert_within_caps(&sanitize_file_name(&dots));
        let spaces = format!("a{}b.pdf", " ".repeat(400));
        assert_within_caps(&sanitize_file_name(&spaces));
        // The whole cut stem is spaces: fall back to "download", keep ext.
        let blank = format!("{}x.pdf", " ".repeat(300));
        assert_eq!(sanitize_file_name(&blank), "download.pdf");
    }

    #[test]
    fn sanitize_cut_that_exposes_a_reserved_stem_is_prefixed() {
        let raw = format!("CON{}x.txt", " ".repeat(300));
        let got = sanitize_file_name(&raw);
        assert_within_caps(&got);
        assert_eq!(got, "_CON.txt");
    }
}
