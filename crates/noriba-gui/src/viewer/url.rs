//! The one gate every URL passes before it is handed to the OS browser
//! launcher (`ShellExecuteW` / `NSWorkspace`).

use noriba_viewer::web::WebUrl;

/// Characters that must never reach a shell-level URL launcher.
const FORBIDDEN: &[char] = &['\\', '"', '\'', '<', '>', '`', '^', '|', '{', '}'];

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

/// What a log may say about `url`: its scheme and host only (the path, query
/// and fragment can hold tokens), or `"<invalid url>"` when it does not parse.
pub fn redacted_for_log(url: &str) -> String {
    WebUrl::parse(url).map_or_else(|_| "<invalid url>".to_owned(), |u| u.redacted())
}

/// The stricter gate for a URL clicked in the terminal (#3), so the
/// confirmation shows exactly where it goes: [`validate_web_url`] (the
/// shell-launcher character gate), then [`WebUrl::parse`] (the one parser:
/// no userinfo, no control / bidi / invisible format character, normalized
/// host), then `scheme://host[:port]` short enough to stay inside the head of
/// the target that the confirmation never elides. Returns the parser's
/// serialization.
pub fn validate_link_url(url: &str) -> Option<String> {
    let web = WebUrl::parse(&validate_web_url(url)?).ok()?;
    // The host parser percent-decodes the host, so the serialization can hold
    // a character the launcher gate refuses (`%22` -> `"`): gate the value
    // that is actually returned.
    let out = validate_web_url(web.as_str())?;
    let head_cells: usize = web
        .origin()
        .chars()
        .map(|c| noriba_terminal::char_cell_width(c) as usize)
        .sum();
    (head_cells <= noriba_gallery::target_wrap::TARGET_HEAD_CELLS).then_some(out)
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
