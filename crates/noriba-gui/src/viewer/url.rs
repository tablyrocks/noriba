//! The one gate every URL passes before it is handed to the OS browser
//! launcher (`ShellExecuteW` / `NSWorkspace`).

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
}
