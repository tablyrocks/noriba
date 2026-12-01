//! Where a clicked http(s) link goes and whether it asks first (#169, spec
//! §3 D4 / D10, §4 [link confirmation]). Pure decision, no OS calls.

use noriba_config::browser::OpenLinksIn;
use noriba_viewer::web::{MAX_URL_CHARS, WebUrl};

/// Where the clicked link came from, as far as its visible text is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkOrigin {
    /// The URL text the terminal scanner found: always "same".
    TerminalText,
    /// An OSC 8 hyperlink and the text the user sees on it.
    Osc8 { shown: String },
    /// #298: a row of a terminal's sidebar list and the label shown on it.
    List { shown: String },
    /// A Markdown link; `None`: an image-only link or an old page.
    Markdown { text: Option<String> },
    /// A PDF link annotation: always "different".
    Pdf,
    /// A `PageMessage::Link` without a source: always "different".
    OldPage,
}

/// Where a clicked http(s) link goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRoute {
    /// The in-app browser; `confirm`: ask before navigating.
    Browser { confirm: bool },
    /// The OS browser, always through `OpenExternal` (which always confirms).
    System,
}

/// The visible text of an OSC 8 or Markdown link, normalized like the
/// Markdown side does (spec §8 item 14): trimmed, whitespace runs folded to
/// one space. Empty or over `MAX_URL_CHARS` is `None`: this side never trusts
/// the sender's own cap. Text far past the cap is refused before any
/// allocation (a UTF-8 char is at most 4 bytes, so this only ever refuses
/// text whose folded form could not fit anyway, bar absurd whitespace runs).
fn normalized(shown: &str) -> Option<String> {
    if shown.len() > MAX_URL_CHARS * 4 {
        return None;
    }
    let folded = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    (!folded.is_empty() && folded.chars().count() <= MAX_URL_CHARS).then_some(folded)
}

/// True when the visible text is the target itself after URL normalization
/// (scheme / host case, default port, ...). Missing, over-long or
/// unparsable text is "different".
pub fn shown_matches(shown: &str, url: &WebUrl) -> bool {
    normalized(shown)
        .and_then(|s| WebUrl::parse(&s).ok())
        .is_some_and(|parsed| &parsed == url)
}

