//! File-drop payload formatting for v0.3.5 external drag & drop, with the
//! v0.5.0-mac.4 POSIX quoting used on macOS (spec §4-2).
//!
//! Pure-Rust module — no Win32 / AppKit dependency, testable on any target.
//! Called from `App::on_drop_files` after gate checks pass.

use std::path::PathBuf;

use noriba_config::settings::DragDropSettings;
use noriba_gallery::primitives::Rect;

use crate::state::shell_choice::ShellChoice;

/// Convert a Windows path like `C:\Users\yoichiro\foo.txt` to the WSL
/// mount-point form `/mnt/c/Users/yoichiro/foo.txt`. Case-insensitive
/// on the drive letter (both `C:` and `c:` -> `/mnt/c`).
///
/// Returns the original string verbatim when:
/// - path is empty
/// - path has no drive letter prefix (already POSIX-style, UNC, or malformed)
/// - drive letter is non-alphabetic
pub(crate) fn windows_to_wsl_path(win: &str) -> String {
    let bytes = win.as_bytes();
    if bytes.len() < 3 || bytes[1] != b':' || !bytes[0].is_ascii_alphabetic() {
        return win.to_string();
    }
    let drive = (bytes[0] as char).to_ascii_lowercase();
    let rest = win[2..].replace('\\', "/");
    let rest = if rest.starts_with('/') {
        rest
    } else {
        format!("/{}", rest)
    };
    format!("/mnt/{}{}", drive, rest)
}

/// Wrap `path` in double quotes if it contains any character that a
/// POSIX or PowerShell tokenizer would split on. Currently: space, tab.
/// Existing double quotes inside the path are backslash-escaped.
pub(crate) fn quote_if_needed(path: &str) -> String {
    if path.chars().any(|c| c == ' ' || c == '\t') {
        let escaped = path.replace('"', "\\\"");
        format!("\"{}\"", escaped)
    } else {
        path.to_string()
    }
}

/// How dropped paths are quoted for the shell (v0.5.0-mac.4 spec §4-2).
/// Only [`DropQuoting::current`] depends on the target OS; both variants
/// are formatted — and tested — on every OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropQuoting {
    /// The v0.3.5 Windows behavior: a path containing whitespace is wrapped
    /// in double quotes (`quote_if_needed`). Byte-identical to v0.4.x.
    WindowsQuote,
    /// macOS (Terminal.app / iTerm2 style): shell metacharacters are
    /// backslash-escaped; a path containing a control character uses the
    /// single-quote form instead (`posix_quote`).
    PosixBackslash,
}

impl DropQuoting {
    /// The quoting for the OS noriba runs on.
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::WindowsQuote
        } else {
            Self::PosixBackslash
        }
    }

    fn quote(self, path: &str) -> String {
        match self {
            Self::WindowsQuote => quote_if_needed(path),
            Self::PosixBackslash => posix_quote(path),
        }
    }
}

/// Characters `posix_quote` backslash-escapes: blanks plus every character
/// a POSIX shell / zsh treats as a quote, expansion, glob or operator
/// anywhere in a word. `~ # =` are only special at the start of a word and
/// a dropped path is absolute, so they are left alone (spec §4-2).
const POSIX_ESCAPED: [char; 21] = [
    ' ', '\t', '\\', '\'', '"', '$', '`', '!', '&', '(', ')', ';', '|', '<', '>', '*', '?', '[',
    ']', '{', '}',
];

