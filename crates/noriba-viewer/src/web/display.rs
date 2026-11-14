//! How a web URL is shown to the user: the registrable domain (eTLD+1) is
//! split out so a UI can render it in full while eliding only the parts
//! around it.

use super::{WebUrl, is_hidden_char};

/// A URL cut into the pieces the address bar and confirmations render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlDisplay {
    /// `"https://"`.
    pub scheme: String,
    /// Everything before the registrable domain, with its trailing dot
    /// (`"accounts.google.com.verify-session."`); empty when there is none.
    pub subdomain: String,
    /// The registrable domain (`"example.net"`) — never elided. IP addresses,
    /// single-label hosts and hosts that are themselves a public suffix are
    /// shown whole.
    pub registrable: String,
    /// `":3000"`, or empty for the default port.
    pub port: String,
    /// Path, `?query` and `#fragment`, with control and bidi / invisible
    /// format characters removed.
    pub rest: String,
}

pub(super) fn display(url: &WebUrl) -> UrlDisplay {
    let host = url.host();
    let registrable_len = registrable_len(url, host);
    let split = host.len() - registrable_len;
    let inner = &url.url;
    let mut rest = String::from(inner.path());
    if let Some(q) = inner.query() {
        rest.push('?');
        rest.push_str(q);
    }
    if let Some(f) = inner.fragment() {
        rest.push('#');
        rest.push_str(f);
    }
    rest.retain(|c| !is_hidden_char(c));
    UrlDisplay {
        scheme: format!("{}://", inner.scheme()),
        subdomain: host[..split].to_owned(),
        registrable: host[split..].to_owned(),
        port: inner.port().map(|p| format!(":{p}")).unwrap_or_default(),
        rest,
    }
}

/// Length in bytes of the registrable-domain suffix of `host`; the whole host
/// when it is an IP address, has no dot, or is itself a public suffix.
fn registrable_len(url: &WebUrl, host: &str) -> usize {
    match url.url.host() {
        Some(url::Host::Domain(_)) if host.contains('.') => {
            psl::domain_str(host).map_or(host.len(), str::len)
        }
        _ => host.len(),
    }
}

/// The registrable domain (eTLD+1, PSL private section included) of `host`;
/// the whole host when it is an IP address, has no dot or is itself a public
/// suffix (the same rule the address bar uses).
pub fn registrable_domain(host: &str) -> String {
    match url::Host::parse(host) {
        Ok(url::Host::Domain(d)) if d.contains('.') => psl::domain_str(&d).unwrap_or(&d).to_owned(),
        _ => host.to_owned(),
    }
}
