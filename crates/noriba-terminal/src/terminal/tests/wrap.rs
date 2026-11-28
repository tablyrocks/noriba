//! v0.4.14: explicit pending wrap (deferred auto-wrap) and DECAWM.
use super::super::*;

fn row_text(t: &Terminal, row: u16) -> String {
    (0..t.cols())
        .map(|c| t.cell(c, row).ch)
        .collect::<String>()
        .trim_end()
        .to_string()
}

#[test]
fn printing_into_last_column_parks_cursor_there_with_pending_wrap() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789");
    assert_eq!(t.cursor(), Cursor { col: 9, row: 0 });
    assert!(t.active_screen().pending_wrap);
    assert_eq!(row_text(&t, 1), "");
}

#[test]
fn next_glyph_after_pending_wrap_starts_the_next_row_marked_wrapped() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789A");
    assert_eq!(t.cell(0, 1).ch, 'A');
    assert!(t.row_wrapped(1));
    assert_eq!(t.cursor(), Cursor { col: 1, row: 1 });
    assert!(!t.active_screen().pending_wrap);
}

#[test]
fn cr_clears_pending_wrap_and_stays_on_the_row() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789\rX");
    assert_eq!(row_text(&t, 0), "X123456789");
    assert_eq!(t.cursor(), Cursor { col: 1, row: 0 });
}

#[test]
fn bs_from_pending_wrap_moves_to_second_to_last_column() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789\x08");
    assert_eq!(t.cursor(), Cursor { col: 8, row: 0 });
    assert!(!t.active_screen().pending_wrap);
}

#[test]
fn cup_clears_pending_wrap() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789\x1b[1;5HX");
    assert_eq!(row_text(&t, 0), "0123X56789");
    assert_eq!(row_text(&t, 1), "");
    assert_eq!(t.cursor(), Cursor { col: 5, row: 0 });
}

#[test]
fn el1_at_pending_wrap_does_not_panic_and_clears_the_whole_row() {
    // Regression: before v0.4.14 the cursor sat at col == cols here and
    // `ESC[1K` indexed cells[cols] → index out of bounds.
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789\x1b[1K");
    assert_eq!(row_text(&t, 0), "");
}

#[test]
fn ed1_at_pending_wrap_does_not_panic() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"ab\r\n0123456789\x1b[1J");
    assert_eq!(row_text(&t, 0), "");
    assert_eq!(row_text(&t, 1), "");
}

#[test]
fn cpr_at_pending_wrap_reports_the_last_column() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789\x1b[6n");
    assert_eq!(t.drain_out(), b"\x1b[1;10R".to_vec());
}

#[test]
fn wide_char_filling_the_last_two_columns_parks_on_the_last_column() {
    let mut t = Terminal::new(10, 3);
    t.feed("01234567あ".as_bytes());
    assert_eq!(t.cell(8, 0).ch, 'あ');
    assert_eq!(t.cursor(), Cursor { col: 9, row: 0 });
    assert!(t.active_screen().pending_wrap);
}

#[test]
fn wide_char_that_does_not_fit_the_last_column_wraps_first() {
    let mut t = Terminal::new(10, 3);
    t.feed("012345678あ".as_bytes());
    assert_eq!(t.cell(9, 0).ch, ' ');
    assert_eq!(t.cell(0, 1).ch, 'あ');
    assert!(t.row_wrapped(1));
    assert_eq!(t.cursor(), Cursor { col: 2, row: 1 });
}

#[test]
fn autowrap_off_overwrites_the_last_column() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[?7l0123456789AB");
    assert_eq!(row_text(&t, 0), "012345678B");
    assert_eq!(row_text(&t, 1), "");
    assert_eq!(t.cursor(), Cursor { col: 9, row: 0 });
}

#[test]
fn autowrap_off_drops_a_wide_char_that_does_not_fit() {
    let mut t = Terminal::new(10, 3);
    t.feed("\x1b[?7l012345678あ".as_bytes());
    assert_eq!(row_text(&t, 0), "012345678");
    assert_eq!(row_text(&t, 1), "");
}

#[test]
fn autowrap_re_enabled_wraps_again() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[?7l\x1b[?7h0123456789A");
    assert_eq!(t.cell(0, 1).ch, 'A');
}

#[test]
fn pending_wrap_on_the_bottom_row_scrolls_on_the_next_glyph() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"0123456789\r\nabcdefghij");
    assert!(t.active_screen().pending_wrap);
    t.feed(b"Z");
    assert_eq!(row_text(&t, 0), "abcdefghij");
    assert_eq!(row_text(&t, 1), "Z");
    assert_eq!(t.scrollback_len(), 1);
}

