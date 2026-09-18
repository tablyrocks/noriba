use noriba_terminal::{Cell, Row};
use std::sync::Arc;

#[test]
fn cursor_span_ascii() {
    let mut row = Row::blank(10);
    row.cells[0] = Cell::new('A');
    assert_eq!(row.cursor_span_at(0), (0, 1));
}

#[test]
fn cursor_span_space() {
    let row = Row::blank(10);
    assert_eq!(row.cursor_span_at(0), (0, 1));
}

#[test]
fn cursor_span_cjk_hiragana() {
    let mut row = Row::blank(10);
    row.cells[0] = Cell::new('あ');
    row.cells[1] = Cell::new(' '); // continuation
    assert_eq!(row.cursor_span_at(0), (0, 2));
}

#[test]
fn cursor_span_cjk_kanji() {
    let mut row = Row::blank(10);
    row.cells[2] = Cell::new('漢');
    row.cells[3] = Cell::new(' '); // continuation
    assert_eq!(row.cursor_span_at(2), (2, 2));
}

#[test]
fn cursor_span_wide_emoji() {
    let mut row = Row::blank(10);
    row.cells[0] = Cell::new('🌈');
    row.cells[1] = Cell::new(' '); // continuation
    assert_eq!(row.cursor_span_at(0), (0, 2));
}

#[test]
fn cursor_span_cluster_vs16() {
    let mut row = Row::blank(10);
    row.cells[0] = Cell {
        ch: '❤',
        text: Some(Arc::from("❤️")),
        ..Cell::default()
    };
    row.cells[1] = Cell::new(' '); // continuation
    assert_eq!(row.cursor_span_at(0), (0, 2));
}

#[test]
fn cursor_span_continuation_cell_snaps_to_leader() {
    let mut row = Row::blank(10);
    row.cells[0] = Cell::new('あ');
    row.cells[1] = Cell::new(' '); // continuation cell
    assert_eq!(row.cursor_span_at(1), (0, 2));
}

#[test]
fn cursor_span_consecutive_spaces_do_not_snap() {
    let row = Row::blank(10);
    assert_eq!(row.cursor_span_at(1), (1, 1));
}

#[test]
fn cursor_span_clamped_at_row_boundary() {
    let mut row = Row::blank(4);
    row.cells[3] = Cell::new('あ');
    assert_eq!(row.cursor_span_at(3), (3, 1));
}

#[test]
fn cursor_span_out_of_bounds() {
    let row = Row::blank(4);
    assert_eq!(row.cursor_span_at(10), (10, 1));
}
