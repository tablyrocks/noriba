//! macOS user agent (spec §5.7): the system WKWebView's own UA lacks the
//! `Version/x Safari/y` tail that sites sniff for, so it is appended. The
//! version is Safari's own `CFBundleShortVersionString` on that Mac (not the
//! OS version), major and minor only.

pub fn safari_suffix(short_version: Option<&str>) -> Option<String> {
    let mut parts = short_version?.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next().map_or(Some(0), |m| m.parse().ok())?;
    Some(format!("Version/{major}.{minor} Safari/605.1.15"))
}
