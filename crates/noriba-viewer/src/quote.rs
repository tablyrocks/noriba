//! Copy formats (spec §4.5): `Quote` = `<path>:<line>[-<line>] "<text>"`,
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

pub struct Selection<'a> {
    pub text: &'a str,
    pub start_line: u32,
    pub end_line: u32,
}

pub fn format_copy(sel: &Selection, format: CopyFormat, doc: &Path, cwd: Option<&Path>) -> String {
    match format {
        CopyFormat::Plain => sel.text.to_string(),
        CopyFormat::Quote => {
            let lines = if sel.end_line > sel.start_line {
                format!("{}-{}", sel.start_line, sel.end_line)
            } else {
                sel.start_line.to_string()
            };
            let text = sel.text.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("{}:{lines} \"{text}\"", display_path(doc, cwd))
        }
    }
}

/// `doc` relative to `cwd` when it is inside it, otherwise absolute. The
/// separators are the platform's (`strip_prefix` keeps them).
pub fn display_path(doc: &Path, cwd: Option<&Path>) -> String {
    match cwd.and_then(|c| doc.strip_prefix(c).ok()) {
        Some(rel) if !rel.as_os_str().is_empty() => rel.display().to_string(),
        _ => doc.display().to_string(),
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
        }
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
        let unc = Path::new(r"\wsl.localhost\Ubuntu\home\u\a b.md");
        assert_eq!(
            display_path(unc, Some(Path::new(r"\wsl.localhost\Ubuntu\home\u"))),
            "a b.md"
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
