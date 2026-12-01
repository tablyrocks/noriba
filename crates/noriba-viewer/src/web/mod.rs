//! Web URL value type for the in-app browser (#169): one parser that every
//! http(s) URL passes, plus the pieces derived from it (display split,
//! persisted form, redacted form). Pure Rust.

mod display;
pub mod download;
mod link_gate;
pub use display::{UrlDisplay, registrable_domain};
pub use link_gate::{
    FORBIDDEN, LINK_ORIGIN_MAX_CELLS, link_cell_width, validate_link_url, validate_link_web,
    validate_web_url,
};

use crate::link::is_hidden_format_char;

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

/// True for control characters and bidi / invisible format characters (the
/// set is `link::is_hidden_format_char`, shared with the terminal link checks).
pub(crate) fn is_hidden_char(c: char) -> bool {
    c.is_control() || is_hidden_format_char(c)
}

/// The authority part of `input` as the WHATWG parser sees it: after the
/// scheme, past any run of `/` or `\`, up to the next `/`, `\`, `?` or `#`.
fn input_authority(input: &str) -> &str {
    let after_scheme = input.split_once(':').map_or("", |(_, rest)| rest);
    let rest = after_scheme.trim_start_matches(['/', '\\']);
    &rest[..rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len())]
}

impl WebUrl {
    /// Parses text the user (or a program) typed: capped at
    /// [`MAX_URL_CHARS`] characters.
    pub fn parse(input: &str) -> Result<WebUrl, WebUrlError> {
        if input.chars().count() > MAX_URL_CHARS {
            return Err(WebUrlError::TooLong);
        }
        Self::parse_uncapped(input)
    }

    /// The same checks as [`WebUrl::parse`] without the length cap, for a
    /// URL that is already a serialization this parser made: percent-encoding
    /// inflates it (one kanji becomes 9 characters), so re-checking it against
    /// the cap meant for typed text would refuse a link that was accepted a
    /// moment ago. The cap stays on the first parse of typed text.
    pub fn parse_serialized(input: &str) -> Result<WebUrl, WebUrlError> {
        Self::parse_uncapped(input)
    }

    fn parse_uncapped(input: &str) -> Result<WebUrl, WebUrlError> {
        if input.is_empty() {
            return Err(WebUrlError::Empty);
        }
        if input.chars().any(is_hidden_char) {
            return Err(WebUrlError::HiddenCharacter);
        }
        let url = url::Url::parse(input).map_err(|_| WebUrlError::Invalid)?;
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
        Self::finish(url)
    }

    /// For showing what the engine reports as the page's address: the same
    /// WHATWG parse, but a user name and password are dropped instead of
    /// refused and there is no length cap. A page can commit such a URL
    /// (`https://docs.google.com@evil.example/`, an OAuth hop of 3,000
    /// characters), and the header must then name the real host, never the
    /// previous page's. It never allows a navigation by itself; it may supply
    /// the origin of an engine-reported page URL for a check whose other side
    /// is read with `parse_serialized`.
    pub fn parse_reporting(input: &str) -> Result<WebUrl, WebUrlError> {
        if input.is_empty() {
            return Err(WebUrlError::Empty);
        }
        let mut url = url::Url::parse(input).map_err(|_| WebUrlError::Invalid)?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(WebUrlError::NotHttp);
        }
        // Cannot fail for a URL with a host (the only kind finish() keeps).
        let _ = url.set_username("");
        let _ = url.set_password(None);
        Self::finish(url)
    }

    fn finish(mut url: url::Url) -> Result<WebUrl, WebUrlError> {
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

/// A host name from the page (a dialog's frame origin) made safe to show:
/// control and bidi / invisible format characters and whitespace removed. No
/// length cap: a host is at most 253 characters, and cutting it could hide
/// the registrable domain at its end.
pub fn clean_host(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_whitespace() && !is_hidden_char(*c))
        .collect()
}

/// A page title that is safe to show: control and bidi / invisible format
/// characters removed, whitespace runs collapsed to one space, trimmed, and
/// at most [`MAX_TITLE_CHARS`] characters.
pub fn clean_title(raw: &str) -> String {
    let collapsed = collapse(raw);
    let capped: String = collapsed.chars().take(MAX_TITLE_CHARS).collect();
    capped.trim_end().to_owned()
}

fn collapse(raw: &str) -> String {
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
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A download's file name made safe to show, at most [`MAX_TITLE_CHARS`]
/// characters. A longer name keeps its head and its tail (with the
/// extension) around an ellipsis, so the part that says what kind of file it
/// is can never be cut away (`clean_title` would cut the end).
pub fn clean_file_name(raw: &str) -> String {
    let name = collapse(raw);
    let len = name.chars().count();
    if len <= MAX_TITLE_CHARS {
        return name;
    }
    let tail_len = name
        .rsplit_once('.')
        .map_or(0, |(_, ext)| ext.chars().count() + 1)
        .clamp(12, 40);
    let head: String = name.chars().take(MAX_TITLE_CHARS - 1 - tail_len).collect();
    let tail: String = name.chars().skip(len - tail_len).collect();
    format!("{}…{tail}", head.trim_end())
}

#[cfg(test)]
mod tests;
