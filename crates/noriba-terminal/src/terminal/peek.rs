//! #383: the live screen as text, for `noriba-cli terminal peek`.

use super::Terminal;
use super::ops::extract_row_slice;

impl Terminal {
    /// The last `lines` rows of the live screen as text, one String per row,
    /// counted after the blank rows at the bottom are dropped. Reads the live
    /// rows (not the user's scroll position); a wide glyph and a grapheme
    /// cluster print once; trailing spaces are trimmed. Characters are
    /// returned as stored: the caller strips what it must not print.
    pub fn live_text_tail(&self, lines: u16) -> Vec<String> {
        let mut rows: Vec<String> = self
            .live_rows()
            .map(|row| {
                let last = row.cells.len().saturating_sub(1).min(u16::MAX as usize) as u16;
                extract_row_slice(row, 0, last)
                    .trim_end_matches(' ')
                    .to_string()
            })
            .collect();
        while rows.last().is_some_and(String::is_empty) {
            rows.pop();
        }
        let keep = (lines as usize).min(rows.len());
        rows.split_off(rows.len() - keep)
    }
}
