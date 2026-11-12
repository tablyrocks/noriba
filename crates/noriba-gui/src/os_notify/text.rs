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
    let mut graphemes = line.graphemes(true);
    let head: Vec<&str> = graphemes.by_ref().take(MAX_GRAPHEMES).collect();
    if graphemes.next().is_none() {
        return line;
    }
    let mut out = head[..MAX_GRAPHEMES - 1].concat();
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
    sanitize(&format!(
        "{command} finished ({code}) in {}s",
        done.duration_secs
    ))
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
