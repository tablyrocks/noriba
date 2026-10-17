//! v0.5.10: `Terminal::take_fed_change` reports cursor-visibility-only
//! output exactly, and anything that could change the screen as `Content`.

use crate::terminal::FedChange;
use crate::{Cell, Terminal};

/// A terminal with a prompt on screen and the change record drained.
fn prompt() -> Terminal {
    let mut t = Terminal::new(20, 4);
    t.feed(b"\x1b[31mPS> \x1b[0mab");
    assert_eq!(t.take_fed_change(), FedChange::Content);
    t
}

fn cells(t: &Terminal) -> Vec<Cell> {
    (0..t.viewport_rows())
        .flat_map(|row| (0..t.cols()).map(move |col| (col, row)))
        .map(|(col, row)| t.cell(col, row))
        .collect()
}

fn change_of(bytes: &[u8]) -> FedChange {
    let mut t = prompt();
    t.feed(bytes);
    t.take_fed_change()
}

#[test]
fn nothing_fed_is_nothing() {
    let mut t = prompt();
    assert_eq!(t.take_fed_change(), FedChange::Nothing);
}

#[test]
fn hide_only_is_cursor_visibility() {
    assert_eq!(change_of(b"\x1b[?25l"), FedChange::CursorVisibility);
}

#[test]
fn show_only_is_cursor_visibility() {
    assert_eq!(change_of(b"\x1b[?25h"), FedChange::CursorVisibility);
}

#[test]
fn sgr_reset_then_hide_is_cursor_visibility_and_changes_no_cell() {
    // PSReadLine's chunk ~2 ms after a key.
    let mut t = prompt();
    let before = cells(&t);
    let cursor = t.cursor();
    t.feed(b"\x1b[m\x1b[?25l");
    assert_eq!(t.take_fed_change(), FedChange::CursorVisibility);
    assert_eq!(cells(&t), before, "SGR restyles no existing cell");
    assert_eq!(t.cursor(), cursor);
    assert!(!t.cursor_visible());
}

#[test]
fn sgr_alone_is_nothing() {
    assert_eq!(change_of(b"\x1b[1;38;5;196m"), FedChange::Nothing);
}

#[test]
fn hide_then_print_is_content() {
    assert_eq!(change_of(b"\x1b[?25lc"), FedChange::Content);
    assert_eq!(
        change_of("\x1b[?25l\u{3042}".as_bytes()),
        FedChange::Content
    );
}

#[test]
fn hide_then_cursor_move_is_content() {
    assert_eq!(change_of(b"\x1b[?25l\x1b[1;3H"), FedChange::Content);
    assert_eq!(change_of(b"\x1b[?25l\x08"), FedChange::Content);
    assert_eq!(change_of(b"\x1b[?25l\r"), FedChange::Content);
}

#[test]
fn hide_then_erase_or_scroll_is_content() {
    assert_eq!(change_of(b"\x1b[?25l\x1b[K"), FedChange::Content);
    assert_eq!(change_of(b"\x1b[?25l\x1b[2J"), FedChange::Content);
    assert_eq!(change_of(b"\x1b[?25l\n\n\n\n"), FedChange::Content);
    assert_eq!(change_of(b"\x1b[?25l\x1b[S"), FedChange::Content);
}

#[test]
fn other_modes_and_sequences_are_content() {
    for bytes in [
        &b"\x1b[?25;1049l"[..],
        b"\x1b[?1049h",
        b"\x1b[?2026h",
        b"\x1b[>4;1m",
        b"\x1b[2 q",
        b"\x1b]0;title\x07",
        b"\x1b7",
        b"\x07",
    ] {
        assert_eq!(change_of(bytes), FedChange::Content, "{bytes:?}");
    }
}

#[test]
fn an_unfinished_sequence_is_nothing_until_it_completes() {
    let mut t = prompt();
    t.feed(b"\x1b[?2");
    assert_eq!(t.take_fed_change(), FedChange::Nothing);
    t.feed(b"5l");
    assert_eq!(t.take_fed_change(), FedChange::CursorVisibility);
}

#[test]
fn the_record_merges_feeds_until_taken() {
    let mut t = prompt();
    t.feed(b"\x1b[?25l");
    t.feed(b"c\x1b[?25h");
    assert_eq!(t.take_fed_change(), FedChange::Content);
    assert_eq!(t.take_fed_change(), FedChange::Nothing, "taken");
}
