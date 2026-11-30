//! #169: a `view open` argument that is a web URL rather than a file.

use std::ffi::OsStr;

use noriba_viewer::protocol::IpcRequest;
use noriba_viewer::web::{WebUrl, WebUrlError};

/// Spec 5.3: an argument is a URL only when it starts with `http://` or
/// `https://` (any case); everything else stays a file path.
pub(crate) fn is_url_arg(arg: &OsStr) -> bool {
    let s = arg.to_string_lossy();
    let starts = |p: &str| s.get(..p.len()).is_some_and(|h| h.eq_ignore_ascii_case(p));
    starts("http://") || starts("https://")
}

/// The reason a URL was refused. Never contains the URL itself: it may hold
/// credentials or a secret query.
pub(crate) fn reason(e: &WebUrlError) -> &'static str {
    match e {
        WebUrlError::Empty => "the URL is empty",
        WebUrlError::TooLong => "the URL is too long",
        WebUrlError::HiddenCharacter => "the URL has a hidden or control character",
        WebUrlError::NotHttp => "only http and https URLs can be opened",
        WebUrlError::Invalid => "the URL is not a valid web address",
        WebUrlError::UserInfo => "the URL has userinfo (user:password@), which is not allowed",
        WebUrlError::NoHost => "the URL has no host",
    }
}

/// Build the `OpenUrl` request, or the stderr text for refusing it locally.
pub(crate) fn url_request(terminal: String, arg: &OsStr) -> Result<IpcRequest, String> {
    let Some(text) = arg.to_str() else {
        return Err("noriba-cli: view open: the URL is not valid UTF-8\n".into());
    };
    match WebUrl::parse(text) {
        Ok(url) => Ok(IpcRequest::OpenUrl {
            terminal,
            url: url.as_str().to_string(),
        }),
        Err(e) => Err(format!("noriba-cli: view open: {}\n", reason(&e))),
    }
}

#[cfg(test)]
mod tests {
    use super::{is_url_arg, url_request};
    use noriba_viewer::protocol::IpcRequest;
    use std::ffi::OsStr;

    #[test]
    fn only_an_http_or_https_prefix_makes_a_url() {
        for yes in [
            "http://a",
            "https://a",
            "HTTP://a",
            "HtTpS://a/x",
            "https://",
        ] {
            assert!(is_url_arg(OsStr::new(yes)), "{yes}");
        }
        for no in [
            "http-notes.md",
            "http:/a",
            "https:a",
            "ftp://a",
            "file:///a",
            "./https://a",
            " https://a",
            "docs/http://a",
            "",
            "http",
        ] {
            assert!(!is_url_arg(OsStr::new(no)), "{no}");
        }
    }

    #[test]
    fn a_url_becomes_open_url_with_the_normalized_text() {
        let req = url_request("t1".into(), OsStr::new("HTTPS://A.Example/x")).unwrap();
        assert_eq!(
            req,
            IpcRequest::OpenUrl {
                terminal: "t1".into(),
                url: "https://a.example/x".into()
            }
        );
    }

    #[test]
    fn a_refused_url_names_the_reason_and_is_not_echoed() {
        let cases = [
            ("https://user@a.example/", "userinfo"),
            ("https://user:secret@a.example/", "userinfo"),
            ("https://", "not a valid"),
            ("https://a.example/\u{202e}x", "hidden"),
            ("https://a.example/\u{7}x", "hidden"),
            ("https://exa mple.com/", "not a valid"),
        ];
        for (input, word) in cases {
            let e = url_request("t".into(), OsStr::new(input)).unwrap_err();
            assert!(e.starts_with("noriba-cli: "), "{e}");
            assert!(e.contains(word), "{input}: {e}");
            assert!(!e.contains("secret"), "{e}");
            assert!(!e.contains("a.example"), "{e}");
        }
        let long = format!("https://a.example/{}", "x".repeat(5000));
        let e = url_request("t".into(), OsStr::new(&long)).unwrap_err();
        assert!(e.contains("too long"), "{e}");
    }

    #[cfg(windows)]
    #[test]
    fn a_non_utf8_url_is_refused() {
        use std::os::windows::ffi::OsStringExt;
        let bad =
            std::ffi::OsString::from_wide(&[0x68, 0x74, 0x74, 0x70, 0x3A, 0x2F, 0x2F, 0xD800]);
        assert!(is_url_arg(&bad));
        let e = url_request("t".into(), &bad).unwrap_err();
        assert!(e.contains("UTF-8"), "{e}");
    }
}
