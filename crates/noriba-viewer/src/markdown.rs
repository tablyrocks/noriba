//! Markdown to HTML with comrak (spec §7.1): GFM extensions, block-level
//! `data-sourcepos` for quote line numbers, raw HTML never emitted, and
//! relative image paths rewritten to `<asset_base>doc/<path>`.

use std::borrow::Cow;

use comrak::nodes::NodeValue;
use comrak::{Arena, Options, format_html, parse_document};

use crate::protocol::OutlineItem;

pub struct RenderOptions<'a> {
    /// Page origin ending in `/`: `https://noriba.viewer/` on Windows,
    /// `noriba-viewer://app/` on macOS (spec §5.3).
    pub asset_base: &'a str,
}

/// Decode file bytes as UTF-8 (lossy), strip a BOM and turn CRLF / CR into
/// LF so `data-sourcepos` counts the same lines as the file.
pub fn normalize_source(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

fn options() -> Options<'static> {
    let mut o = Options::default();
    o.extension.table = true;
    o.extension.tasklist = true;
    o.extension.strikethrough = true;
    o.extension.autolink = true;
    o.extension.footnotes = true;
    o.extension.header_id_prefix = Some("h-".into());
    o.render.sourcepos = true;
    // `render.unsafe_` stays at its default (false): raw HTML is omitted
    // and `javascript:` / `data:` link URLs are dropped by comrak.
    o
}

pub fn render(md: &str, opts: &RenderOptions) -> String {
    let arena = Arena::new();
    let options = options();
    let md = angle_bracket_image_paths(md, &options);
    let root = parse_document(&arena, &md, &options);
    for node in root.descendants() {
        if let NodeValue::Image(ref mut link) = node.data.borrow_mut().value
            && let Some(url) = rewrite_image_url(&link.url, opts.asset_base)
        {
            link.url = url;
        }
    }
    let mut out = String::new();
    format_html(root, &options, &mut out).expect("formatting into a String cannot fail");
    strip_del_sourcepos(&out)
}

/// Headings in document order (ATX and setext, none inside code blocks).
pub fn outline(md: &str) -> Vec<OutlineItem> {
    let arena = Arena::new();
    let root = parse_document(&arena, md, &options());
    root.descendants()
        .filter_map(|node| {
            let data = node.data.borrow();
            let NodeValue::Heading(h) = &data.value else {
                return None;
            };
            let mut title = String::new();
            for d in node.descendants() {
                match &d.data.borrow().value {
                    NodeValue::Text(t) => title.push_str(t),
                    NodeValue::Code(c) => title.push_str(&c.literal),
                    _ => {}
                }
            }
            Some(OutlineItem {
                level: h.level,
                title,
                line: Some(data.sourcepos.start.line as u32),
                page: None,
            })
        })
        .collect()
}

