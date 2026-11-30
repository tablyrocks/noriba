//! Finding the path or URL under a cell (#3).
//!
//! `Terminal::link_at` prefers an OSC 8 hyperlink on the cell; otherwise it
//! joins the logical line (rows chained by `wrapped`) into one string, runs
//! the pure scanner [`find_links`] over it and maps the match back to
//! screen cells. Wide glyphs and cluster text map to their leader column.

use super::Terminal;
use super::vt::osc::percent_decode;
use super::width::{char_cell_width, cluster_cell_width};
use crate::cell::Cell;
use std::ops::Range;

/// How many rows above / below the probed row a logical line is followed.
/// A shell that prints megabytes without a newline must not make every
/// hover scan the whole chain.
const MAX_LINK_ROWS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// An http / https URL.
    Url(String),
    /// A path as written (relative, absolute, or the path of a `file://`
    /// URI), with the optional 1-based line number that followed it.
    Path { text: String, line: Option<u32> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkHit {
    pub target: LinkTarget,
    /// `(screen_row, start_col, end_col_inclusive)`; parts of the link
    /// outside the viewport are omitted.
    pub spans: Vec<(u16, u16, u16)>,
    /// The visible text of an OSC 8 hyperlink (what the user sees, which can
    /// differ from `target`); `None` for a path / URL found by the scanner.
    /// It never reaches the mirror: OSC 8 stays out of `WireCell`.
    pub shown: Option<String>,
}

fn is_delimiter(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '"' | '\'' | '`'
        )
        // CJK symbols and punctuation (incl. the ideographic space) and
        // fullwidth ASCII punctuation. Kana / kanji never end a token.
        || matches!(
            c,
            '\u{3000}'..='\u{303F}'
                | '\u{FF01}'..='\u{FF0F}'
                | '\u{FF1A}'..='\u{FF20}'
                | '\u{FF3B}'..='\u{FF40}'
                | '\u{FF5B}'..='\u{FF65}'
        )
}

fn starts_with_url(chars: &[char], at: usize) -> bool {
    let starts = |p: &str| {
        let n = p.chars().count();
        chars.len() >= at + n && chars[at..at + n].iter().copied().eq(p.chars())
    };
    starts("http://") || starts("https://")
}

fn is_trailing_punct(c: char) -> bool {
    matches!(c, '.' | ',' | ';' | ':' | '!' | '?')
}

/// Trailing ASCII digits preceded by `sep`: `("a.rs", "42")` for `a.rs:42`.
fn split_digits_suffix(s: &str, sep: char) -> Option<(&str, &str)> {
    let digits = s.chars().rev().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let cut = s.len() - digits;
    let before = s[..cut].strip_suffix(sep)?;
    Some((before, &s[cut..]))
}

/// Strip a trailing `:N`, `:N:M` or `:N-M`; `N >= 1` or nothing is stripped.
fn split_line_suffix(s: &str) -> (&str, Option<u32>) {
    let mut t = s;
    if let Some((pre, _)) = split_digits_suffix(t, '-')
        && split_digits_suffix(pre, ':').is_some()
    {
        t = pre;
    }
    let Some((base, n)) = split_digits_suffix(t, ':') else {
        return (s, None);
    };
    let (base, n) = match split_digits_suffix(base, ':') {
        Some((b2, n2)) => (b2, n2),
        None => (base, n),
    };
    match n.parse::<u32>() {
        Ok(n) if n >= 1 => (base, Some(n)),
        _ => (s, None),
    }
}

/// `name.ext` as the last path segment (ext: letter first, 1-10 ASCII alnum).
fn has_extension(base: &str) -> bool {
    let seg = base.rsplit(['/', '\\']).next().unwrap_or(base);
    let Some((name, ext)) = seg.rsplit_once('.') else {
        return false;
    };
    !name.is_empty()
        && (1..=10).contains(&ext.chars().count())
        && ext.chars().all(|c| c.is_ascii_alphanumeric())
        && ext.starts_with(|c: char| c.is_ascii_alphabetic())
}

/// Index of the first non-ASCII letter that directly follows a path's
/// extension (optionally plus a line suffix): `src/main.rsを修正` -> the `を`.
fn cut_after_extension(chars: &[char]) -> Option<usize> {
    (1..chars.len()).find(|&j| {
        let c = chars[j];
        if c.is_ascii() || !c.is_alphabetic() || !chars[j - 1].is_ascii_alphanumeric() {
            return false;
        }
        let prefix: String = chars[..j].iter().collect();
        has_extension(split_line_suffix(&prefix).0)
    })
}

