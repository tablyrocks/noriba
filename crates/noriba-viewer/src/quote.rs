//! Copy formats (spec §4.5): `Quote` = `<path>:<line>[-<line>] "<text>"`
//! (Markdown) or `<path> p.<page>[-<page>] "<text>"` (PDF, v0.5.8),
//! `Plain` = the selected text as is.

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CopyFormat {
    #[default]
    Quote,
    Plain,
}

/// What `start_line` / `end_line` of a selection count (v0.5.8): source
/// lines (Markdown) or pages (PDF).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CopyUnit {
    #[default]
    Line,
    Page,
}

pub struct Selection<'a> {
    pub text: &'a str,
    pub start_line: u32,
    pub end_line: u32,
    pub unit: CopyUnit,
}

pub fn format_copy(sel: &Selection, format: CopyFormat, doc: &Path, cwd: Option<&Path>) -> String {
    match format {
        CopyFormat::Plain => sel.text.to_string(),
        CopyFormat::Quote => {
            let range = if sel.end_line > sel.start_line {
                format!("{}-{}", sel.start_line, sel.end_line)
            } else {
                sel.start_line.to_string()
            };
            let text = sel.text.split_whitespace().collect::<Vec<_>>().join(" ");
            let path = display_path(doc, cwd);
            match sel.unit {
                CopyUnit::Line => format!("{path}:{range} \"{text}\""),
                CopyUnit::Page => format!("{path} p.{range} \"{text}\""),
            }
        }
    }
}

/// `doc` relative to `cwd` when it is inside it, otherwise absolute. The
/// separators are the platform's (`strip_prefix` keeps them).
///
/// A POSIX `cwd` (starting with `/`) next to a Windows-form `doc` is a WSL
/// terminal (its cwd is the raw OSC 7 path): the document is converted to the
/// path the WSL shell sees (`\\wsl.localhost\<distro>\rest` -> `/rest`,
/// `X:\rest` -> `/mnt/x/rest`) and made relative with `/` separators, so an
/// agent inside WSL can open what is quoted. The conversion is pure string
/// work and behaves the same on every OS.
pub fn display_path(doc: &Path, cwd: Option<&Path>) -> String {
    if let Some(c) = cwd {
        let cwd_text = c.to_string_lossy();
        if cwd_text.starts_with('/')
            && let Some(posix) = wsl_posix_form(&doc.to_string_lossy())
        {
            return posix_relative(&posix, &cwd_text);
        }
    }
    match cwd.and_then(|c| doc.strip_prefix(c).ok()) {
        Some(rel) if !rel.as_os_str().is_empty() => rel.display().to_string(),
        _ => doc.display().to_string(),
    }
}

/// The path a WSL shell sees for a Windows-form path: a `\\wsl.localhost\`
/// or `\\wsl$\` share (also the `\\?\UNC\` verbatim forms) becomes the
/// distro-root path, a drive path `X:\rest` (also `\\?\X:\rest`) becomes
/// `/mnt/x/rest`. `None` for anything else (a POSIX path, another UNC share,
/// a relative path).
fn wsl_posix_form(path: &str) -> Option<String> {
    let p = path.replace('/', r"\");
    let p = if let Some(rest) = p.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = p.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        p
    };
    if let Some(rest) = p.strip_prefix(r"\\") {
        let mut parts = rest.split('\\');
        let host = parts.next()?.to_ascii_lowercase();
        if host != "wsl.localhost" && host != "wsl$" {
            return None;
        }
        // The distro name.
        parts.next().filter(|d| !d.is_empty())?;
        let segs: Vec<&str> = parts.filter(|s| !s.is_empty()).collect();
        return Some(format!("/{}", segs.join("/")));
    }
    let bytes = p.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let rest = &p[2..];
        if !rest.is_empty() && !rest.starts_with('\\') {
            // `C:foo` is drive-relative, not absolute.
            return None;
        }
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let segs: Vec<&str> = rest.split('\\').filter(|s| !s.is_empty()).collect();
        return Some(if segs.is_empty() {
            format!("/mnt/{drive}")
        } else {
            format!("/mnt/{drive}/{}", segs.join("/"))
        });
    }
    None
}

