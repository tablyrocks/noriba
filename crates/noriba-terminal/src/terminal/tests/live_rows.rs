//! v0.5.15: `Row: PartialEq` and `Terminal::live_rows` (screen mirroring, #87).
use super::super::*;

fn text(row: &Row) -> String {
    row.cells
        .iter()
        .map(|c| c.ch)
        .collect::<String>()
        .trim_end()
        .to_string()
}

#[test]
fn live_rows_ignore_the_user_scroll_position() {
    let mut t = Terminal::new(10, 4);
    for i in 0..30 {
        t.feed(format!("line{i}\r\n").as_bytes());
    }
    let before: Vec<String> = t.live_rows().map(text).collect();
    // Positive delta walks into history.
    t.scroll_by(5);
    assert!(!t.is_live());
    let after: Vec<String> = t.live_rows().map(text).collect();
    assert_eq!(after.len(), t.viewport_rows() as usize);
    assert_eq!(before, after);
    // Cursor sits on the empty row below the last output line.
    assert_eq!(after.last().unwrap(), "");
    assert_eq!(after[after.len() - 2], "line29");
    // The user's viewport shows a different row.
    let shown = t.visible_row(t.viewport_rows() - 1).unwrap();
    assert_ne!(text(shown), "");
}

#[test]
fn live_rows_read_the_alternate_screen_while_it_is_active() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"primary\r\n");
    t.feed(b"\x1b[?1049hALT");
    let rows: Vec<String> = t.live_rows().map(text).collect();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0], "ALT");
}

#[test]
fn rows_compare_by_cells_and_wrap_flag() {
    let a = Row::blank(3);
    let mut b = Row::blank(3);
    assert_eq!(a, b);
    b.wrapped = true;
    assert_ne!(a, b);
    let mut c = Row::blank(3);
    c.cells[1] = Cell::new('x');
    assert_ne!(a, c);
    assert_eq!(c.clone(), c);
}
