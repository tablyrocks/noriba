//! File-drop payload formatting for v0.3.5 external drag & drop.
//!
//! Pure-Rust module — no Win32 dependency, testable on any target.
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

/// Assemble the drop payload sent to the PTY. Each path is optionally
/// WSL-translated, then quote-wrapped if it contains whitespace, then
/// space-joined. No trailing newline / CR — a drop is a paste, not a
/// command execution.
pub(crate) fn format_drop_payload(paths: &[PathBuf], translate_wsl: bool) -> String {
    paths
        .iter()
        .map(|p| {
            let s = p.to_string_lossy().into_owned();
            let s = if translate_wsl {
                windows_to_wsl_path(&s)
            } else {
                s
            };
            quote_if_needed(&s)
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
        assert_eq!(format_drop_payload(&paths, false), "foo.txt");
    }

    #[test]
    fn payload_single_path_with_space_is_quoted() {
        let paths = vec![PathBuf::from("foo bar.txt")];
        assert_eq!(format_drop_payload(&paths, false), "\"foo bar.txt\"");
    }

    #[test]
    fn payload_multiple_paths_join_with_space_and_quote_as_needed() {
        let paths = vec![
            PathBuf::from("a.txt"),
            PathBuf::from("b c.txt"),
            PathBuf::from("d.txt"),
        ];
        assert_eq!(
            format_drop_payload(&paths, false),
            "a.txt \"b c.txt\" d.txt"
        );
    }

    #[test]
    fn payload_empty_input_returns_empty_string() {
        let paths: Vec<PathBuf> = Vec::new();
        assert_eq!(format_drop_payload(&paths, false), "");
    }

    #[test]
    fn payload_translate_wsl_true_maps_all_windows_paths() {
        let paths = vec![PathBuf::from("C:\\a.txt"), PathBuf::from("D:\\dir\\b.txt")];
        assert_eq!(
            format_drop_payload(&paths, true),
            "/mnt/c/a.txt /mnt/d/dir/b.txt"
        );
    }

    #[test]
    fn payload_translate_wsl_false_leaves_windows_paths_verbatim() {
        let paths = vec![PathBuf::from("C:\\a.txt")];
        assert_eq!(format_drop_payload(&paths, false), "C:\\a.txt");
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
}