/// Quote `path` for a POSIX shell: each `POSIX_ESCAPED` character gets a
/// backslash prefix. A path containing any other control character
/// (newline, CR, ESC, DEL, C1 …) is instead wrapped in single quotes with
/// `'` rewritten to `'\''`, since a backslash-newline would be read as a
/// line continuation and drop the newline.
pub(crate) fn posix_quote(path: &str) -> String {
    if path.chars().any(|c| c.is_control() && c != '\t') {
        return format!("'{}'", path.replace('\'', "'\\''"));
    }
    let mut out = String::with_capacity(path.len() + 8);
    for c in path.chars() {
        if POSIX_ESCAPED.contains(&c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Assemble the drop payload sent to the PTY. Each path is optionally
/// WSL-translated, then quoted per `quoting`, then space-joined. No
/// trailing newline / CR — a drop is a paste, not a command execution.
///
/// `translate_wsl` only applies to `WindowsQuote`: a `PosixBackslash`
/// (macOS) drop never targets WSL, so `wsl_translate_paths` is ignored
/// there (spec §4-2).
pub(crate) fn format_drop_payload(
    paths: &[PathBuf],
    translate_wsl: bool,
    quoting: DropQuoting,
) -> String {
    let translate_wsl = translate_wsl && quoting == DropQuoting::WindowsQuote;
    paths
        .iter()
        .map(|p| {
            let s = p.to_string_lossy().into_owned();
            let s = if translate_wsl {
                windows_to_wsl_path(&s)
            } else {
                s
            };
            quoting.quote(&s)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Outcome of the v0.3.5 file-drop gate. `Ignore` carries a
/// `&'static str` reason for `tracing::debug!`. `Send` carries
/// whether the payload should be WSL-translated before being sent.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DropDecision {
    Ignore(&'static str),
    Send { translate_wsl: bool },
}

/// Pure gate-decision function. Extracted so `App::on_drop_files` can
/// be tested end-to-end without a real HWND — all seven gate cases
/// are exercisable directly on any target.
pub(crate) fn decide_drop_action(
    modal_open: bool,
    active_shell: Option<&ShellChoice>,
    body_rect: Option<Rect>,
    drop_dip: (f32, f32),
    settings: &DragDropSettings,
) -> DropDecision {
    if modal_open {
        return DropDecision::Ignore("modal_open");
    }
    let Some(shell) = active_shell else {
        return DropDecision::Ignore("no_active_terminal");
    };
    let Some(rect) = body_rect else {
        return DropDecision::Ignore("no_main_terminal");
    };
    if !rect.contains(drop_dip.0, drop_dip.1) {
        return DropDecision::Ignore("outside_main_terminal");
    }
    DropDecision::Send {
        translate_wsl: settings.wsl_translate_paths && shell.is_wsl(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- windows_to_wsl_path ---

    #[test]
    fn wsl_path_translates_uppercase_drive() {
        assert_eq!(
            windows_to_wsl_path("C:\\Users\\yoichiro\\foo.txt"),
            "/mnt/c/Users/yoichiro/foo.txt"
        );
    }

    #[test]
    fn wsl_path_translates_lowercase_drive() {
        assert_eq!(windows_to_wsl_path("c:\\foo"), "/mnt/c/foo");
    }

    #[test]
    fn wsl_path_preserves_non_ascii_segments() {
        assert_eq!(
            windows_to_wsl_path("D:\\Projects\\日本語.txt"),
            "/mnt/d/Projects/日本語.txt"
        );
    }

    #[test]
    fn wsl_path_adds_leading_slash_when_missing() {
        // `C:foo` has no separator after the drive — insert one.
        assert_eq!(windows_to_wsl_path("C:foo"), "/mnt/c/foo");
    }

    #[test]
    fn wsl_path_empty_string_returns_empty() {
        assert_eq!(windows_to_wsl_path(""), "");
    }

    #[test]
    fn wsl_path_unc_passes_through_verbatim() {
        assert_eq!(
            windows_to_wsl_path("\\\\server\\share\\x"),
            "\\\\server\\share\\x"
        );
    }

    #[test]
    fn wsl_path_posix_input_returns_verbatim() {
        assert_eq!(windows_to_wsl_path("/tmp/foo"), "/tmp/foo");
    }

    #[test]
    fn wsl_path_non_alpha_drive_returns_verbatim() {
        assert_eq!(windows_to_wsl_path("1:\\foo"), "1:\\foo");
    }

    // --- quote_if_needed ---

    #[test]
    fn quote_leaves_plain_path_untouched() {
        assert_eq!(quote_if_needed("foo.txt"), "foo.txt");
    }

    #[test]
    fn quote_wraps_path_with_space() {
        assert_eq!(quote_if_needed("foo bar.txt"), "\"foo bar.txt\"");
    }

    #[test]
    fn quote_wraps_path_with_tab() {
        assert_eq!(quote_if_needed("foo\tbar"), "\"foo\tbar\"");
    }

    #[test]
    fn quote_leaves_embedded_quote_alone_when_no_whitespace() {
        // Without whitespace we don't wrap, so we don't escape either.
        assert_eq!(quote_if_needed("foo\"bar"), "foo\"bar");
    }

    #[test]
    fn quote_wraps_and_escapes_when_space_and_quote_both_present() {
        assert_eq!(quote_if_needed("a b\"c"), "\"a b\\\"c\"");
    }

    // --- format_drop_payload ---

    #[test]
    fn payload_single_path_no_whitespace_is_verbatim() {
        let paths = vec![PathBuf::from("foo.txt")];
        assert_eq!(
            format_drop_payload(&paths, false, DropQuoting::WindowsQuote),
            "foo.txt"
        );
    }

    #[test]
    fn payload_single_path_with_space_is_quoted() {
        let paths = vec![PathBuf::from("foo bar.txt")];
        assert_eq!(
            format_drop_payload(&paths, false, DropQuoting::WindowsQuote),
            "\"foo bar.txt\""
        );
    }

    #[test]
    fn payload_multiple_paths_join_with_space_and_quote_as_needed() {
        let paths = vec![
            PathBuf::from("a.txt"),
            PathBuf::from("b c.txt"),
            PathBuf::from("d.txt"),
        ];
        assert_eq!(
            format_drop_payload(&paths, false, DropQuoting::WindowsQuote),
            "a.txt \"b c.txt\" d.txt"
        );
    }

    #[test]
    fn payload_empty_input_returns_empty_string() {
        let paths: Vec<PathBuf> = Vec::new();
        assert_eq!(
            format_drop_payload(&paths, false, DropQuoting::WindowsQuote),
            ""
        );
    }

    #[test]
    fn payload_translate_wsl_true_maps_all_windows_paths() {
        let paths = vec![PathBuf::from("C:\\a.txt"), PathBuf::from("D:\\dir\\b.txt")];
        assert_eq!(
            format_drop_payload(&paths, true, DropQuoting::WindowsQuote),
            "/mnt/c/a.txt /mnt/d/dir/b.txt"
        );
    }

    #[test]
    fn payload_translate_wsl_false_leaves_windows_paths_verbatim() {
        let paths = vec![PathBuf::from("C:\\a.txt")];
        assert_eq!(
            format_drop_payload(&paths, false, DropQuoting::WindowsQuote),
            "C:\\a.txt"
        );
    }

    // --- decide_drop_action ---

    use crate::state::shell_choice::ShellChoice;
    use noriba_config::settings::DragDropSettings;
    use noriba_gallery::primitives::Rect;

    fn body() -> Rect {
        Rect::new(10.0, 10.0, 100.0, 100.0)
    }

    fn settings(on: bool) -> DragDropSettings {
        DragDropSettings {
            wsl_translate_paths: on,
        }
    }

    #[test]
    fn decide_ignores_when_modal_open() {
        let d = decide_drop_action(
            true,
            Some(&ShellChoice::PowerShell5),
            Some(body()),
            (50.0, 50.0),
            &settings(false),
        );
        assert_eq!(d, DropDecision::Ignore("modal_open"));
    }

    #[test]
    fn decide_ignores_when_no_active_terminal() {
        let d = decide_drop_action(false, None, Some(body()), (50.0, 50.0), &settings(false));
        assert_eq!(d, DropDecision::Ignore("no_active_terminal"));
    }

    #[test]
    fn decide_ignores_when_no_body_rect() {
        let d = decide_drop_action(
            false,
            Some(&ShellChoice::PowerShell5),
            None,
            (50.0, 50.0),
            &settings(false),
        );
        assert_eq!(d, DropDecision::Ignore("no_main_terminal"));
    }

    #[test]
    fn decide_ignores_when_drop_outside_body_rect() {
        // (5, 5) is above/left of the rect (10, 10, 100, 100).
        let d = decide_drop_action(
            false,
            Some(&ShellChoice::PowerShell5),
            Some(body()),
            (5.0, 5.0),
            &settings(false),
        );
        assert_eq!(d, DropDecision::Ignore("outside_main_terminal"));
    }

    #[test]
    fn decide_sends_without_translation_for_powershell() {
        let d = decide_drop_action(
            false,
            Some(&ShellChoice::PowerShell5),
            Some(body()),
            (50.0, 50.0),
            &settings(true),
        );
        assert_eq!(
            d,
            DropDecision::Send {
                translate_wsl: false
            }
        );
    }

    #[test]
    fn decide_sends_without_translation_for_wsl_when_setting_off() {
        let d = decide_drop_action(
            false,
            Some(&ShellChoice::Wsl { distribution: None }),
            Some(body()),
            (50.0, 50.0),
            &settings(false),
        );
        assert_eq!(
            d,
            DropDecision::Send {
                translate_wsl: false
            }
        );
    }

    #[test]
    fn decide_sends_with_translation_for_wsl_when_setting_on() {
        let d = decide_drop_action(
            false,
            Some(&ShellChoice::Wsl { distribution: None }),
            Some(body()),
            (50.0, 50.0),
            &settings(true),
        );
        assert_eq!(
            d,
            DropDecision::Send {
                translate_wsl: true
            }
        );
    }

    // --- DropQuoting (v0.5.0-mac.4 spec §4-2) ---

    #[test]
    fn drop_quoting_current_matches_target_os() {
        let expected = if cfg!(target_os = "windows") {
            DropQuoting::WindowsQuote
        } else {
            DropQuoting::PosixBackslash
        };
        assert_eq!(DropQuoting::current(), expected);
    }

    /// The exact metacharacter set of spec §4-2, spelled out here rather
    /// than read from the implementation's constant so the test pins the
    /// spec independently.
    const SPEC_ESCAPED: [char; 21] = [
        ' ', '\t', '\\', '\'', '"', '$', '`', '!', '&', '(', ')', ';', '|', '<', '>', '*', '?',
        '[', ']', '{', '}',
    ];

    // --- posix_quote: backslash form ---

    #[test]
    fn posix_leaves_plain_absolute_path_untouched() {
        assert_eq!(
            posix_quote("/Users/yoichiro/foo.txt"),
            "/Users/yoichiro/foo.txt"
        );
    }

    #[test]
    fn posix_escapes_space() {
        assert_eq!(posix_quote("/tmp/my file.txt"), "/tmp/my\\ file.txt");
    }

    #[test]
    fn posix_escapes_consecutive_spaces_individually() {
        assert_eq!(posix_quote("/tmp/a  b"), "/tmp/a\\ \\ b");
    }

    #[test]
    fn posix_escapes_tab_with_backslash_not_quotes() {
        assert_eq!(posix_quote("/tmp/a\tb"), "/tmp/a\\\tb");
    }

    #[test]
    fn posix_escapes_every_spec_metacharacter() {
        for c in SPEC_ESCAPED {
            assert_eq!(
                posix_quote(&format!("/tmp/a{c}b")),
                format!("/tmp/a\\{c}b"),
                "char {c:?} must be backslash-escaped"
            );
        }
    }

    #[test]
    fn posix_escapes_nothing_else_in_printable_ascii() {
        for b in 0x20u8..=0x7e {
            let c = b as char;
            if SPEC_ESCAPED.contains(&c) {
                continue;
            }
            let path = format!("/tmp/a{c}b");
            assert_eq!(posix_quote(&path), path, "char {c:?} must not be escaped");
        }
    }

    #[test]
    fn posix_does_not_escape_word_initial_only_specials() {
        // `~ # =` are only special at the start of a word; a dropped path
        // is absolute (starts with `/`), so they stay as-is (spec §4-2).
        assert_eq!(posix_quote("/tmp/~backup#1=final"), "/tmp/~backup#1=final");
    }

    #[test]
    fn posix_escapes_quotes_and_expansions() {
        assert_eq!(posix_quote("/tmp/it's"), "/tmp/it\\'s");
        assert_eq!(posix_quote("/tmp/say \"hi\""), "/tmp/say\\ \\\"hi\\\"");
        assert_eq!(
            posix_quote("/tmp/$HOME/`id`/!!"),
            "/tmp/\\$HOME/\\`id\\`/\\!\\!"
        );
    }

    #[test]
    fn posix_escapes_backslash_itself() {
        assert_eq!(posix_quote("/tmp/a\\b"), "/tmp/a\\\\b");
    }

    #[test]
    fn posix_escapes_brackets_braces_and_parens() {
        assert_eq!(
            posix_quote("/tmp/[draft] (v2) {x}.md"),
            "/tmp/\\[draft\\]\\ \\(v2\\)\\ \\{x\\}.md"
        );
    }

    #[test]
    fn posix_escapes_glob_and_control_operators() {
        assert_eq!(
            posix_quote("/tmp/a*b?c;d|e&f<g>h"),
            "/tmp/a\\*b\\?c\\;d\\|e\\&f\\<g\\>h"
        );
    }

    #[test]
    fn posix_leaves_japanese_names_untouched() {
        assert_eq!(
            posix_quote("/Users/洋一郎/書類/メモ.txt"),
            "/Users/洋一郎/書類/メモ.txt"
        );
    }

    #[test]
    fn posix_escapes_ascii_space_inside_japanese_name() {
        assert_eq!(
            posix_quote("/Users/洋一郎/新しいフォルダ/議事録 2026.txt"),
            "/Users/洋一郎/新しいフォルダ/議事録\\ 2026.txt"
        );
    }

    #[test]
    fn posix_leaves_ideographic_space_untouched() {
        // U+3000 is not a shell word separator.
        assert_eq!(
            posix_quote("/tmp/全角\u{3000}空白"),
            "/tmp/全角\u{3000}空白"
        );
    }

    #[test]
    fn posix_passes_finder_nfd_names_through_byte_for_byte() {
        // Finder / APFS hand over decomposed (NFD) names: "が" arrives as
        // "か" + U+3099 COMBINING KATAKANA-HIRAGANA VOICED SOUND MARK.
        // No normalization (NFC would be "が"), and the combining mark is
        // neither escaped nor treated as a control character.
        let nfd = "/Users/洋一郎/か\u{3099}くしゅう/テ\u{3099}ータ.txt";
        let quoted = posix_quote(nfd);
        assert_eq!(quoted.as_bytes(), nfd.as_bytes());
        assert!(!quoted.contains('が'), "must not be NFC-composed");
        assert!(
            !quoted.contains("\\\u{3099}"),
            "combining mark must not be escaped"
        );

        // A space next to NFD text is still escaped, the marks untouched.
        assert_eq!(
            posix_quote("/tmp/テ\u{3099}ータ 1.txt"),
            "/tmp/テ\u{3099}ータ\\ 1.txt"
        );

        // Same through the payload path (PathBuf → to_string_lossy).
        let paths = vec![PathBuf::from(nfd)];
        assert_eq!(
            format_drop_payload(&paths, false, DropQuoting::PosixBackslash).as_bytes(),
            nfd.as_bytes()
        );
    }

    // --- posix_quote: single-quote form for control characters ---

    #[test]
    fn posix_single_quotes_path_with_newline() {
        assert_eq!(posix_quote("/tmp/a\nb"), "'/tmp/a\nb'");
    }

    #[test]
    fn posix_single_quote_form_rewrites_embedded_single_quote() {
        assert_eq!(posix_quote("/tmp/it's\nnew"), "'/tmp/it'\\''s\nnew'");
    }

    #[test]
    fn posix_single_quote_form_leaves_metacharacters_bare() {
        assert_eq!(posix_quote("/tmp/$x (1)\n"), "'/tmp/$x (1)\n'");
    }

    #[test]
    fn posix_single_quotes_every_non_tab_control_character() {
        for c in ['\r', '\u{1b}', '\u{7f}', '\u{85}', '\u{1}'] {
            let path = format!("/tmp/a{c}b");
            assert_eq!(posix_quote(&path), format!("'{path}'"), "char {c:?}");
        }
    }

    #[test]
    fn posix_tab_plus_newline_uses_single_quote_form() {
        assert_eq!(posix_quote("/tmp/a\tb\nc"), "'/tmp/a\tb\nc'");
    }

    // --- format_drop_payload with PosixBackslash ---

    #[test]
    fn payload_posix_multiple_paths_join_with_space() {
        let paths = vec![
            PathBuf::from("/a b"),
            PathBuf::from("/c"),
            PathBuf::from("/d(e)"),
        ];
        assert_eq!(
            format_drop_payload(&paths, false, DropQuoting::PosixBackslash),
            "/a\\ b /c /d\\(e\\)"
        );
    }

    #[test]
    fn payload_posix_mixes_backslash_and_single_quote_forms() {
        let paths = vec![
            PathBuf::from("/a b"),
            PathBuf::from("/c\nd"),
            PathBuf::from("/e"),
        ];
        assert_eq!(
            format_drop_payload(&paths, false, DropQuoting::PosixBackslash),
            "/a\\ b '/c\nd' /e"
        );
    }

    #[test]
    fn payload_posix_empty_input_returns_empty_string() {
        let paths: Vec<PathBuf> = Vec::new();
        assert_eq!(
            format_drop_payload(&paths, false, DropQuoting::PosixBackslash),
            ""
        );
    }

    #[test]
    fn payload_posix_ignores_translate_wsl() {
        // macOS never targets WSL: `wsl_translate_paths` is ignored (§4-2).
        let paths = vec![PathBuf::from("C:\\a b.txt")];
        assert_eq!(
            format_drop_payload(&paths, true, DropQuoting::PosixBackslash),
            "C:\\\\a\\ b.txt"
        );
    }

    #[test]
    fn payload_windows_quote_leaves_metacharacters_alone() {
        // Pins v0.3.5 byte-for-byte: WindowsQuote only reacts to whitespace.
        let quoted = vec![PathBuf::from("C:\\it's $x (1).txt")];
        assert_eq!(
            format_drop_payload(&quoted, false, DropQuoting::WindowsQuote),
            "\"C:\\it's $x (1).txt\""
        );
        let bare = vec![PathBuf::from("C:\\a$b&c.txt")];
        assert_eq!(
            format_drop_payload(&bare, false, DropQuoting::WindowsQuote),
            "C:\\a$b&c.txt"
        );
    }

    /// Semantic proof: every PosixBackslash-quoted path is read back by
    /// real shells as exactly one word equal to the original path.
    #[cfg(target_os = "macos")]
    #[test]
    fn payload_posix_round_trips_through_sh_zsh_and_bash() {
        use std::process::Command;

        fn words(shell: &str, flags: &[&str], payload: &str) -> Vec<String> {
            let script = format!("printf '%s\\0' {payload}");
            let out = Command::new(shell)
                .args(flags)
                .arg(&script)
                .output()
                .unwrap_or_else(|e| panic!("spawn {shell}: {e}"));
            assert!(
                out.status.success(),
                "{shell} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout)
                .expect("utf-8 output")
                .split_terminator('\0')
                .map(str::to_owned)
                .collect()
        }

        let mut paths: Vec<String> = SPEC_ESCAPED.iter().map(|c| format!("/tmp/a{c}b")).collect();
        paths.extend([
            "/Users/洋一郎/書類/メモ 2026.txt".to_owned(),
            "/tmp/a~b#c=d%e^f,g@h:i+j".to_owned(),
            "/tmp/line\nbreak's".to_owned(),
            "/tmp/cr\rx".to_owned(),
            "/tmp/esc\u{1b}[0m".to_owned(),
            "/tmp/it's \"q\" $(x) `y` !z".to_owned(),
        ]);
        let bufs: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        let payload = format_drop_payload(&bufs, false, DropQuoting::PosixBackslash);

        assert_eq!(words("/bin/sh", &["-c"], &payload), paths);
        assert_eq!(words("/bin/zsh", &["-f", "-c"], &payload), paths);
        assert_eq!(
            words("/bin/bash", &["--noprofile", "--norc", "-c"], &payload),
            paths
        );
    }
}
