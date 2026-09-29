//! v0.4.14: ICH / DCH within the cursor row.
use super::super::*;

fn row_text(t: &Terminal, row: u16) -> String {
    (0..t.cols())
        .map(|c| t.cell(c, row).ch)
        .collect::<String>()
        .trim_end()
        .to_string()
}

#[test]
fn ich_inserts_blanks_and_shifts_the_rest_right() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abcdefghij\x1b[1;3H\x1b[2@");
    assert_eq!(row_text(&t, 0), "ab  cdefgh");
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn ich_count_is_clamped_to_the_row() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abcdefghij\x1b[1;3H\x1b[65535@");
    assert_eq!(row_text(&t, 0), "ab");
}

#[test]
fn dch_deletes_and_shifts_the_rest_left() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abcdefghij\x1b[1;3H\x1b[2P");
    assert_eq!(row_text(&t, 0), "abefghij");
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn dch_count_is_clamped_to_the_row() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abcdefghij\x1b[1;3H\x1b[65535P");
    assert_eq!(row_text(&t, 0), "ab");
}

#[test]
fn ich_on_a_wide_glyph_continuation_blanks_the_orphaned_leader() {
    let mut t = Terminal::new(10, 3);
    // a | あ あ(cont) | b | c
    t.feed("aあbc".as_bytes());
    t.feed(b"\x1b[1;3H\x1b[@");
    assert_eq!(row_text(&t, 0), "a   bc");
}

#[test]
fn dch_on_a_wide_glyph_continuation_blanks_the_orphaned_leader() {
    let mut t = Terminal::new(10, 3);
    t.feed("aあbc".as_bytes());
    t.feed(b"\x1b[1;3H\x1b[P");
    assert_eq!(row_text(&t, 0), "a bc");
}

#[test]
fn ich_pushing_a_wide_leader_into_the_last_column_blanks_it() {
    let mut t = Terminal::new(5, 2);
    t.feed("abcあ".as_bytes());
    t.feed(b"\x1b[1;1H\x1b[@");
    assert_eq!(row_text(&t, 0), " abc");
}

#[test]
fn dch_moves_cluster_text_with_its_cell() {
    let mut t = Terminal::new(10, 3);
    t.feed("a👨\u{200D}👩b".as_bytes());
    t.feed(b"\x1b[1;1H\x1b[P");
    assert_eq!(t.cell(0, 0).text.as_deref(), Some("👨\u{200D}👩"));
    assert_eq!(t.cell(2, 0).ch, 'b');
}

#[test]
fn ich_at_pending_wrap_clears_it() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abcdefghij\x1b[@");
    assert!(!t.active_screen().pending_wrap);
    assert_eq!(row_text(&t, 0), "abcdefghi");
    t.feed(b"X");
    assert_eq!(row_text(&t, 0), "abcdefghiX");
    assert_eq!(row_text(&t, 1), "");
}

#[test]
fn ich_and_dch_keep_the_selection() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abcdefghij\x1b[1;3H");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 3);
    t.feed(b"\x1b[@\x1b[P");
    assert!(t.selection().is_some());
}