#[test]
fn zwj_split_across_feeds_at_right_edge_still_joins() {
    let mut t = Terminal::new(10, 3);
    t.feed("01234567".as_bytes());
    t.feed("👨".as_bytes());
    assert!(t.active_screen().pending_wrap);
    t.feed("\u{200D}👩".as_bytes());
    assert_eq!(t.cell(8, 0).text.as_deref(), Some("👨\u{200D}👩"));
    assert_eq!(row_text(&t, 1), "");
}

#[test]
fn widening_resize_moves_a_pending_wrap_cursor_after_the_last_glyph() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789");
    t.resize(20, 3);
    // The logical cursor sat *after* '9'; with room to spare it lands on
    // the column after it and no wrap is pending any more.
    assert_eq!(t.cursor(), Cursor { col: 10, row: 0 });
    assert!(!t.active_screen().pending_wrap);
    t.feed(b"X");
    assert_eq!(row_text(&t, 0), "0123456789X");
    assert_eq!(row_text(&t, 1), "");
}

#[test]
fn narrowing_resize_keeps_the_last_glyph_before_the_cursor() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789");
    t.resize(6, 3);
    assert_eq!(row_text(&t, 0), "012345");
    assert_eq!(row_text(&t, 1), "6789");
    assert_eq!(t.cursor(), Cursor { col: 4, row: 1 });
    assert!(!t.active_screen().pending_wrap);
    t.feed(b"X");
    assert_eq!(row_text(&t, 1), "6789X");
}

#[test]
fn resize_that_ends_the_line_exactly_at_the_edge_keeps_the_wrap_pending() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789");
    t.resize(5, 3);
    assert_eq!(row_text(&t, 0), "01234");
    assert_eq!(row_text(&t, 1), "56789");
    assert_eq!(t.cursor(), Cursor { col: 4, row: 1 });
    assert!(t.active_screen().pending_wrap);
    t.feed(b"X");
    assert_eq!(row_text(&t, 1), "56789");
    assert_eq!(row_text(&t, 2), "X");
    assert!(t.active_screen().buffer[t.active_screen().viewport_top + 2].wrapped);
}

#[test]
fn rows_only_resize_preserves_pending_wrap() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789");
    t.resize(10, 5);
    assert_eq!(t.cursor(), Cursor { col: 9, row: 0 });
    assert!(t.active_screen().pending_wrap);
    t.feed(b"X");
    assert_eq!(row_text(&t, 0), "0123456789");
    assert_eq!(row_text(&t, 1), "X");
}

#[test]
fn widening_resize_on_the_alternate_screen_keeps_the_last_glyph() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[?1049h0123456789");
    t.resize(20, 3);
    t.feed(b"X");
    assert_eq!(row_text(&t, 0), "0123456789X");
    assert_eq!(row_text(&t, 1), "");
}

#[test]
fn resize_puts_a_cursor_on_a_chunk_boundary_at_the_start_of_the_next_row() {
    let mut t = Terminal::new(10, 3);
    // Cursor on '5' (no pending wrap); after narrowing to 5 columns '5'
    // starts the second row, and so must the cursor.
    t.feed(b"0123456789\r\x1b[5C");
    t.resize(5, 3);
    assert_eq!(t.cursor(), Cursor { col: 0, row: 1 });
    assert!(!t.active_screen().pending_wrap);
    t.feed(b"X");
    assert_eq!(row_text(&t, 1), "X6789");
}