/// comrak puts `data-sourcepos` on inline `<del>` too; only blocks need it.
fn strip_del_sourcepos(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find("<del data-sourcepos=\"") {
        out.push_str(&rest[..i]);
        let tail = &rest[i + "<del data-sourcepos=\"".len()..];
        match tail.find("\">") {
            Some(j) => {
                out.push_str("<del>");
                rest = &tail[j + 2..];
            }
            None => {
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// CommonMark rejects spaces in a bare link destination, but editors such as
/// Typora write `![x](my dir/a b.png)`. Wrap such a destination in `<...>`
/// (single line, no title) so it parses as an image. Code is left alone:
/// lines of a fenced or indented code block (found by a first parse, so list
/// continuations indented like code still count as text) and backtick code
/// spans within a line (a span over several lines is not recognised). Line
/// count and line starts are unchanged, so `data-sourcepos` lines hold.
fn angle_bracket_image_paths<'a>(md: &'a str, options: &Options) -> Cow<'a, str> {
    let lines: Vec<&str> = md.split('\n').collect();
    let rewritten: Vec<(usize, String)> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.contains("!["))
        .filter_map(|(n, l)| {
            let w = wrap_spaced_destinations(l);
            (w != *l).then_some((n, w))
        })
        .collect();
    if rewritten.is_empty() {
        // The common case: no second parse.
        return Cow::Borrowed(md);
    }
    let code = code_block_lines(md, options);
    let mut lines: Vec<Cow<str>> = lines.into_iter().map(Cow::Borrowed).collect();
    for (n, w) in rewritten {
        if !code.iter().any(|r| r.contains(&(n + 1))) {
            lines[n] = Cow::Owned(w);
        }
    }
    Cow::Owned(lines.join("\n"))
}

/// 1-based line ranges of the document's code blocks (fenced or indented).
fn code_block_lines(md: &str, options: &Options) -> Vec<std::ops::RangeInclusive<usize>> {
    let arena = Arena::new();
    let root = parse_document(&arena, md, options);
    root.descendants()
        .filter_map(|n| {
            let data = n.data.borrow();
            matches!(data.value, NodeValue::CodeBlock(_))
                .then(|| data.sourcepos.start.line..=data.sourcepos.end.line)
        })
        .collect()
}

fn wrap_spaced_destinations(line: &str) -> String {
    let b = line.as_bytes();
    let mut out = String::with_capacity(line.len() + 4);
    // `copied`: how much of `line` is in `out`; `segment`: where the text
    // that may hold this destination's `![` starts.
    let (mut copied, mut segment, mut i) = (0, 0, 0);
    while i < b.len() {
        if b[i] == b'`' {
            let n = backtick_run(b, i);
            // A code span runs to the next run of exactly as many backticks;
            // an unmatched run is literal text.
            i = closing_backticks(b, i + n, n).unwrap_or(i + n);
            continue;
        }
        if b[i] == b']' && b.get(i + 1) == Some(&b'(') {
            let start = i + 2;
            let Some(len) = line[start..].find(')') else {
                break;
            };
            let end = start + len;
            let dest = &line[start..end];
            let plain = dest.contains(' ')
                && !dest.contains('"')
                && !dest.contains('\'')
                && !dest.contains('<')
                && !dest.contains('>');
            if plain && line[segment..i].contains("![") {
                out.push_str(&line[copied..start]);
                out.push('<');
                out.push_str(dest);
                out.push('>');
                copied = end;
            }
            segment = end;
            i = end;
            continue;
        }
        i += 1;
    }
    out.push_str(&line[copied..]);
    out
}

fn backtick_run(b: &[u8], at: usize) -> usize {
    b[at..].iter().take_while(|&&c| c == b'`').count()
}

/// The index just past the next run of exactly `n` backticks at or after
/// `from`.
fn closing_backticks(b: &[u8], from: usize, n: usize) -> Option<usize> {
    let mut j = from;
    while j < b.len() {
        if b[j] == b'`' {
            let m = backtick_run(b, j);
            if m == n {
                return Some(j + m);
            }
            j += m;
        } else {
            j += 1;
        }
    }
    None
}

/// `img/a b.png` -> `<base>doc/img/a%20b.png`. Absolute URLs (any scheme,
/// `data:` included) and absolute paths are left alone: the CSP blocks
/// remote images and the asset handler refuses anything outside the
/// document folder (spec §7.2). A local file has no query or fragment, so
/// `a.png?raw=1` / `a.png#x` become `a.png` (they would otherwise be
/// encoded into the file name). A destination already percent-encoded
/// (`a%20b.png`) is decoded first so it is not encoded twice; one that does
/// not decode (`100%.png`) is taken literally.
fn rewrite_image_url(url: &str, base: &str) -> Option<String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    if path.contains(':') || path.starts_with('/') || path.starts_with('\\') {
        return None;
    }
    let rel = path.strip_prefix("./").unwrap_or(path);
    if rel.is_empty() {
        return None;
    }
    let decoded = crate::resolve::percent_decode(rel).unwrap_or_else(|| rel.to_string());
    Some(format!("{base}doc/{}", percent_encode_path(&decoded)))
}

