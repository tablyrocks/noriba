//! DCS / SOS / PM / APC strings are consumed by the VT parser and never
//! reach the screen (#4). Claude Code sends a Kitty graphics support query
//! (APC) at start-up whose payload used to be printed into its input area.
use noriba_terminal::{Cursor, Terminal};

const CLAUDE_CODE_KITTY_QUERY: &[u8] = b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";

/// Text of live-viewport row `row`, trailing blanks trimmed.
fn row_text(t: &Terminal, row: u16) -> String {
    let s: String = (0..t.cols()).map(|c| t.cell(c, row).ch).collect();
    s.trim_end().to_string()
}

#[test]
fn claude_code_kitty_graphics_query_leaves_no_text() {
    let mut t = Terminal::new(80, 24);
    t.process(CLAUDE_CODE_KITTY_QUERY);
    assert_eq!(row_text(&t, 0), "");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
    assert!(t.drain_out().is_empty(), "no reply to the query");
}

#[test]
fn query_split_across_reads_leaves_no_text() {
    for split in 1..CLAUDE_CODE_KITTY_QUERY.len() {
        let mut t = Terminal::new(80, 24);
        let (a, b) = CLAUDE_CODE_KITTY_QUERY.split_at(split);
        t.process(a);
        t.process(b);
        assert_eq!(row_text(&t, 0), "", "split at {split}");
        assert_eq!(t.cursor(), Cursor { col: 0, row: 0 }, "split at {split}");
    }
}

#[test]
fn bel_inside_a_dcs_string_does_not_ring() {
    let mut t = Terminal::new(80, 24);
    t.process(b"\x1bPq\x07\x07\x1b\\");
    assert_eq!(t.take_bell_events(), 0);
    t.process(b"\x07");
    assert_eq!(t.take_bell_events(), 1, "a plain BEL still rings");
}

#[test]
fn text_around_a_string_is_printed() {
    let mut t = Terminal::new(80, 24);
    t.process(b"ab\x1b_Gx\x1b\\cd");
    assert_eq!(row_text(&t, 0), "abcd");
    assert_eq!(t.cursor(), Cursor { col: 4, row: 0 });
}
