//! v0.4.14: REP repeats the preceding graphic character.
use super::super::*;

fn row_text(t: &Terminal, row: u16) -> String {
    (0..t.cols())
        .map(|c| t.cell(c, row).ch)
        .collect::<String>()
        .trim_end()
        .to_string()
}

#[test]
fn rep_repeats_the_last_ascii_char() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"a\x1b[3b");
    assert_eq!(row_text(&t, 0), "aaaa");
    assert_eq!(t.cursor(), Cursor { col: 4, row: 0 });
}

#[test]
fn rep_defaults_to_one() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"a\x1b[b");
    assert_eq!(row_text(&t, 0), "aa");
}

#[test]
fn rep_repeats_a_wide_char() {
    let mut t = Terminal::new(10, 3);
    t.feed("あ\x1b[2b".as_bytes());
    assert_eq!(t.cell(0, 0).ch, 'あ');
    assert_eq!(t.cell(2, 0).ch, 'あ');
    assert_eq!(t.cell(4, 0).ch, 'あ');
    assert_eq!(t.cursor().col, 6);
}

#[test]
fn rep_repeats_a_whole_cluster() {
    let mut t = Terminal::new(10, 3);
    t.feed("👨\u{200D}👩\x1b[1b".as_bytes());
    assert_eq!(t.cell(2, 0).text.as_deref(), Some("👨\u{200D}👩"));
}

#[test]
fn rep_wraps_like_ordinary_output() {
    let mut t = Terminal::new(5, 3);
    t.feed(b"a\x1b[6b");
    assert_eq!(row_text(&t, 0), "aaaaa");
    assert_eq!(row_text(&t, 1), "aa");
    assert!(t.row_wrapped(1));
}

#[test]
fn rep_after_a_control_or_other_sequence_does_nothing() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"a\r\x1b[3b");
    assert_eq!(row_text(&t, 0), "a");
    let mut t = Terminal::new(10, 3);
    t.feed(b"a\x1b[1m\x1b[3b");
    assert_eq!(row_text(&t, 0), "a");
}

#[test]
fn rep_without_a_prior_char_does_nothing() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[5b");
    assert_eq!(row_text(&t, 0), "");
}

#[test]
fn rep_after_rep_keeps_repeating_the_same_char() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"a\x1b[2b\x1b[2b");
    assert_eq!(row_text(&t, 0), "aaaaa");
}

#[test]
fn rep_count_is_capped_at_one_screenful() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"a\x1b[65535b");
    // 1 + 30 glyphs in a 10x3 screen → exactly one row scrolled off.
    assert_eq!(t.scrollback_len(), 1);
}
