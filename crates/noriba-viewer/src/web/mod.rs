//! Web URL value type for the in-app browser (#169): one parser that every
//! http(s) URL passes, plus the pieces derived from it (display split,
//! persisted form, redacted form). Pure Rust.

mod display;
pub mod download;
pub use display::UrlDisplay;

use crate::link::has_hidden_format_char;

/// Longest URL (in characters) that is accepted at all.
pub const MAX_URL_CHARS: usize = 2048;
/// Longest page title (in characters) kept after [`clean_title`].
pub const MAX_TITLE_CHARS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Http,
    Https,
}

/// Why [`WebUrl::parse`] refused an input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebUrlError {
    Empty,
    TooLong,
    /// A control character or a bidi / invisible format character.
    HiddenCharacter,
    NotHttp,
    Invalid,
    UserInfo,
    NoHost,
}

/// A validated, normalized `http` / `https` URL: no userinfo, a host, ASCII
/// (punycode) host, canonical IPv4, no trailing dot on the host.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct WebUrl {
    url: url::Url,
}

/// True for control characters and bidi / invisible format characters. Wider
/// than `link::has_hidden_format_char` (which the terminal link checks keep
/// using unchanged): also the Arabic letter mark, Mongolian vowel separator,
/// interlinear annotation marks and the tag characters, which can hide text.
pub(crate) fn is_hidden_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}' | '\u{180E}' | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E007F}'
        )
        || has_hidden_format_char(c.encode_utf8(&mut [0; 4]))
}

/// The authority part of `input` as the WHATWG parser sees it: after the
/// scheme, past any run of `/` or `\`, up to the next `/`, `\`, `?` or `#`.
fn input_authority(input: &str) -> &str {
    let after_scheme = input.split_once(':').map_or("", |(_, rest)| rest);
    let rest = after_scheme.trim_start_matches(['/', '\\']);
    &rest[..rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len())]
}

impl WebUrl {
    pub fn parse(input: &str) -> Result<WebUrl, WebUrlError> {
        if input.is_empty() {
            return Err(WebUrlError::Empty);
        }
        if input.chars().count() > MAX_URL_CHARS {
            return Err(WebUrlError::TooLong);
        }
        if input.chars().any(is_hidden_char) {
            return Err(WebUrlError::HiddenCharacter);
        }
        let mut url = url::Url::parse(input).map_err(|_| WebUrlError::Invalid)?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(WebUrlError::NotHttp);
        }
        if !url.username().is_empty()
            || url.password().is_some()
            // The parser strips only C0 controls and space at the ends.
            || input_authority(input.trim_matches(|c: char| c <= ' ')).contains('@')
        {
            return Err(WebUrlError::UserInfo);
        }
        let host = url.host_str().ok_or(WebUrlError::NoHost)?;
        let trimmed = host.trim_end_matches('.');
        if trimmed.len() != host.len() {
            let trimmed = trimmed.to_owned();
            url.set_host(Some(&trimmed))
                .map_err(|_| WebUrlError::Invalid)?;
        }
        Ok(WebUrl { url })
    }

    /// The WHATWG serialization (after trailing-dot removal).
    pub fn as_str(&self) -> &str {
        self.url.as_str()
    }

    pub fn scheme(&self) -> Scheme {
        if self.url.scheme() == "https" {
            Scheme::Https
        } else {
            Scheme::Http
        }
    }

    /// ASCII (punycode) host without a trailing dot; IPv6 stays in `[]`.
    pub fn host(&self) -> &str {
        self.url.host_str().unwrap_or_default()
    }

    /// True when any label of the host is punycode (`xn--`, any case): the
    /// host was written with non-ASCII characters, or says so directly, and so
    /// can be a look-alike of another host (spec D14).
    pub fn has_idn_host(&self) -> bool {
        self.host().split('.').any(|label| {
            label
                .get(..4)
                .is_some_and(|p| p.eq_ignore_ascii_case("xn--"))
        })
    }

    /// `"https://host[:port]"`; the default port is not shown.
    pub fn origin(&self) -> String {
        let mut out = format!("{}://{}", self.url.scheme(), self.host());
        if let Some(port) = self.url.port() {
            out.push_str(&format!(":{port}"));
        }
        out
    }

    /// Origin plus path: what may be written to disk (no query, no fragment).
    pub fn persisted(&self) -> String {
        format!("{}{}", self.origin(), self.url.path())
    }

    /// `"https://host"`: what may be logged (no port, path, query or fragment).
    pub fn redacted(&self) -> String {
        format!("{}://{}", self.url.scheme(), self.host())
    }

    pub fn display(&self) -> UrlDisplay {
        display::display(self)
    }
}

/// Never prints the query or fragment text, only that they exist.
impl std::fmt::Debug for WebUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WebUrl({}", self.persisted())?;
        if self.url.query().is_some() {
            f.write_str("?…")?;
        }
        if self.url.fragment().is_some() {
            f.write_str("#…")?;
        }
        f.write_str(")")
    }
}

/// A page title that is safe to show: control and bidi / invisible format
/// characters removed, whitespace runs collapsed to one space, trimmed, and
/// at most [`MAX_TITLE_CHARS`] characters.
pub fn clean_title(raw: &str) -> String {
    let mapped: String = raw
        .chars()
        .filter_map(|c| {
            if c.is_whitespace() {
                Some(' ')
            } else if is_hidden_char(c) {
                None
            } else {
                Some(c)
            }
        })
        .collect();
    let collapsed = mapped.split_whitespace().collect::<Vec<_>>().join(" ");
    let capped: String = collapsed.chars().take(MAX_TITLE_CHARS).collect();
    capped.trim_end().to_owned()
}

#[cfg(test)]
mod tests;
