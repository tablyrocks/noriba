//! #383: `Terminal::live_text_tail`, the live screen as text for `terminal peek`.
use super::super::*;

fn term(cols: u16, rows: u16, bytes: &str) -> Terminal {
    let mut t = Terminal::new(cols, rows);
    t.feed(bytes.as_bytes());
    t
}

#[test]
fn rows_lose_trailing_spaces_but_keep_other_blanks() {
    let t = term(20, 4, "ab   \r\n\u{3000}x\u{3000}");
    assert_eq!(t.live_text_tail(4), vec!["ab", "\u{3000}x\u{3000}"]);
}

#[test]
fn a_wide_glyph_and_a_cluster_print_once() {
    let t = term(20, 4, "こんにちは\r\ne\u{301}!");
    assert_eq!(t.live_text_tail(4), vec!["こんにちは", "e\u{301}!"]);
}

#[test]
fn blank_rows_at_the_bottom_are_dropped_before_counting() {
    let t = term(10, 6, "a\r\n\r\nb\r\n");
    assert_eq!(t.live_text_tail(6), vec!["a", "", "b"]);
    assert_eq!(t.live_text_tail(2), vec!["", "b"]);
    assert_eq!(t.live_text_tail(1), vec!["b"]);
}

#[test]
fn an_empty_screen_gives_nothing() {
    let t = Terminal::new(10, 4);
    assert!(t.live_text_tail(4).is_empty());
}

#[test]
fn more_lines_than_the_screen_gives_the_whole_screen() {
    let t = term(10, 3, "1\r\n2\r\n3");
    assert_eq!(t.live_text_tail(u16::MAX), vec!["1", "2", "3"]);
}

#[test]
fn the_user_scroll_position_does_not_matter() {
    let mut t = Terminal::new(10, 4);
    for i in 0..30 {
        t.feed(format!("line{i}\r\n").as_bytes());
    }
    let live = t.live_text_tail(4);
    t.scroll_by(5);
    assert!(!t.is_live());
    assert_eq!(t.live_text_tail(4), live);
    assert_eq!(live.last().map(String::as_str), Some("line29"));
}

#[test]
fn the_alternate_screen_is_read_while_it_is_on() {
    let mut t = term(10, 4, "main");
    t.feed(b"\x1b[?1049h\x1b[Halt");
    assert_eq!(t.live_text_tail(4), vec!["alt"]);
    t.feed(b"\x1b[?1049l");
    assert_eq!(t.live_text_tail(4), vec!["main"]);
}

#[test]
fn a_soft_wrapped_line_stays_one_string_per_screen_row() {
    let t = term(10, 4, "abcdefghijKLM");
    assert_eq!(t.live_text_tail(4), vec!["abcdefghij", "KLM"]);
}