fn percent_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'.' | b'_' | b'-' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://noriba.viewer/";

    fn html(md: &str) -> String {
        render(md, &RenderOptions { asset_base: BASE })
    }

    #[test]
    fn gfm_table_tasklist_and_strikethrough_render() {
        let out = html("| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] done\n- [ ] todo\n\n~~gone~~\n");
        assert!(out.contains("<table"), "{out}");
        assert!(out.contains("type=\"checkbox\""), "{out}");
        assert!(out.contains("<del>gone</del>"), "{out}");
    }

    #[test]
    fn block_elements_carry_sourcepos() {
        let out = html("# Title\n\nline one\nline two\n");
        assert!(out.contains("data-sourcepos=\"1:1-1:7\""), "{out}");
        assert!(out.contains("data-sourcepos=\"3:1-4:8\""), "{out}");
    }

    #[test]
    fn headings_get_prefixed_ids_and_an_anchor() {
        let out = html("# Overview\n\n## Overview\n\n## 概要\n");
        assert!(out.contains(r#"<h1 id="h-overview""#), "{out}");
        assert!(out.contains(r#"<h2 id="h-overview-1""#), "{out}");
        assert!(out.contains(r#"<h2 id="h-概要""#), "{out}");
        assert!(
            out.contains(
                r##"<a href="#overview" aria-label="Link to heading 'Overview'" data-heading-content="Overview" class="anchor"></a>"##
            ),
            "{out}"
        );
    }

    #[test]
    fn the_outline_lists_headings_with_their_lines() {
        let md = "# A\n\ntext\n## **B** `c`\n\n```\n# not a heading\n```\n\nSetext\n======\n";
        let items = outline(md);
        let got: Vec<(u8, &str, Option<u32>)> = items
            .iter()
            .map(|i| (i.level, i.title.as_str(), i.line))
            .collect();
        assert_eq!(
            got,
            vec![
                (1, "A", Some(1)),
                (2, "B c", Some(4)),
                (1, "Setext", Some(10))
            ]
        );
        assert!(items.iter().all(|i| i.page.is_none()));
        assert!(outline("no headings\n").is_empty());
    }

    #[test]
    fn crlf_source_keeps_line_numbers() {
        let src = normalize_source(b"# T\r\n\r\npara\r\n");
        let out = html(&src);
        assert!(out.contains("data-sourcepos=\"3:1-3:4\""), "{out}");
    }

    #[test]
    fn raw_html_and_scripts_are_not_emitted() {
        let out = html("<script>alert(1)</script>\n\n<b onclick=\"x()\">b</b>\n");
        assert!(!out.contains("<script>"), "{out}");
        assert!(!out.contains("onclick"), "{out}");
    }

    #[test]
    fn code_block_keeps_language_class() {
        let out = html("```rust\nfn main() {}\n```\n");
        assert!(out.contains("class=\"language-rust\""), "{out}");
    }

    #[test]
    fn relative_image_src_is_rewritten_under_the_asset_base() {
        let out = html("![x](img/a b.png)\n![y](./c.png)\n");
        assert!(
            out.contains("src=\"https://noriba.viewer/doc/img/a%20b.png\""),
            "{out}"
        );
        assert!(
            out.contains("src=\"https://noriba.viewer/doc/c.png\""),
            "{out}"
        );
    }

    #[test]
    fn remote_and_data_images_are_left_for_the_csp_to_block() {
        let out = html("![r](https://example.com/a.png)\n");
        assert!(out.contains("src=\"https://example.com/a.png\""), "{out}");
        let out = html("![d](data:image/png;base64,iVBORw0KGgo=)\n");
        assert!(
            out.contains("src=\"data:image/png;base64,iVBORw0KGgo=\""),
            "{out}"
        );
        assert!(!out.contains("noriba.viewer/doc/"), "{out}");
    }

    #[test]
    fn an_already_encoded_image_path_is_not_encoded_twice() {
        let out = html("![x](img/a%20b.png)\n![y](100%.png)\n");
        assert!(
            out.contains("src=\"https://noriba.viewer/doc/img/a%20b.png\""),
            "{out}"
        );
        assert!(
            out.contains("src=\"https://noriba.viewer/doc/100%25.png\""),
            "an invalid escape is taken literally: {out}"
        );
    }

    #[test]
    fn a_query_or_fragment_is_dropped_from_a_local_image() {
        let out = html("![q](a.png?raw=1)\n![f](b.png#frag)\n![s](c d.png?x=1)\n");
        for want in ["doc/a.png\"", "doc/b.png\"", "doc/c%20d.png\""] {
            assert!(out.contains(want), "{want}: {out}");
        }
        assert!(!out.contains("raw"), "{out}");
    }

    #[test]
    fn spaced_image_paths_in_code_are_left_as_written() {
        let out = html("Use `![x](a b.png)` here.\n");
        assert!(out.contains(">![x](a b.png)</code>"), "{out}");
        let out = html("``a ` ![x](a b.png)``\n");
        assert!(!out.contains("&lt;"), "double-backtick span: {out}");
        let out = html("para\n\n    ![x](a b.png)\n");
        assert!(out.contains(">![x](a b.png)"), "indented code: {out}");
        assert!(!out.contains("<img"), "{out}");
        // Outside code on the same line, the image still works.
        let out = html("`code` ![x](a b.png)\n");
        assert!(out.contains("doc/a%20b.png"), "{out}");
    }

    #[test]
    fn a_list_continuation_indented_like_code_still_gets_its_image() {
        let out = html("- item\n\n    ![x](a b.png)\n");
        assert!(
            out.contains("src=\"https://noriba.viewer/doc/a%20b.png\""),
            "{out}"
        );
    }

    #[test]
    fn javascript_links_are_dropped() {
        let out = html("[x](javascript:alert(1))\n");
        assert!(!out.contains("javascript:"), "{out}");
    }

    #[test]
    fn utf8_bom_is_stripped_and_invalid_bytes_are_replaced() {
        assert_eq!(normalize_source(b"\xEF\xBB\xBF# a"), "# a");
        assert_eq!(normalize_source(b"a\xFFb"), "a\u{FFFD}b");
    }

    /// Benchmark (VIEW-021): prints how long a 1 MB document takes.
    #[test]
    #[ignore = "benchmark; run in release with --ignored --nocapture"]
    fn render_one_megabyte_document_timing() {
        let block = "# Heading

Some *emphasis*, `code` and a [link](https://example.com).

| a | b |
|---|---|
| 1 | 2 |

- [x] done
- item

```rust
fn main() {}
```

";
        let mut md = String::new();
        while md.len() < 1_000_000 {
            md.push_str(block);
        }
        let start = std::time::Instant::now();
        let out = html(&md);
        let elapsed = start.elapsed();
        assert!(!out.is_empty());
        println!("render 1 MB: {} bytes in {:?}", md.len(), elapsed);
    }
}
