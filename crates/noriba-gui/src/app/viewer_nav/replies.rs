//! IPC reply formatting, string constants and match truncation for viewer navigation.

use std::path::Path;

pub(super) use noriba_viewer::find::MAX_MATCHES;
use noriba_viewer::find::{FindError, find_in_text, fold};
use noriba_viewer::location::{Location, format_location};
use noriba_viewer::protocol::{JumpTarget, OutlineItem, PdfMatch};
use noriba_viewer::resolve::{DocumentKind, document_kind};

use crate::viewer::state::{DocContent, FoundMatch};

pub(super) const NO_FILE: &str = "no file is open in the viewer";
pub(super) const LOADING: &str = "the document is still loading, retry";
pub(super) const NOT_ON_SCREEN: &str = "the PDF is not on screen (switch to this terminal and show the window), so it cannot be searched";
pub(super) const NO_ANSWER: &str = "the viewer page did not answer";
pub(super) const PDF_BY_PAGE: &str = "a PDF is addressed by page (p.3), not by line";
pub(super) const TEXT_BY_LINE: &str =
    "a Markdown or source file is addressed by line (12), not by page";
pub(super) const IMAGE_NO_PLACE: &str = "an image has no lines or pages to address";
pub(super) const NO_PREVIOUS_FIND: &str = "no previous find";
pub(super) const BACKGROUND: &str = " (shown when this terminal is active)";
/// How many characters of a line a `goto` reply quotes.
pub(super) const LINE_TEXT_CHARS: usize = 80;
/// How many characters of an excerpt or outline title a reply quotes.
pub(super) const MAX_TEXT_CHARS: usize = 200;

/// Document or page text made safe for the CLI's stdout (spec §7): every
/// control character (C0, DEL, C1) is dropped, as `txt_value` does, so a
/// file or a PDF bookmark cannot write escape sequences into the agent's
/// terminal, and the result is capped at `MAX_TEXT_CHARS`.
pub(super) fn clean(s: &str) -> String {
    s.chars()
        .filter(|&c| !(c.is_control() || ('\u{80}'..='\u{9f}').contains(&c)))
        .take(MAX_TEXT_CHARS)
        .collect()
}

/// The page's matches with at most `MAX_MATCHES` kept (spec §7); a longer
/// list counts as truncated.
pub(super) fn cap_matches(mut matches: Vec<PdfMatch>, truncated: bool) -> (Vec<PdfMatch>, bool) {
    let over = matches.len() > MAX_MATCHES;
    matches.truncate(MAX_MATCHES);
    (matches, truncated || over)
}

/// The number of lines in `text` as the page numbers them: a final newline
/// does not start another line, and an empty text still has line 1.
pub(super) fn line_count(text: &str) -> u32 {
    u32::try_from(text.lines().count().max(1)).unwrap_or(u32::MAX)
}

/// Line `line` (1-based) folded as `find` folds it, cut to 80 characters.
pub(super) fn line_text(text: &str, line: u32) -> String {
    let raw = text
        .lines()
        .nth(line.saturating_sub(1) as usize)
        .unwrap_or("");
    clean(fold(raw).trim())
        .chars()
        .take(LINE_TEXT_CHARS)
        .collect()
}

/// The kind name `view status` shows: `Markdown`, `PDF`, the language or
/// the image format.
pub(super) fn kind_name(path: &Path, content: Option<&DocContent>) -> &'static str {
    let kind = match content {
        Some(DocContent::Markdown { .. }) => DocumentKind::Markdown,
        Some(DocContent::Pdf { .. }) => DocumentKind::Pdf,
        Some(DocContent::Code { .. }) => DocumentKind::Code,
        Some(DocContent::Image { .. }) => DocumentKind::Image,
        Some(DocContent::Mermaid { .. }) => DocumentKind::Mermaid,
        None => document_kind(path),
    };
    kind.label(path)
}

/// The searchable text of a Markdown (its source) or source file.
pub(super) fn source_text(content: &DocContent) -> Option<&str> {
    match content {
        DocContent::Markdown { raw, .. } => Some(raw),
        DocContent::Code { text, .. } => Some(text),
        DocContent::Pdf { .. } | DocContent::Image { .. } | DocContent::Mermaid { .. } => None,
    }
}

/// `1 match`, `3 matches`, `100+ matches` (every reply counts this way).
pub(super) fn matches_text(n: usize, truncated: bool) -> String {
    match (n, truncated) {
        (n, true) => format!("{n}+ matches"),
        (1, false) => "1 match".to_string(),
        (n, false) => format!("{n} matches"),
    }
}

/// A location in the quote form: `docs/plan.md:12-20` / `paper.pdf p.3`.
pub(super) fn location_text(path: &str, loc: Location) -> String {
    match loc {
        Location::Lines { .. } => format!("{path}:{}", format_location(loc)),
        Location::Pages { .. } => format!("{path} {}", format_location(loc)),
    }
}

/// Refuse a location whose unit does not fit the file's kind (by extension,
/// so a file not loaded yet is refused too).
pub(super) fn check_unit(path: &Path, at: Location) -> Result<(), String> {
    let kind = document_kind(path);
    if matches!(kind, DocumentKind::Image | DocumentKind::Mermaid) {
        return Err(IMAGE_NO_PLACE.into());
    }
    match (kind.has_pages(), at.is_pages()) {
        (true, false) => Err(PDF_BY_PAGE.into()),
        (false, true) => Err(TEXT_BY_LINE.into()),
        _ => Ok(()),
    }
}

pub(super) fn text_matches(text: &str, query: &str) -> Result<(Vec<FoundMatch>, bool), String> {
    let (found, truncated) = find_in_text(text, query).map_err(|e| match e {
        FindError::EmptyQuery => "nothing to find (the search text is empty)".to_string(),
    })?;
    let matches = found
        .into_iter()
        .map(|m| FoundMatch {
            location: Location::Lines {
                first: m.first_line,
                last: m.last_line,
            },
            excerpt: clean(&m.excerpt),
            target: JumpTarget::Lines {
                first: m.first_line,
                last: m.last_line,
                text: Some(m.matched),
            },
        })
        .collect();
    Ok((matches, truncated))
}

pub(super) fn pdf_matches(matches: Vec<PdfMatch>) -> Vec<FoundMatch> {
    matches
        .into_iter()
        .map(|m| FoundMatch {
            location: Location::Pages {
                first: m.page,
                last: m.page,
            },
            excerpt: clean(&m.excerpt),
            target: JumpTarget::PdfMatch {
                page: m.page,
                start: m.start,
                end: m.end,
            },
        })
        .collect()
}

pub(super) fn outline_text_rows(items: &[OutlineItem]) -> String {
    items
        .iter()
        .map(|i| {
            let line = i.line.map_or_else(|| "?".to_string(), |l| l.to_string());
            format!(
                "{line}  {} {}",
                "#".repeat(usize::from(i.level)),
                clean(&i.title)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn outline_pdf_rows(items: &[OutlineItem]) -> String {
    items
        .iter()
        .map(|i| {
            let page = i.page.map_or_else(|| "?".to_string(), |p| p.to_string());
            let indent = "  ".repeat(usize::from(i.level.saturating_sub(1)));
            format!("p.{page}  {indent}{}", clean(&i.title))
        })
        .collect::<Vec<_>>()
        .join("\n")
}