/// Spec §3 D4: the destination is the in-app browser when
/// `(open_links_in == Noriba) != shift`, else the OS browser. In the browser
/// the click confirms unless the visible text is the target; a loopback
/// target gets no exemption (D10). A target whose host is an IDN (any `xn--`
/// label) always confirms, whatever the origin and the shown text (D14).
pub fn link_route(
    origin: &LinkOrigin,
    url: &WebUrl,
    shift: bool,
    open_links_in: OpenLinksIn,
) -> LinkRoute {
    if (open_links_in == OpenLinksIn::Noriba) == shift {
        return LinkRoute::System;
    }
    let same = match origin {
        LinkOrigin::TerminalText => true,
        LinkOrigin::Osc8 { shown } | LinkOrigin::List { shown } => shown_matches(shown, url),
        LinkOrigin::Markdown { text } => text.as_deref().is_some_and(|t| shown_matches(t, url)),
        LinkOrigin::Pdf | LinkOrigin::OldPage => false,
    };
    LinkRoute::Browser {
        confirm: !same || url.has_idn_host(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> WebUrl {
        WebUrl::parse(s).unwrap()
    }

    #[test]
    fn route_table() {
        let u = url("http://127.0.0.1:8080/admin");
        let n = OpenLinksIn::Noriba;
        let s = OpenLinksIn::System;
        use LinkRoute::*;
        assert_eq!(
            link_route(&LinkOrigin::TerminalText, &u, false, n),
            Browser { confirm: false }
        );
        assert_eq!(link_route(&LinkOrigin::TerminalText, &u, true, n), System);
        assert_eq!(link_route(&LinkOrigin::TerminalText, &u, false, s), System);
        assert_eq!(
            link_route(&LinkOrigin::TerminalText, &u, true, s),
            Browser { confirm: false }
        );
        // Display != target, loopback target: still confirmed (D10 / N2).
        assert_eq!(
            link_route(
                &LinkOrigin::Osc8 {
                    shown: "docs".into()
                },
                &u,
                false,
                n
            ),
            Browser { confirm: true }
        );
        assert_eq!(
            link_route(
                &LinkOrigin::Markdown {
                    text: Some("https://example.com/".into())
                },
                &u,
                false,
                n
            ),
            Browser { confirm: true }
        );
        // Display == target after normalization: no confirmation.
        assert_eq!(
            link_route(
                &LinkOrigin::Osc8 {
                    shown: "HTTP://127.0.0.1:8080/admin".into()
                },
                &u,
                false,
                n
            ),
            Browser { confirm: false }
        );
        assert_eq!(
            link_route(
                &LinkOrigin::Markdown {
                    text: Some(" http://127.0.0.1:8080/admin ".into())
                },
                &u,
                false,
                n
            ),
            Browser { confirm: false }
        );
        // Always "different".
        assert_eq!(
            link_route(&LinkOrigin::Pdf, &u, false, n),
            Browser { confirm: true }
        );
        assert_eq!(
            link_route(&LinkOrigin::Markdown { text: None }, &u, false, n),
            Browser { confirm: true }
        );
        assert_eq!(
            link_route(&LinkOrigin::OldPage, &u, false, n),
            Browser { confirm: true }
        );
        // Shift sends every origin to the OS browser (which always confirms).
        assert_eq!(link_route(&LinkOrigin::Pdf, &u, true, n), System);
    }

    #[test]
    fn missing_overlong_or_unparsable_text_counts_as_different() {
        let u = url("https://a.example/");
        assert!(!shown_matches("", &u));
        assert!(!shown_matches("   \t\n ", &u));
        assert!(!shown_matches("not a url", &u));
        // Text that is the target plus padding past the cap is not the target.
        let long = format!("https://a.example/{}", "a".repeat(MAX_URL_CHARS));
        assert!(!shown_matches(&long, &u));
        assert!(!shown_matches(&long, &url(&long[..MAX_URL_CHARS])));
        // A parseable target of exactly the cap still matches itself.
        let at_cap = format!("https://a.example/{}", "a".repeat(MAX_URL_CHARS - 18));
        assert_eq!(at_cap.chars().count(), MAX_URL_CHARS);
        assert!(shown_matches(&at_cap, &url(&at_cap)));
    }

    #[test]
    fn whitespace_inside_the_text_is_folded_not_dropped() {
        let u = url("https://a.example/ab");
        // WHATWG would strip a TAB / LF inside; folding to a space must not
        // let "a<TAB>b" pass for "ab".
        assert!(!shown_matches("https://a.example/a\tb", &u));
        assert!(!shown_matches("https://a.example/a\nb", &u));
        assert!(shown_matches("\n https://a.example/ab \t", &u));
    }

    #[test]
    fn a_userinfo_or_non_http_text_never_matches() {
        let u = url("https://a.example/");
        assert!(!shown_matches("https://evil@a.example/", &u));
        assert!(!shown_matches("ftp://a.example/", &u));
    }

    #[test]
    fn near_misses_stay_different_and_the_intended_normalizations_are_same() {
        let target = url("https://a.example/admin?x=1#f");
        for different in [
            "https://a.example/Admin?x=1#f",
            "https://a.example/admin/?x=1#f",
            "https://a.example/%61dmin?x=1#f",
            "https://a.example/admin?x=2#f",
            "https://a.example/admin#f",
            "https://a.example/admin?x=1#g",
            "https://a.example/admin?x=1",
            "http://a.example/admin?x=1#f",
            "https://a.example:8443/admin?x=1#f",
            "https://www.a.example/admin?x=1#f",
            "https://a.example.evil.example/admin?x=1#f",
            "https://evil.example/https://a.example/admin?x=1#f",
        ] {
            assert!(!shown_matches(different, &target), "{different}");
        }
        for same in [
            "https://a.example:443/admin?x=1#f",
            "https://A.EXAMPLE/admin?x=1#f",
            "HTTPS://a.example./admin?x=1#f",
            "  https://a.example/admin?x=1#f	",
        ] {
            assert!(shown_matches(same, &target), "{same}");
        }
        let root = url("https://a.example/");
        assert!(shown_matches("https://a.example", &root));
        assert!(!shown_matches("https://a.example/x", &root));
    }

    #[test]
    fn text_far_past_the_cap_is_refused_without_folding_it() {
        let u = url("https://a.example/");
        let huge = format!("https://a.example/ {}", "x ".repeat(MAX_URL_CHARS * 4));
        assert!(!shown_matches(&huge, &u));
    }

    #[test]
    fn an_idn_target_always_confirms_for_every_origin() {
        let n = OpenLinksIn::Noriba;
        let confirm = LinkRoute::Browser { confirm: true };
        for target in [
            "https://аpple.com/",
            "https://bücher.example/",
            "https://xn--bcher-kva.example.com/",
            "https://XN--BCHER-KVA.example.com/",
            "https://a\u{2215}b.example/",
        ] {
            let u = url(target);
            assert_eq!(
                link_route(&LinkOrigin::TerminalText, &u, false, n),
                confirm,
                "{target}"
            );
            assert_eq!(
                link_route(
                    &LinkOrigin::Osc8 {
                        shown: target.into()
                    },
                    &u,
                    false,
                    n
                ),
                confirm,
                "{target}"
            );
            assert_eq!(
                link_route(
                    &LinkOrigin::List {
                        shown: target.into()
                    },
                    &u,
                    false,
                    n
                ),
                confirm,
                "{target}"
            );
            assert_eq!(
                link_route(
                    &LinkOrigin::Markdown {
                        text: Some(target.into())
                    },
                    &u,
                    false,
                    n
                ),
                confirm,
                "{target}"
            );
            assert_eq!(
                link_route(&LinkOrigin::Pdf, &u, false, n),
                confirm,
                "{target}"
            );
            assert_eq!(
                link_route(&LinkOrigin::OldPage, &u, false, n),
                confirm,
                "{target}"
            );
            // The OS-browser route is unchanged.
            assert_eq!(
                link_route(&LinkOrigin::TerminalText, &u, true, n),
                LinkRoute::System
            );
        }
        assert_eq!(url("https://аpple.com/").host(), "xn--pple-43d.com");
    }

    #[test]
    fn plain_ascii_matching_text_still_does_not_confirm() {
        let u = url("https://apple.com/");
        let n = OpenLinksIn::Noriba;
        let same = LinkRoute::Browser { confirm: false };
        assert_eq!(link_route(&LinkOrigin::TerminalText, &u, false, n), same);
        assert_eq!(
            link_route(
                &LinkOrigin::Osc8 {
                    shown: "https://apple.com/".into()
                },
                &u,
                false,
                n
            ),
            same
        );
    }

    #[test]
    fn a_list_row_confirms_unless_its_label_is_the_url() {
        let u = url("https://example.com/i/12");
        let n = OpenLinksIn::Noriba;
        let label = |s: &str| LinkOrigin::List { shown: s.into() };
        assert_eq!(
            link_route(&label("#12 Fix the bug"), &u, false, n),
            LinkRoute::Browser { confirm: true }
        );
        assert_eq!(
            link_route(&label("https://example.com/i/12"), &u, false, n),
            LinkRoute::Browser { confirm: false }
        );
        assert_eq!(link_route(&label("#12"), &u, true, n), LinkRoute::System);
        let idn = url("https://xn--e1afmkfd.example/");
        assert_eq!(
            link_route(&label("https://xn--e1afmkfd.example/"), &idn, false, n),
            LinkRoute::Browser { confirm: true }
        );
    }
}