#[test]
fn leaving_the_alternate_screen_clears_primary_pending_wrap() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789\x1b[?1049h\x1b[?1049lX");
    // The ?1049h save captured col 9; restoring must not leave a stale
    // pending wrap that would push `X` onto the next row.
    assert_eq!(t.cell(9, 0).ch, 'X');
    assert_eq!(row_text(&t, 1), "");
}

#[test]
fn vt_el_mode2_clears_wrapped_and_prevents_widening_join() {
    let mut t = Terminal::new(3, 10);
    t.feed(b"abcdef");
    assert!(t.row_wrapped(1));
    t.feed(b"\x1b[2K\rXY");
    assert!(!t.row_wrapped(1));
    t.resize(6, 10);
    assert_eq!(row_text(&t, 0), "abc");
    assert_eq!(row_text(&t, 1), "XY");
}

#[test]
fn vt_el_mode0_clears_link_to_row_below() {
    let mut t = Terminal::new(3, 10);
    t.feed(b"abcdef");
    t.feed(b"\x1b[H\x1b[2C\x1b[0K");
    t.resize(6, 10);
    assert_eq!(row_text(&t, 0), "ab");
    assert_eq!(row_text(&t, 1), "def");
}

#[test]
fn vt_el_mode1_clears_link_from_row_above() {
    let mut t = Terminal::new(3, 10);
    t.feed(b"abcdef");
    t.feed(b"\x1b[1K");
    t.resize(6, 10);
    assert_eq!(row_text(&t, 0), "abc");
    assert_eq!(row_text(&t, 1), "");
}

#[test]
fn vt_ech_at_col0_unlinks_left() {
    let mut t = Terminal::new(3, 10);
    t.feed(b"abcdef");
    t.feed(b"\x1b[H\x1b[1B\x1b[1X");
    assert!(!t.row_wrapped(1));
    t.resize(6, 10);
    assert_eq!(row_text(&t, 0), "abc");
    assert_eq!(row_text(&t, 1), " ef");
}

#[test]
fn vt_ech_reaching_cols_unlinks_right() {
    let mut t = Terminal::new(3, 10);
    t.feed(b"abcdef");
    t.feed(b"\x1b[H\x1b[2C\x1b[1X");
    assert!(!t.row_wrapped(1));
    t.resize(6, 10);
    assert_eq!(row_text(&t, 0), "ab");
    assert_eq!(row_text(&t, 1), "def");
}

#[test]
fn vt_ech_mid_line_retains_wrap_links() {
    let mut t = Terminal::new(4, 10);
    t.feed(b"abcdefgh");
    t.feed(b"\x1b[H\x1b[1C\x1b[1X");
    assert!(t.row_wrapped(1));
    t.resize(8, 10);
    assert_eq!(row_text(&t, 0), "a cdefgh");
}

#[test]
fn vt_dch_unlinks_right() {
    let mut t = Terminal::new(3, 10);
    t.feed(b"abcdef");
    t.feed(b"\x1b[H\x1b[1P");
    assert!(!t.row_wrapped(1));
    t.resize(6, 10);
    assert_eq!(row_text(&t, 0), "bc");
    assert_eq!(row_text(&t, 1), "def");
}

#[test]
fn vt_ed_mode2_clears_all_wrapped_in_viewport() {
    let mut t = Terminal::new(3, 10);
    t.feed(b"abcdefghi");
    assert!(t.row_wrapped(1) && t.row_wrapped(2));
    t.feed(b"\x1b[2J");
    assert!(!t.row_wrapped(1));
    assert!(!t.row_wrapped(2));
}

#[test]
fn vt_ed_mode0_unlinks_from_cursor_through_bottom() {
    let mut t = Terminal::new(3, 10);
    t.feed(b"abcdefghijkl");
    assert!(t.row_wrapped(2) && t.row_wrapped(3));
    t.feed(b"\x1b[2;2H\x1b[0J");
    assert!(t.row_wrapped(1));
    assert!(!t.row_wrapped(2));
    assert!(!t.row_wrapped(3));
}

#[test]
fn vt_ed_mode1_unlinks_top_through_cursor() {
    let mut t = Terminal::new(3, 10);
    t.feed(b"abcdefghi");
    t.feed(b"\x1b[3;2H\x1b[1J");
    assert!(!t.row_wrapped(1));
    assert!(!t.row_wrapped(2));
}

#[test]
fn vt_ed_mode1_at_right_edge_unlinks_whole_cursor_row() {
    let mut t = Terminal::new(3, 10);
    t.feed(b"abcdefghi");
    t.feed(b"\x1b[2;3H\x1b[1J");
    assert!(!t.row_wrapped(1));
    assert!(!t.row_wrapped(2));
    t.resize(6, 10);
    assert_eq!(row_text(&t, 0), "");
    assert_eq!(row_text(&t, 1), "");
    assert_eq!(row_text(&t, 2), "ghi");
}

// ---------- Row wrapped flag ----------

#[test]
fn print_past_right_edge_marks_the_new_row_wrapped_true() {
    let mut t = Terminal::new(3, 3);
    t.feed(b"abcd");
    assert!(!t.row_wrapped(0));
    assert!(t.row_wrapped(1));
}

#[test]
fn line_feed_leaves_the_new_row_wrapped_false() {
    let mut t = Terminal::new(3, 3);
    t.feed(b"ab\n");
    assert!(!t.row_wrapped(1));
}

#[test]
fn wrap_then_lf_then_wrap_marks_the_second_continuation_row_only() {
    let mut t = Terminal::new(3, 4);
    t.feed(b"abcd\r\nefgh");
    assert!(!t.row_wrapped(0));
    assert!(t.row_wrapped(1));
    assert!(!t.row_wrapped(2));
    assert!(t.row_wrapped(3));
}

#[test]
fn wide_char_forced_wrap_marks_the_next_row_wrapped_true() {
    let mut t = Terminal::new(3, 3);
    t.feed("Aあ".as_bytes());
    t.feed("あ".as_bytes());
    assert!(!t.row_wrapped(0));
    assert!(t.row_wrapped(1));
}
