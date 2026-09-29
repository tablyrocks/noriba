//! v0.4.14: IL / DL inside the scroll region.
use super::super::*;

fn numbered(cols: u16, rows: u16) -> Terminal {
    let mut t = Terminal::new(cols, rows);
    for r in 0..rows {
        if r > 0 {
            t.feed(b"\r\n");
        }
        t.feed(format!("r{r}").as_bytes());
    }
    t
}

fn row_text(t: &Terminal, row: u16) -> String {
    (0..t.cols())
        .map(|c| t.cell(c, row).ch)
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn screen(t: &Terminal) -> Vec<String> {
    (0..t.viewport_rows()).map(|r| row_text(t, r)).collect()
}

#[test]
fn il_inserts_blank_lines_and_pushes_rows_down_within_the_region() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[2;3H\x1b[L");
    assert_eq!(screen(&t), ["r0", "", "r1", "r2", "r4"]);
    assert_eq!(t.cursor(), Cursor { col: 0, row: 1 });
}

#[test]
fn il_count_is_clamped_to_the_region() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[3;1H\x1b[65535L");
    assert_eq!(screen(&t), ["r0", "r1", "", "", "r4"]);
}

#[test]
fn il_outside_the_region_is_a_no_op() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[5;2H\x1b[L");
    assert_eq!(screen(&t), ["r0", "r1", "r2", "r3", "r4"]);
    assert_eq!(t.cursor(), Cursor { col: 1, row: 4 });
}

#[test]
fn il_with_the_default_region_never_touches_scrollback() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[1;1H\x1b[2L");
    assert_eq!(screen(&t), ["", "", "r0", "r1", "r2"]);
    assert_eq!(t.scrollback_len(), 0);
}

#[test]
fn dl_deletes_lines_and_pulls_rows_up_within_the_region() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[2;3H\x1b[M");
    assert_eq!(screen(&t), ["r0", "r2", "r3", "", "r4"]);
    assert_eq!(t.cursor(), Cursor { col: 0, row: 1 });
}

#[test]
fn dl_count_is_clamped_to_the_region() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[3;1H\x1b[65535M");
    assert_eq!(screen(&t), ["r0", "r1", "", "", "r4"]);
}

#[test]
fn dl_outside_the_region_is_a_no_op() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[1;2H\x1b[M");
    assert_eq!(screen(&t), ["r0", "r1", "r2", "r3", "r4"]);
    assert_eq!(t.cursor(), Cursor { col: 1, row: 0 });
}

#[test]
fn il_cuts_the_wrap_chain_below_the_inserted_lines() {
    let mut t = Terminal::new(4, 5);
    t.feed(b"abcdef");
    assert!(t.row_wrapped(1));
    t.feed(b"\x1b[2;1H\x1b[L");
    assert_eq!(row_text(&t, 2), "ef");
    assert!(!t.row_wrapped(2));
}

#[test]
fn dl_cuts_the_wrap_chain_at_the_pulled_up_row() {
    let mut t = Terminal::new(4, 5);
    t.feed(b"abcdefghij");
    assert!(t.row_wrapped(2));
    t.feed(b"\x1b[2;1H\x1b[M");
    assert_eq!(row_text(&t, 1), "ij");
    assert!(!t.row_wrapped(1));
}

#[test]
fn il_moves_a_selection_below_the_cursor_down_with_its_text() {
    let mut t = numbered(10, 5);
    t.begin_selection(3, 0, SelectionMode::Character);
    t.update_selection(3, 1);
    t.feed(b"\x1b[2;1H\x1b[L");
    assert_eq!(t.selected_text().as_deref(), Some("r3"));
}

#[test]
fn il_drops_a_selection_pushed_off_the_bottom_margin() {
    let mut t = numbered(10, 5);
    t.begin_selection(4, 0, SelectionMode::Character);
    t.update_selection(4, 1);
    t.feed(b"\x1b[2;1H\x1b[L");
    assert!(t.selection().is_none());
}

#[test]
fn dl_drops_a_selection_on_a_deleted_row() {
    let mut t = numbered(10, 5);
    t.begin_selection(1, 0, SelectionMode::Character);
    t.update_selection(1, 1);
    t.feed(b"\x1b[2;1H\x1b[M");
    assert!(t.selection().is_none());
}

#[test]
fn dl_leaves_a_selection_above_the_cursor_alone() {
    let mut t = numbered(10, 5);
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 1);
    t.feed(b"\x1b[2;1H\x1b[M");
    assert_eq!(t.selected_text().as_deref(), Some("r0"));
}
