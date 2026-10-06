//! Markdown to HTML with comrak (spec §7.1): GFM extensions, block-level
//! `data-sourcepos` for quote line numbers, raw HTML never emitted, and
//! relative image paths rewritten to `<asset_base>doc/<path>`.

use comrak::nodes::NodeValue;
use comrak::{Arena, Options, format_html, parse_document};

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
    o.render.sourcepos = true;
    // `render.unsafe_` stays at its default (false): raw HTML is omitted
    // and `javascript:` / `data:` link URLs are dropped by comrak.
    o
}

pub fn render(md: &str, opts: &RenderOptions) -> String {
    let arena = Arena::new();
    let options = options();
    let md = angle_bracket_image_paths(md);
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
/// (single line, no title, outside fenced code) so it parses as an image.
/// Line count and line starts are unchanged, so `data-sourcepos` lines hold.
fn angle_bracket_image_paths(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    let mut fence: Option<char> = None;
    for (n, line) in md.split('\n').enumerate() {
        if n > 0 {
            out.push('\n');
        }
        let t = line.trim_start();
        let marker = if t.starts_with("```") {
            Some('`')
        } else if t.starts_with("~~~") {
            Some('~')
        } else {
            None
        };
        if let Some(m) = marker {
            fence = match fence {
                None => Some(m),
                Some(open) if open == m => None,
                other => other,
            };
            out.push_str(line);
        } else if fence.is_none() && line.contains("![") {
            out.push_str(&wrap_spaced_destinations(line));
        } else {
            out.push_str(line);
        }
    }
    out
}

fn wrap_spaced_destinations(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 4);
    let mut rest = line;
    while let Some(i) = rest.find("](") {
        let (head, tail) = rest.split_at(i + 2);
        out.push_str(head);
        let Some(end) = tail.find(')') else {
            rest = tail;
            break;
        };
        let dest = &tail[..end];
        let plain = dest.contains(' ')
            && !dest.starts_with('<')
            && !dest.contains('"')
            && !dest.contains('\'')
            && !dest.contains('<')
            && !dest.contains('>');
        if plain && head.contains("![") {
            out.push('<');
            out.push_str(dest);
            out.push('>');
        } else {
            out.push_str(dest);
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// `img/a b.png` -> `<base>doc/img/a%20b.png`. Absolute URLs (any scheme)
/// and absolute paths are left alone: the CSP blocks remote images and the
/// asset handler refuses anything outside the document folder (spec §7.2).
fn rewrite_image_url(url: &str, base: &str) -> Option<String> {
    if url.contains(':') || url.starts_with('/') || url.starts_with('\\') {
        return None;
    }
    let rel = url.strip_prefix("./").unwrap_or(url);
    Some(format!("{base}doc/{}", percent_encode_path(rel)))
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