fn is_path_like(base: &str) -> bool {
    if !base.chars().any(char::is_alphanumeric) {
        return false;
    }
    if base.contains('/') || base.contains('\\') {
        return true;
    }
    let Some((name, ext)) = base.rsplit_once('.') else {
        return false;
    };
    !name.is_empty()
        && (1..=10).contains(&ext.chars().count())
        && ext.chars().all(|c| c.is_ascii_alphanumeric())
        && ext.starts_with(|c: char| c.is_ascii_alphabetic())
}

/// Pure string detection: `(char range, target)` for every link in `line`.
/// The sidebar list (#298) uses it too, to find the target inside a line.
pub fn find_links(line: &str) -> Vec<(Range<usize>, LinkTarget)> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if is_delimiter(chars[i]) {
            i += 1;
            continue;
        }
        let start = i;
        let is_url = starts_with_url(&chars, start);
        let mut depth = 0usize;
        while i < chars.len() {
            let c = chars[i];
            if is_url {
                match c {
                    '(' => depth += 1,
                    ')' if depth == 0 => break,
                    ')' => depth -= 1,
                    // Hiragana is Japanese prose right after the URL
                    // (`…/aを見て`); kanji / katakana may be its path.
                    _ if is_delimiter(c) || ('\u{3040}'..='\u{309F}').contains(&c) => break,
                    _ => {}
                }
            } else if is_delimiter(c) {
                break;
            }
            i += 1;
        }
        let mut end = i;
        if !is_url && let Some(j) = cut_after_extension(&chars[start..end]) {
            end = start + j;
        }
        while end > start && is_trailing_punct(chars[end - 1]) {
            end -= 1;
        }
        if end == start {
            continue;
        }
        let text: String = chars[start..end].iter().collect();
        if is_url {
            let scheme_len = if text.starts_with("https://") { 8 } else { 7 };
            if text.chars().count() > scheme_len {
                out.push((start..end, LinkTarget::Url(text)));
            }
            continue;
        }
        let (base, line_no) = split_line_suffix(&text);
        if is_path_like(base) {
            out.push((
                start..end,
                LinkTarget::Path {
                    text: base.to_string(),
                    line: line_no,
                },
            ));
        }
    }
    out
}

/// The target of an OSC 8 URI (already limited to http / https / file).
/// A `file://` URI (scheme case-insensitive) names a local path only with
/// an empty host or `localhost`; any other host is no link.
fn target_of_uri(uri: &str) -> Option<LinkTarget> {
    const FILE: &str = "file://";
    if uri.len() >= FILE.len() && uri[..FILE.len()].eq_ignore_ascii_case(FILE) {
        let rest = &uri[FILE.len()..];
        let slash = rest.find('/')?;
        let host = &rest[..slash];
        if !(host.is_empty() || host.eq_ignore_ascii_case("localhost")) {
            return None;
        }
        let path = &rest[slash..];
        let mut text = percent_decode(path);
        let b = text.as_bytes();
        // `/C:/...` -> `C:/...` decided by shape, never by cfg.
        if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
            text.remove(0);
        }
        return Some(LinkTarget::Path { text, line: None });
    }
    Some(LinkTarget::Url(uri.to_string()))
}

/// The columns a cell's text takes (at least 1). Both the scanner's walk and
/// the OSC 8 text walk use it, so their wide-glyph skipping cannot drift.
fn cell_width(cell: &Cell) -> u16 {
    cell.text
        .as_deref()
        .map(cluster_cell_width)
        .unwrap_or_else(|| char_cell_width(cell.ch))
        .max(1)
}

/// One char of a logical line's text and the cells it occupies.
struct Slot {
    abs_row: usize,
    col: u16,
    width: u16,
}

