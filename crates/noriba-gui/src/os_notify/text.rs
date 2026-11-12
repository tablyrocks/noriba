//! v0.5.2: title / body text of OS notifications (spec §3).

use noriba_gallery::widgets::WaitKind;
use unicode_segmentation::UnicodeSegmentation;

use super::{CommandCompletion, NotificationText};

/// The body for a permission or legacy (kind-less) wait when the agent sent
/// no text or the user hides messages; other kinds use `fallback_body`.
pub const FALLBACK_BODY: &str = "Waiting for input";
/// Longest title / body, in grapheme clusters.
pub const MAX_GRAPHEMES: usize = 200;

/// One clean line: control characters and U+FFFE / U+FFFF (not allowed in
/// XML, so a toast carrying them fails to load) become spaces, whitespace
/// runs one space, trimmed, at most `MAX_GRAPHEMES` (199 + `…` when longer).
pub fn sanitize(raw: &str) -> String {
    let mut line = String::with_capacity(raw.len());
    for ch in raw.chars() {
        let ch = if ch.is_control() || matches!(ch, '\u{FFFE}' | '\u{FFFF}') {
            ' '
        } else {
            ch
        };
        if ch.is_whitespace() {
            if !line.is_empty() && !line.ends_with(' ') {
                line.push(' ');
            }
        } else {
            line.push(ch);
        }
    }
    if line.ends_with(' ') {
        line.pop();
    }
    truncate_graphemes(&line, MAX_GRAPHEMES)
}

/// At most `max` grapheme clusters: `max - 1` and `…` when `s` is longer.
fn truncate_graphemes(s: &str, max: usize) -> String {
    let mut graphemes = s.graphemes(true);
    let head: Vec<&str> = graphemes.by_ref().take(max).collect();
    if graphemes.next().is_none() {
        return s.to_string();
    }
    let mut out = head[..max.saturating_sub(1)].concat();
    out.push('…');
    out
}

/// `<project> / <terminal>`.
pub fn title_for(project: &str, terminal: &str) -> String {
    sanitize(&format!("{project} / {terminal}"))
}

/// The body naming what the agent waits for when it sent no text.
pub fn fallback_body(kind: Option<WaitKind>) -> &'static str {
    match kind {
        None | Some(WaitKind::Permission) => FALLBACK_BODY,
        Some(WaitKind::Question) => "Question",
        Some(WaitKind::Auth) => "Sign-in required",
        Some(WaitKind::Done) => "Turn complete",
        Some(WaitKind::Error) => "Error",
    }
}

/// The agent's body, else its title, else the kind's fallback; always the
/// fallback when `hide_body`.
pub fn body_for(
    text: Option<&NotificationText>,
    kind: Option<WaitKind>,
    hide_body: bool,
) -> String {
    if hide_body {
        return fallback_body(kind).to_string();
    }
    text.into_iter()
        .flat_map(|t| [t.body.as_deref(), t.title.as_deref()])
        .flatten()
        .map(sanitize)
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_body(kind).to_string())
}

