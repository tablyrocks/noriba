//! The one gate every URL passes before it is handed to the OS browser
//! launcher (`ShellExecuteW` / `NSWorkspace`), and the stricter gate for a
//! URL clicked in the terminal or listed by `noriba-cli list set`. It lives
//! here, in the pure crate, so `noriba-cli` and `noriba-gui` call the very
//! same function without the console tool linking the GUI library.

use unicode_width::UnicodeWidthChar;

use super::WebUrl;

/// Most cells of `scheme://host[:port]` a link URL may have. Must equal
/// `noriba_gallery::target_wrap::TARGET_HEAD_CELLS` (the head of a target the
/// confirmation never elides); `noriba-gui` checks the equality at compile
/// time.
pub const LINK_ORIGIN_MAX_CELLS: usize = 129;

/// The cells `c` takes, exactly as `noriba_terminal::char_cell_width` counts
/// them (this crate cannot depend on `noriba-terminal`); `noriba-gui` tests
/// the two agree. Exposed for that equality test.
pub fn link_cell_width(c: char) -> usize {
    UnicodeWidthChar::width(c).unwrap_or(1).max(1)
}

/// Characters that must never reach a shell-level URL launcher.
pub const FORBIDDEN: &[char] = &['\\', '"', '\'', '<', '>', '`', '^', '|', '{', '}'];

/// `Some(url)` (scheme lowercased) when `url` is a plain `http://` or
/// `https://` URL with a non-empty host and none of the characters in
/// [`FORBIDDEN`], whitespace or control characters; otherwise `None`.
pub fn validate_web_url(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    if url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || FORBIDDEN.contains(&c))
    {
        return None;
    }
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    if rest[..host_end].is_empty() {
        return None;
    }
    Some(format!("{scheme}://{rest}"))
}

/// The stricter gate for a URL clicked in the terminal (#3), so the
/// confirmation shows exactly where it goes: [`validate_web_url`] (the
/// shell-launcher character gate), then [`WebUrl::parse`] (the one parser:
/// no userinfo, no control / bidi / invisible format character, normalized
/// host), then `scheme://host[:port]` short enough to stay inside the head of
/// the target that the confirmation never elides. Returns the parser's
/// serialization.
pub fn validate_link_url(url: &str) -> Option<String> {
    validate_link_web(url).map(|w| w.as_str().to_owned())
}

/// [`validate_link_url`] returning the parsed value, so a caller that goes on
/// to open the link carries it instead of parsing the serialization again
/// (which percent-encoding can inflate past the typed-text cap).
pub fn validate_link_web(url: &str) -> Option<WebUrl> {
    let web = WebUrl::parse(&validate_web_url(url)?).ok()?;
    // The host parser percent-decodes the host, so the serialization can hold
    // a character the launcher gate refuses (`%22` -> `"`): gate the value
    // that is actually returned.
    validate_web_url(web.as_str())?;
    let head_cells: usize = web.origin().chars().map(link_cell_width).sum();
    (head_cells <= LINK_ORIGIN_MAX_CELLS).then_some(web)
}

#[cfg(test)]
mod tests {
    use super::validate_web_url as v;

    #[test]
    fn accepts_plain_http_and_https() {
        assert_eq!(
            v("https://example.com/x").as_deref(),
            Some("https://example.com/x")
        );
        assert_eq!(
            v("HTTPS://Example.com").as_deref(),
            Some("https://Example.com")
        );
        assert!(v("http://a.b/?q=1#f").is_some());
    }

    #[test]
    fn refuses_everything_else() {
        for bad in [
            "https://",
            "https:///path",
            r"https:\\evil",
            r"http://\\server\share",
            "https://a b",
            "https://a\"b",
            "https://a'b",
            "https://a\u{1}b",
            "https://a\u{7f}b",
            "https://a\nb",
            "https://a<b",
            "https://a|b",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "ftp://x",
            "https:/x",
            "",
        ] {
            assert_eq!(v(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn link_urls_refuse_userinfo_hidden_characters_and_hidden_hosts() {
        use super::validate_link_url as l;
        // The parser's serialization is returned (bare host gets a `/`,
        // non-ASCII path bytes are percent-encoded, numeric hosts are canonical).
        for (input, expected) in [
            ("https://a.example/x@y", "https://a.example/x@y"),
            ("https://a.example?q=a@b", "https://a.example/?q=a@b"),
            ("https://a.example#a@b", "https://a.example/#a@b"),
            ("http://0x7f.1/", "http://127.0.0.1/"),
            (
                "https://ja.wikipedia.org/wiki/東京",
                "https://ja.wikipedia.org/wiki/%E6%9D%B1%E4%BA%AC",
            ),
        ] {
            assert_eq!(l(input).as_deref(), Some(expected), "{input:?}");
        }
        let padded = format!(
            "https://www.google.com%2F{}@evil.example/x",
            "a".repeat(160)
        );
        let long_host = format!("https://www.google.com.{}.evil.example/x", "a".repeat(130));
        for bad in [
            padded.as_str(),
            long_host.as_str(),
            "https://user:pw@a.example/",
            "https://@a.example/",
            "https://a.example/\u{202E}gpj.exe",
            "https://a\u{200B}.example/",
            "https://a.example/\u{FEFF}",
            "https://a.example/\u{2066}x",
            "javascript:alert(1)",
            // The host parser percent-decodes these into launcher-forbidden
            // characters, so the returned serialization must be re-gated.
            "https://a%22b.example/",
            "https://a%27b.example/",
            "https://a%60b.example/",
            "https://a%7Bb.example/",
        ] {
            assert_eq!(l(bad), None, "{bad:?}");
        }
    }
}