impl Terminal {
    /// The link at screen cell `(screen_row, col)`: the OSC 8 hyperlink on
    /// that cell (its contiguous run), else a path / URL detected in the
    /// text of its logical line (soft-wrapped rows joined).
    pub fn link_at(&self, screen_row: u16, col: u16) -> Option<LinkHit> {
        let screen = self.active_screen();
        let abs = screen.viewport_top + screen_row as usize;
        if screen_row >= self.viewport_rows || abs >= screen.buffer.len() {
            return None;
        }
        let clicked = screen.buffer[abs].cells.get(col as usize)?;
        let top = self.line_top(abs).max(abs.saturating_sub(MAX_LINK_ROWS));
        let bottom = self.line_bottom(abs).min(abs + MAX_LINK_ROWS);

        if let Some(uri) = clicked.link.as_deref() {
            return self.osc8_hit(uri, abs, col, top, bottom);
        }

        let mut text = String::new();
        let mut slots: Vec<Slot> = Vec::new(); // one per char of `text`
        for r in top..=bottom {
            let cells = &screen.buffer[r].cells;
            let mut i = 0;
            while i < cells.len() {
                let cell = &cells[i];
                let width = cell_width(cell);
                let mut push = |c: char| {
                    text.push(c);
                    slots.push(Slot {
                        abs_row: r,
                        col: i as u16,
                        width,
                    });
                };
                match cell.text.as_deref() {
                    Some(t) => t.chars().for_each(&mut push),
                    None => push(cell.ch),
                }
                i += width as usize;
            }
        }
        let k = slots.iter().position(|s| {
            s.abs_row == abs && s.col <= col && (col as usize) < s.col as usize + s.width as usize
        })?;
        let (range, target) = find_links(&text)
            .into_iter()
            .find(|(range, _)| range.contains(&k))?;
        let spans = self.spans_of(
            slots[range]
                .iter()
                .map(|s| (s.abs_row, s.col, s.col + s.width - 1)),
        );
        Some(LinkHit {
            target,
            spans,
            shown: None,
        })
    }

    fn osc8_hit(
        &self,
        uri: &str,
        abs: usize,
        col: u16,
        top: usize,
        bottom: usize,
    ) -> Option<LinkHit> {
        let screen = self.active_screen();
        let cells: Vec<(usize, u16, bool)> = (top..=bottom)
            .flat_map(|r| {
                screen.buffer[r]
                    .cells
                    .iter()
                    .enumerate()
                    .map(move |(c, cell)| (r, c as u16, cell.link.as_deref() == Some(uri)))
            })
            .collect();
        let k = cells.iter().position(|&(r, c, _)| r == abs && c == col)?;
        let mut lo = k;
        while lo > 0 && cells[lo - 1].2 {
            lo -= 1;
        }
        let mut hi = k;
        while hi + 1 < cells.len() && cells[hi + 1].2 {
            hi += 1;
        }
        let spans = self.spans_of(cells[lo..=hi].iter().map(|&(r, c, _)| (r, c, c)));
        // The text of the run; the continuation cells of a wide glyph add
        // nothing, like the scanner's walk in `link_at`.
        let mut shown = String::new();
        let mut skip = 0u16;
        let mut skip_row = usize::MAX;
        for &(r, c, _) in &cells[lo..=hi] {
            if skip > 0 && r == skip_row {
                skip -= 1;
                continue;
            }
            let cell = &screen.buffer[r].cells[c as usize];
            let width = cell_width(cell);
            match cell.text.as_deref() {
                Some(t) => shown.push_str(t),
                None => shown.push(cell.ch),
            }
            skip = width - 1;
            skip_row = r;
        }
        Some(LinkHit {
            target: target_of_uri(uri)?,
            spans,
            shown: Some(shown),
        })
    }

    /// Merge `(abs_row, start, end)` pieces into per-row screen spans,
    /// dropping rows outside the viewport.
    fn spans_of(&self, pieces: impl Iterator<Item = (usize, u16, u16)>) -> Vec<(u16, u16, u16)> {
        let top = self.active_screen().viewport_top;
        let rows = self.viewport_rows as usize;
        let mut spans: Vec<(u16, u16, u16)> = Vec::new();
        let flush = |cur: Option<(usize, u16, u16)>, spans: &mut Vec<(u16, u16, u16)>| {
            if let Some((r, s, e)) = cur
                && r >= top
                && r - top < rows
            {
                spans.push(((r - top) as u16, s, e));
            }
        };
        let mut current: Option<(usize, u16, u16)> = None;
        for (r, s, e) in pieces {
            current = match current {
                Some((cr, cs, ce)) if cr == r => Some((cr, cs.min(s), ce.max(e))),
                other => {
                    flush(other, &mut spans);
                    Some((r, s, e))
                }
            };
        }
        flush(current, &mut spans);
        spans
    }
}
