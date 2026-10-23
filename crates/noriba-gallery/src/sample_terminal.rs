//! Canned terminal output for the ScaledTerminalRenderer showcase.
//!
//! Fixed bytes rather than a live ConPTY: the question this widget
//! answers is "is a 0.45x preview readable", and a visual answer needs
//! the same picture every run. A live shell would also drag noriba-pty
//! and a wake-up path into the gallery for no gain.
//!
//! The content is a deliberate worst case — SGR colour, full-width
//! Japanese, box drawing and emoji clusters all in the same frame —
//! because a preview that stays readable for ASCII log lines and falls
//! apart on a CJK path has not answered the question.
//!
//! "Cluster" here means the multi-codepoint grapheme sequences this
//! stack already has to shape specially (see
//! `noriba-terminal/tests/emoji_cluster.rs` and
//! `noriba-render/tests/device_smoke.rs`): a ZWJ-joined family and a
//! regional-indicator flag pair, both stored as `Cell::text` rather
//! than a bare `char`. A single-codepoint emoji would silently skip
//! `GridPainter`'s `draw_cluster` path, which is exactly the path most
//! likely to degrade at a 0.4-0.6x scale.

use noriba_terminal::Terminal;

const SAMPLE: &[u8] = b"\x1b[32m$ pnpm dev\x1b[0m\r\n\
\x1b[38;2;120;200;255m  ready on http://localhost:3000\x1b[0m\r\n\
  env loaded .env.local\r\n\
\xe2\x94\x8c\xe2\x94\x80 \xe6\x97\xa5\xe6\x9c\xac\xe8\xaa\x9e\xe3\x81\xae\xe8\xa1\xa8\xe7\xa4\xba \xe2\x94\x80\xe2\x94\x90\r\n\
\xe2\x94\x94\xe2\x94\x80 \xf0\x9f\x91\xa8\xe2\x80\x8d\xf0\x9f\x91\xa9\xe2\x80\x8d\xf0\x9f\x91\xa7 \xf0\x9f\x87\xaf\xf0\x9f\x87\xb5 done \xe2\x94\x80\xe2\x94\x98\r\n\
\x1b[33m  GET /api/v1/cart 200\x1b[0m\r\n\
\x1b[33m  GET /api/session 200\x1b[0m\r\n\
  compiled /checkout in 412ms\r\n\
  fast refresh enabled\r\n\
$ ";

/// The URL on row 1 of the sample as the hovered link:
/// `(screen_row, start_col, end_col_inclusive)`.
pub const LINK_SPANS: [(u16, u16, u16); 1] = [(1, 11, 31)];

/// A `Terminal` primed with the canned sample, ready to hand rows to
/// `GridPainter::paint`.
pub fn build(cols: u16, rows: u16) -> Terminal {
    let mut term = Terminal::new(cols.max(1), rows.max(1));
    term.feed(SAMPLE);
    term
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_fills_more_than_one_row() {
        let term = build(40, 12);
        let non_blank = (0..term.viewport_rows())
            .filter_map(|r| term.visible_row(r))
            .filter(|row| row.cells.iter().any(|c| c.ch != ' '))
            .count();
        assert!(
            non_blank >= 5,
            "expected at least 5 populated rows, got {non_blank}"
        );
    }

    #[test]
    fn the_sample_carries_explicit_colours() {
        let term = build(40, 12);
        let has_colour = (0..term.viewport_rows())
            .filter_map(|r| term.visible_row(r))
            .any(|row| {
                row.cells
                    .iter()
                    .any(|c| c.fg != noriba_terminal::Color::Default)
            });
        assert!(has_colour, "sample should exercise SGR colour");
    }

    #[test]
    fn the_link_span_covers_exactly_the_sample_url() {
        let term = build(60, 18);
        let (row, from, to) = LINK_SPANS[0];
        let text: String = term.visible_row(row).expect("row").cells[from as usize..=to as usize]
            .iter()
            .map(|c| c.ch)
            .collect();
        assert_eq!(text, "http://localhost:3000");
    }

    #[test]
    fn the_sample_carries_wide_characters() {
        let term = build(40, 12);
        let has_wide = (0..term.viewport_rows())
            .filter_map(|r| term.visible_row(r))
            .any(|row| {
                row.cells
                    .iter()
                    .any(|c| noriba_terminal::char_cell_width(c.ch) == 2)
            });
        assert!(has_wide, "sample should exercise full-width cells");
    }
}