/// `doc` relative to `cwd` (both POSIX absolute) when strictly inside it,
/// otherwise `doc` itself.
fn posix_relative(doc: &str, cwd: &str) -> String {
    let base = cwd.trim_end_matches('/');
    let rest = if base.is_empty() {
        doc.strip_prefix('/')
    } else {
        doc.strip_prefix(base).and_then(|r| r.strip_prefix('/'))
    };
    match rest {
        Some(rel) if !rel.is_empty() => rel.to_string(),
        _ => doc.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn sel(text: &str, a: u32, b: u32) -> Selection<'_> {
        Selection {
            text,
            start_line: a,
            end_line: b,
            unit: CopyUnit::Line,
        }
    }

    fn page_sel(text: &str, a: u32, b: u32) -> Selection<'_> {
        Selection {
            text,
            start_line: a,
            end_line: b,
            unit: CopyUnit::Page,
        }
    }

    #[test]
    fn a_pdf_quote_names_the_page() {
        let out = format_copy(
            &page_sel("引用  テキスト", 3, 3),
            CopyFormat::Quote,
            Path::new("/w/docs/report.pdf"),
            Some(Path::new("/w")),
        );
        assert_eq!(out, "docs/report.pdf p.3 \"引用 テキスト\"");
    }

    #[test]
    fn a_pdf_quote_across_pages_names_the_range() {
        let out = format_copy(
            &page_sel(
                "a
b", 3, 4,
            ),
            CopyFormat::Quote,
            Path::new("/w/report.pdf"),
            Some(Path::new("/w")),
        );
        assert_eq!(out, "report.pdf p.3-4 \"a b\"");
        let plain = format_copy(
            &page_sel(
                "a
b", 3, 4,
            ),
            CopyFormat::Plain,
            Path::new("/w/r.pdf"),
            None,
        );
        assert_eq!(
            plain,
            "a
b"
        );
    }

    #[test]
    fn single_line_quote_has_one_line_number() {
        let out = format_copy(
            &sel("hello", 12, 12),
            CopyFormat::Quote,
            Path::new("/w/README.md"),
            Some(Path::new("/w")),
        );
        assert_eq!(out, "README.md:12 \"hello\"");
    }

    #[test]
    fn multi_line_quote_has_a_range_and_one_line_text() {
        let out = format_copy(
            &sel("a\n  b\r\nc", 12, 15),
            CopyFormat::Quote,
            Path::new("/w/docs/d.md"),
            Some(Path::new("/w")),
        );
        assert_eq!(out, "docs/d.md:12-15 \"a b c\"");
    }

    #[test]
    fn plain_is_the_text_unchanged() {
        let out = format_copy(
            &sel("a\nb", 1, 2),
            CopyFormat::Plain,
            Path::new("/w/x.md"),
            None,
        );
        assert_eq!(out, "a\nb");
    }

    #[test]
    fn path_outside_cwd_or_unknown_cwd_is_absolute() {
        assert_eq!(
            display_path(Path::new("/other/x.md"), Some(Path::new("/w"))),
            "/other/x.md"
        );
        assert_eq!(display_path(Path::new("/w/x.md"), None), "/w/x.md");
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_keep_backslashes_and_unicode() {
        let doc = Path::new(r"C:\Users\洋一郎\My Docs\設計.md");
        let cwd = Path::new(r"C:\Users\洋一郎");
        assert_eq!(display_path(doc, Some(cwd)), r"My Docs\設計.md");
        let unc = Path::new(r"\\wsl.localhost\Ubuntu\home\u\a b.md");
        assert_eq!(
            display_path(unc, Some(Path::new(r"\\wsl.localhost\Ubuntu\home\u"))),
            "a b.md"
        );
    }

    #[test]
    fn wsl_cwd_quotes_a_unc_document_relative_with_slashes() {
        let cwd = Path::new("/home/u/proj");
        for doc in [
            r"\\wsl.localhost\Ubuntu\home\u\proj\docs\a.md",
            r"\\wsl$\Ubuntu\home\u\proj\docs\a.md",
            r"\\?\UNC\wsl.localhost\Ubuntu\home\u\proj\docs\a.md",
            r"\\?\UNC\WSL$\Ubuntu\home\u\proj\docs\a.md",
        ] {
            assert_eq!(
                display_path(Path::new(doc), Some(cwd)),
                "docs/a.md",
                "{doc}"
            );
        }
        // A trailing slash on the cwd changes nothing.
        assert_eq!(
            display_path(
                Path::new(r"\\wsl.localhost\Ubuntu\home\u\proj\a.md"),
                Some(Path::new("/home/u/proj/"))
            ),
            "a.md"
        );
    }

    #[test]
    fn wsl_cwd_quotes_a_document_outside_it_as_a_posix_absolute_path() {
        let cwd = Path::new("/home/u/proj");
        assert_eq!(
            display_path(
                Path::new(r"\\wsl.localhost\Ubuntu\home\u\other\a.md"),
                Some(cwd)
            ),
            "/home/u/other/a.md"
        );
        // A sibling whose name extends the cwd's last component is outside.
        assert_eq!(
            display_path(
                Path::new(r"\\wsl.localhost\Ubuntu\home\u\project2\a.md"),
                Some(cwd)
            ),
            "/home/u/project2/a.md"
        );
    }

    #[test]
    fn wsl_cwd_quotes_a_drive_document_under_mnt() {
        let doc = Path::new(r"C:\Users\u\a.md");
        assert_eq!(
            display_path(doc, Some(Path::new("/home/u/proj"))),
            "/mnt/c/Users/u/a.md"
        );
        assert_eq!(display_path(doc, Some(Path::new("/mnt/c/Users"))), "u/a.md");
        assert_eq!(
            display_path(doc, Some(Path::new("/"))),
            "mnt/c/Users/u/a.md"
        );
    }

    #[test]
    fn embedded_double_quotes_are_kept_verbatim() {
        let out = format_copy(
            &sel("say \"hi\"", 3, 3),
            CopyFormat::Quote,
            Path::new("/w/x.md"),
            Some(Path::new("/w")),
        );
        assert_eq!(out, "x.md:3 \"say \"hi\"\"");
    }
}