/// `<command> finished (<code>) in <n>s`; just "Command finished" when the
/// user hides message bodies (the command line can be sensitive).
pub fn completion_body(done: &CommandCompletion, hide_body: bool) -> String {
    if hide_body {
        return "Command finished".to_string();
    }
    let command = done
        .command
        .as_deref()
        .map(sanitize)
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| "Command".to_string());
    let code = done
        .exit_code
        .map_or_else(|| "?".to_string(), |c| c.to_string());
    // The outcome is the point: only the command is ever cut, never the suffix.
    let suffix = format!(" finished ({code}) in {}s", done.duration_secs);
    let room = MAX_GRAPHEMES.saturating_sub(suffix.graphemes(true).count());
    format!("{}{suffix}", truncate_graphemes(&command, room))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os_notify::NotificationText;

    fn nt(title: Option<&str>, body: Option<&str>) -> NotificationText {
        NotificationText {
            title: title.map(str::to_string),
            body: body.map(str::to_string),
        }
    }

    #[test]
    fn sanitize_collapses_controls_and_caps_graphemes() {
        assert_eq!(
            sanitize("  a\tb\r\n\x1b[31mc\u{85}d\u{7f}  "),
            "a b [31mc d"
        );
        assert_eq!(sanitize("\n\t "), "");
        let long = "x".repeat(250);
        let out = sanitize(&long);
        assert_eq!(out.chars().count(), 200);
        assert!(out.ends_with('…'));
        // A ZWJ family emoji straddling the limit is never cut in half.
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        let s = format!("{}{}{}", "y".repeat(198), family, "zz");
        let out = sanitize(&s);
        assert_eq!(out, format!("{}{}…", "y".repeat(198), family));
        assert_eq!(
            sanitize(&"y".repeat(200)),
            "y".repeat(200),
            "exactly 200 is kept"
        );
    }

    #[test]
    fn sanitize_replaces_xml_forbidden_noncharacters() {
        // A toast whose XML carries U+FFFE / U+FFFF fails `LoadXml` and
        // is dropped whole.
        assert_eq!(sanitize("a\u{FFFE}b\u{FFFF}c"), "a b c");
        assert_eq!(sanitize("\u{FFFF}"), "");
    }

    #[test]
    fn title_is_project_slash_terminal() {
        assert_eq!(title_for("demo", "claude"), "demo / claude");
        assert_eq!(title_for("a\nb", "c"), "a b / c");
    }

    #[test]
    fn body_prefers_body_then_title_then_fallback() {
        assert_eq!(body_for(Some(&nt(Some("T"), Some("B"))), None, false), "B");
        assert_eq!(
            body_for(Some(&nt(Some("T"), Some(" \n "))), None, false),
            "T"
        );
        assert_eq!(body_for(Some(&nt(None, None)), None, false), FALLBACK_BODY);
        assert_eq!(body_for(None, None, false), FALLBACK_BODY);
    }

    #[test]
    fn the_fallback_names_the_kind() {
        use noriba_gallery::widgets::WaitKind as K;
        assert_eq!(fallback_body(None), "Waiting for input");
        assert_eq!(fallback_body(Some(K::Permission)), "Waiting for input");
        assert_eq!(fallback_body(Some(K::Question)), "Question");
        assert_eq!(fallback_body(Some(K::Auth)), "Sign-in required");
        assert_eq!(fallback_body(Some(K::Done)), "Turn complete");
        assert_eq!(fallback_body(Some(K::Error)), "Error");
    }

    fn done(command: Option<&str>, exit_code: Option<i32>) -> CommandCompletion {
        CommandCompletion {
            command: command.map(str::to_string),
            exit_code,
            duration_secs: 12,
        }
    }

    #[test]
    fn completion_body_names_command_code_and_duration() {
        assert_eq!(
            completion_body(&done(Some("make"), Some(0)), false),
            "make finished (0) in 12s"
        );
        assert_eq!(
            completion_body(&done(Some("make"), Some(2)), true),
            "Command finished"
        );
    }

    #[test]
    fn completion_body_falls_back_for_missing_parts() {
        assert_eq!(
            completion_body(&done(None, Some(0)), false),
            "Command finished (0) in 12s"
        );
        assert_eq!(
            completion_body(
                &done(
                    Some(
                        " 
	 "
                    ),
                    Some(0)
                ),
                false
            ),
            "Command finished (0) in 12s"
        );
        assert_eq!(
            completion_body(&done(Some("make"), None), false),
            "make finished (?) in 12s"
        );
    }

    #[test]
    fn completion_body_flattens_control_characters() {
        assert_eq!(
            completion_body(
                &done(
                    Some(
                        "echo a
b[0m"
                    ),
                    Some(0)
                ),
                false
            ),
            "echo a b [0m finished (0) in 12s"
        );
    }

    #[test]
    fn a_long_command_never_cuts_the_outcome() {
        let suffix = " finished (137) in 12s";
        for len in [150, 185, 199, 200, 250, 5000] {
            let body = completion_body(&done(Some(&"x".repeat(len)), Some(137)), false);
            assert!(body.ends_with(suffix), "len {len}: {body}");
            assert!(body.graphemes(true).count() <= MAX_GRAPHEMES, "len {len}");
        }
        let body = completion_body(&done(Some(&"x".repeat(250)), Some(137)), false);
        assert!(body.contains('…'));
    }

    #[test]
    fn hide_body_always_uses_the_fallback() {
        assert_eq!(
            body_for(Some(&nt(Some("T"), Some("secret"))), None, true),
            FALLBACK_BODY
        );
        assert_eq!(
            body_for(
                Some(&nt(None, Some("secret"))),
                Some(noriba_gallery::widgets::WaitKind::Done),
                true
            ),
            "Turn complete"
        );
    }
}
