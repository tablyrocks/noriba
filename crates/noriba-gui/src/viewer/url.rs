//! The one gate every URL passes before it is handed to the OS browser
//! launcher (`ShellExecuteW` / `NSWorkspace`). The gate itself lives in
//! `noriba_viewer::web` so `noriba-cli` can use it without linking this crate.

use noriba_viewer::web::WebUrl;
pub use noriba_viewer::web::{FORBIDDEN, validate_link_url, validate_link_web, validate_web_url};

const _: () = assert!(
    noriba_viewer::web::LINK_ORIGIN_MAX_CELLS == noriba_gallery::target_wrap::TARGET_HEAD_CELLS
);

/// `url` (a WHATWG serialization) with every character the launcher gate
/// refuses percent-encoded outside the host. The serialization keeps some of
/// them (`| { } ^`, a backtick or `'` in a query), which would make
/// [`validate_web_url`] refuse a URL the user just confirmed and nothing would
/// open. The page means the same: they are encoded the way a browser sends
/// them on the wire.
pub fn encode_for_launcher(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, tail) = rest.split_at(host_end);
    let mut out = format!("{scheme}://{host}");
    for c in tail.chars() {
        if FORBIDDEN.contains(&c) {
            let mut buf = [0u8; 4];
            for b in c.encode_utf8(&mut buf).bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// What a log may say about `url`: its scheme and host only (the path, query
/// and fragment can hold tokens), or `"<invalid url>"` when it does not parse.
pub fn redacted_for_log(url: &str) -> String {
    WebUrl::parse(url).map_or_else(|_| "<invalid url>".to_owned(), |u| u.redacted())
}

#[cfg(test)]
mod tests {
    use super::validate_web_url as v;

    #[test]
    fn encode_for_launcher_makes_a_serialization_pass_the_gate() {
        use super::encode_for_launcher as e;
        let raw = "https://x.example/p{a}?q=a|b^c`d'e#f|g";
        assert_eq!(v(raw), None, "the raw serialization is refused");
        let enc = e(raw);
        assert_eq!(enc, "https://x.example/p%7Ba%7D?q=a%7Cb%5Ec%60d%27e#f%7Cg");
        assert_eq!(v(&enc).as_deref(), Some(enc.as_str()));
        // The host is left alone; a clean URL is unchanged.
        assert_eq!(
            e("https://x.example:8080/a?b=1"),
            "https://x.example:8080/a?b=1"
        );
    }

    /// The viewer's width rule must stay the terminal's (the origin cap is
    /// counted in the cells the confirmation draws).
    #[test]
    fn the_viewer_cell_width_equals_the_terminals() {
        for c in [
            'a',
            ' ',
            '~',
            '東',
            'ｱ',
            '\u{0301}',
            '😀',
            '\u{00AD}',
            '\u{0001}',
            '\u{200B}',
            '\u{1F1EF}',
        ] {
            assert_eq!(
                noriba_viewer::web::link_cell_width(c),
                noriba_terminal::char_cell_width(c) as usize,
                "{c:?}"
            );
        }
    }
}
