//! The one rule for the lock of the browser header (spec §4 [URL display]),
//! shared by both hosts so they cannot drift apart.

use super::state::Security;

/// The lock a page gets: only a committed `https` document whose every
/// resource came over TLS and that has no certificate error shows it. A
/// plain `http` page is "not secure"; anything else (`about:blank`, an
/// engine error page) has no lock.
///
/// `only_secure_content`: nothing on the page came over a non-TLS channel and
/// no certificate error was seen for it. `provisional`: the URL is still
/// loading, so it is not yet the document's.
pub fn page_security(url: &str, only_secure_content: bool, provisional: bool) -> Security {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") && only_secure_content && !provisional {
        Security::Https
    } else if lower.starts_with("http://") {
        Security::Http
    } else {
        Security::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_needs_https_secure_content_and_a_committed_document() {
        assert_eq!(
            page_security("https://a.example/", true, false),
            Security::Https
        );
        assert_eq!(
            page_security("HTTPS://a.example/", true, false),
            Security::Https
        );
        // A certificate error (or mixed content) removes the lock.
        assert_eq!(
            page_security("https://a.example/", false, false),
            Security::Other
        );
        assert_eq!(
            page_security("https://a.example/", true, true),
            Security::Other
        );
        assert_eq!(
            page_security("http://a.example/", true, false),
            Security::Http
        );
        assert_eq!(page_security("about:blank", true, false), Security::Other);
        assert_eq!(
            page_security("chrome-error://x/", true, false),
            Security::Other
        );
    }
}
