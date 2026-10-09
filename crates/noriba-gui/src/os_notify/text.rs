//! v0.5.2: title / body text of OS notifications (spec §3).

use unicode_segmentation::UnicodeSegmentation;

use super::NotificationText;

/// The body when the agent sent no text or the user hides messages.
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

/// The agent's body, else its title, else `FALLBACK_BODY`; always the
/// fallback when `hide_body`.
pub fn body_for(text: Option<&NotificationText>, hide_body: bool) -> String {
    if hide_body {
        return FALLBACK_BODY.to_string();
    }
    text.into_iter()
        .flat_map(|t| [t.body.as_deref(), t.title.as_deref()])
        .flatten()
        .map(sanitize)
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| FALLBACK_BODY.to_string())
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
        assert_eq!(body_for(Some(&nt(Some("T"), Some("B"))), false), "B");
        assert_eq!(body_for(Some(&nt(Some("T"), Some(" \n "))), false), "T");
        assert_eq!(body_for(Some(&nt(None, None)), false), FALLBACK_BODY);
        assert_eq!(body_for(None, false), FALLBACK_BODY);
    }

    #[test]
    fn hide_body_always_uses_the_fallback() {
        assert_eq!(
            body_for(Some(&nt(Some("T"), Some("secret"))), true),
            FALLBACK_BODY
        );
    }
}
