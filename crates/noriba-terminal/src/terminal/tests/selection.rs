use super::super::*;

// ---------- Selection (Character mode) ----------

#[test]
fn selection_defaults_to_none() {
    let t = Terminal::new(10, 3);
    assert!(t.selection().is_none());
    assert!(t.selected_text().is_none());
}

#[test]
fn begin_selection_stores_anchor_and_active_on_the_click() {
    let mut t = Terminal::new(10, 3);
    t.begin_selection(1, 4, SelectionMode::Character);
    let sel = t.selection().expect("selection set");
    assert_eq!(sel.mode, SelectionMode::Character);
    assert_eq!(sel.anchor, sel.active);
    assert_eq!(sel.anchor.col, 4);
    // Buffer is exactly viewport-sized (no scrollback yet) so the
    // click on user-viewport row 1 maps to buffer row 1.
    assert_eq!(sel.anchor.row, 1);
}

#[test]
fn update_selection_moves_the_active_endpoint_only() {
    let mut t = Terminal::new(10, 3);
    t.begin_selection(0, 2, SelectionMode::Character);
    t.update_selection(1, 5);
    let sel = t.selection().expect("selection still there");
    assert_eq!(sel.anchor, SelectionPoint { row: 0, col: 2 });
    assert_eq!(sel.active, SelectionPoint { row: 1, col: 5 });
}

#[test]
fn update_selection_is_a_noop_without_a_prior_begin() {
    let mut t = Terminal::new(10, 3);
    t.update_selection(0, 4);
    assert!(t.selection().is_none());
}

#[test]
fn clear_selection_drops_the_state() {
    let mut t = Terminal::new(10, 3);
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(1, 3);
    t.clear_selection();
    assert!(t.selection().is_none());
}

#[test]
fn selected_text_returns_none_for_a_collapsed_click() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello");
    t.begin_selection(0, 2, SelectionMode::Character);
    // Never dragged the mouse → anchor == active → treat as "nothing
    // selected" so an accidental click cannot clobber the clipboard.
    assert!(t.selected_text().is_none());
}

#[test]
fn selected_text_single_row_returns_the_char_range_verbatim() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 4);
    assert_eq!(t.selected_text().as_deref(), Some("hello"));
}

#[test]
fn selected_text_single_row_keeps_embedded_trailing_spaces() {
    // Within a single row we preserve exactly what the user selected,
    // trailing spaces and all — trimming only applies across rows.
    let mut t = Terminal::new(10, 2);
    t.feed(b"hi");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 5);
    assert_eq!(t.selected_text().as_deref(), Some("hi    "));
}

#[test]
fn selected_text_multi_row_joins_with_lf_and_trims_trailing_spaces() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello\r\nworld");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(1, 4);
    assert_eq!(t.selected_text().as_deref(), Some("hello\nworld"));
}

#[test]
fn selected_text_swaps_endpoints_when_anchor_is_after_active() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abcde\r\nfghij");
    // Drag from the second row backwards into the first — the stored
    // ordering must not affect the extracted text.
    t.begin_selection(1, 3, SelectionMode::Character);
    t.update_selection(0, 1);
    assert_eq!(t.selected_text().as_deref(), Some("bcde\nfghi"));
}

#[test]
fn selected_text_across_wrapped_row_joins_without_lf() {
    // width = 4 forces wrap in the middle of a logical line.
    let mut t = Terminal::new(4, 3);
    t.feed(b"abcdefgh");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(1, 3);
    // "abcd" on row 0 flows into "efgh" on row 1 with wrapped=true,
    // so no `\n` between them.
    assert_eq!(t.selected_text().as_deref(), Some("abcdefgh"));
}

#[test]
fn selected_text_handles_east_asian_wide_chars_without_duplicate_spaces() {
    let mut t = Terminal::new(6, 2);
    t.feed("あいう".as_bytes());
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 5);
    assert_eq!(t.selected_text().as_deref(), Some("あいう"));
}

// ---------- Selection (Word / Line / Block modes) ----------

#[test]
fn word_mode_widens_a_single_click_to_the_whole_word() {
    let mut t = Terminal::new(20, 2);
    t.feed(b"hello world foo");
    // Double-click somewhere inside "world" (cols 6..=10).
    t.begin_selection(0, 8, SelectionMode::Word);
    assert_eq!(t.selected_text().as_deref(), Some("world"));
}

#[test]
fn word_mode_extends_word_by_word_on_drag() {
    let mut t = Terminal::new(20, 2);
    t.feed(b"hello world foo");
    t.begin_selection(0, 8, SelectionMode::Word); // inside "world"
    t.update_selection(0, 13); // inside "foo"
    assert_eq!(t.selected_text().as_deref(), Some("world foo"));
}

#[test]
fn word_mode_widens_backwards_when_drag_precedes_anchor() {
    let mut t = Terminal::new(20, 2);
    t.feed(b"hello world foo");
    t.begin_selection(0, 8, SelectionMode::Word); // inside "world"
    t.update_selection(0, 2); // inside "hello"
    assert_eq!(t.selected_text().as_deref(), Some("hello world"));
}

#[test]
fn word_mode_click_on_whitespace_does_not_widen() {
    let mut t = Terminal::new(20, 2);
    t.feed(b"hello world");
    // Column 5 is the space between "hello" and "world"; no widen.
    t.begin_selection(0, 5, SelectionMode::Word);
    assert!(t.selected_text().is_none()); // collapsed on the space
}

#[test]
fn line_mode_selects_the_whole_row_the_user_clicked() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello\r\nworld\r\n!!");
    t.begin_selection(1, 0, SelectionMode::Line);
    assert_eq!(t.selected_text().as_deref(), Some("world"));
}

#[test]
fn line_mode_extends_across_wrapped_continuation_rows() {
    // Width 4 forces a soft-wrap after "abcd" so "efgh" lives on the
    // next row with wrapped=true.
    let mut t = Terminal::new(4, 3);
    t.feed(b"abcdefgh");
    t.begin_selection(0, 1, SelectionMode::Line);
    // Line-mode widening walks the wrapped chain in both directions,
    // so a click anywhere in it gives the whole logical line.
    assert_eq!(t.selected_text().as_deref(), Some("abcdefgh"));
}

#[test]
fn line_mode_drag_across_multiple_lines_yields_all_lines_joined_by_lf() {
    let mut t = Terminal::new(10, 4);
    t.feed(b"aaa\r\nbbb\r\nccc\r\nddd");
    t.begin_selection(1, 2, SelectionMode::Line);
    t.update_selection(2, 0);
    assert_eq!(t.selected_text().as_deref(), Some("bbb\nccc"));
}

#[test]
fn block_mode_takes_a_rectangle_regardless_of_endpoint_ordering() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abcdefghij\r\nABCDEFGHIJ\r\n0123456789");
    // Rectangle from (row 0, col 2) to (row 2, col 5) inclusive.
    t.begin_selection(0, 5, SelectionMode::Block);
    t.update_selection(2, 2);
    assert_eq!(t.selected_text().as_deref(), Some("cdef\nCDEF\n2345"));
}

#[test]
fn block_mode_always_separates_rows_with_lf_even_across_wrap() {
    let mut t = Terminal::new(4, 3);
    t.feed(b"abcdefgh");
    // Second row was born wrapped, but Block mode ignores that and
    // joins with `\n` regardless. cols 1..=3 → "bcd" / "fgh".
    t.begin_selection(0, 1, SelectionMode::Block);
    t.update_selection(1, 3);
    assert_eq!(t.selected_text().as_deref(), Some("bcd\nfgh"));
}

#[test]
fn selection_spans_returns_one_entry_per_selected_row() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello\r\nworld");
    t.begin_selection(0, 2, SelectionMode::Character);
    t.update_selection(1, 3);
    let spans = t.selection_spans();
    assert_eq!(spans.len(), 2);
    // Row 0: from col 2 to end of row (col 9).
    assert_eq!(spans[0], (0, 2, 9));
    // Row 1: from col 0 to col 3.
    assert_eq!(spans[1], (1, 0, 3));
}

#[test]
fn selection_spans_is_empty_when_nothing_is_selected() {
    let t = Terminal::new(10, 3);
    assert!(t.selection_spans().is_empty());
}

#[test]
fn selection_screen_spans_filters_out_off_viewport_selections() {
    // Grow enough scrollback that we can scroll back, make a
    // selection there, then snap back to live and check the
    // now-off-screen selection is filtered out.
    let mut t = Terminal::new(6, 3);
    for i in 0..6u8 {
        let seq = format!("r{}\r\n", i);
        t.feed(seq.as_bytes());
    }
    t.scroll_by(2);
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 3);
    assert_eq!(t.selection_screen_spans().len(), 1);
    // Snap back to live — the selected buffer row is now above
    // viewport_top and should stop being reported for painting.
    t.scroll_to_live();
    assert!(t.selection_screen_spans().is_empty());
}

#[test]
fn selection_screen_spans_reports_visible_portion_only() {
    let mut t = Terminal::new(6, 3);
    for i in 0..6u8 {
        let seq = format!("r{}\r\n", i);
        t.feed(seq.as_bytes());
    }
    // Scroll back so screen_row 0 is a historical row, then select
    // exactly the top row that's currently rendered.
    t.scroll_by(2);
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 3);
    let spans = t.selection_screen_spans();
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].0, 0);
}

#[test]
fn selection_spans_returns_block_rectangle_for_block_mode() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abcdefghij\r\nABCDEFGHIJ");
    t.begin_selection(0, 2, SelectionMode::Block);
    t.update_selection(1, 5);
    let spans = t.selection_spans();
    assert_eq!(spans, vec![(0, 2, 5), (1, 2, 5)]);
}

// ---------- Selection lifetime across output / eviction / resize ----------

/// Terminal with a tiny scrollback so tests can force front eviction.
fn small_scrollback_terminal(cols: u16, rows: u16, scrollback_lines: usize) -> Terminal {
    Terminal::with_defaults(
        cols,
        rows,
        TerminalDefaults {
            cursor_style: CursorStyle::Block,
            cursor_blinking: true,
            scrollback_lines,
            ..TerminalDefaults::default()
        },
    )
}

#[test]
fn feed_preserves_an_active_selection() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 4);
    // Shell output that does not evict the selected rows (a running
    // command's log line, a spinner redraw) must keep the selection.
    t.feed(b"\r\nworld");
    assert_eq!(t.selected_text().as_deref(), Some("hello"));
}

#[test]
fn drag_keeps_extending_after_output_arrives_mid_drag() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello\r\nworld");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 2);
    // Output lands between two WM_MOUSEMOVEs of the same drag.
    t.feed(b"!");
    t.update_selection(1, 4);
    assert_eq!(t.selected_text().as_deref(), Some("hello\nworld"));
}

#[test]
fn selection_follows_its_text_when_the_live_screen_scrolls() {
    let mut t = Terminal::new(6, 3);
    t.feed(b"aaa\r\nbbb\r\nccc");
    t.begin_selection(1, 0, SelectionMode::Character);
    t.update_selection(1, 2);
    assert_eq!(t.selected_text().as_deref(), Some("bbb"));
    // The screen scrolls (buffer grows at the bottom, nothing evicted):
    // the absolute rows stay put and still point at "bbb".
    t.feed(b"\r\nddd\r\neee");
    assert_eq!(t.selected_text().as_deref(), Some("bbb"));
}

#[test]
fn selection_shifts_with_scrollback_eviction() {
    // scrollback 2 + viewport 3 = at most 5 buffer rows.
    let mut t = small_scrollback_terminal(6, 3, 2);
    t.feed(b"r0\r\nr1\r\nr2\r\nr3\r\nr4");
    assert_eq!(t.buffer_len(), 5);
    // Select "r3" (live screen row 1 = buffer row 3).
    t.begin_selection(1, 0, SelectionMode::Character);
    t.update_selection(1, 1);
    assert_eq!(t.selected_text().as_deref(), Some("r3"));
    // Two more lines evict r0 and r1 from the front; the stored rows
    // must slide up by two so the selection still covers "r3".
    t.feed(b"\r\nr5\r\nr6");
    assert_eq!(t.buffer_len(), 5);
    let sel = t.selection().expect("selection survives eviction");
    assert_eq!(sel.anchor.row, 1);
    assert_eq!(sel.active.row, 1);
    assert_eq!(t.selected_text().as_deref(), Some("r3"));
}

#[test]
fn selection_is_cleared_once_its_rows_are_evicted() {
    let mut t = small_scrollback_terminal(6, 3, 2);
    t.feed(b"r0\r\nr1\r\nr2\r\nr3\r\nr4");
    // Select "r1" (buffer row 1), then evict rows 0 and 1.
    t.scroll_by(1);
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 1);
    assert_eq!(t.selected_text().as_deref(), Some("r1"));
    t.feed(b"\r\nr5\r\nr6");
    assert!(t.selection().is_none());
}

#[test]
fn selection_is_cleared_when_one_endpoint_is_evicted() {
    let mut t = small_scrollback_terminal(6, 3, 2);
    t.feed(b"r0\r\nr1\r\nr2\r\nr3\r\nr4");
    // Select from "r0" down to "r2" (buffer rows 0..=2).
    t.scroll_by(2);
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(2, 1);
    assert_eq!(t.selected_text().as_deref(), Some("r0\nr1\nr2"));
    // A single eviction drops r0 — the anchor's text is gone, so the
    // selection can no longer describe what the user picked.
    t.feed(b"\r\nr5");
    assert!(t.selection().is_none());
}

#[test]
fn alternate_screen_selection_shifts_and_drops_with_eviction() {
    // The alternate screen has no scrollback, so every LF at the bottom
    // evicts its top row.
    let mut t = Terminal::new(6, 3);
    t.feed(b"\x1b[?1049h");
    t.feed(b"a0\r\na1\r\na2");
    t.begin_selection(1, 0, SelectionMode::Character);
    t.update_selection(1, 1);
    assert_eq!(t.selected_text().as_deref(), Some("a1"));
    t.feed(b"\r\na3");
    assert_eq!(t.selection().expect("still selected").anchor.row, 0);
    assert_eq!(t.selected_text().as_deref(), Some("a1"));
    t.feed(b"\r\na4");
    assert!(t.selection().is_none());
}

#[test]
fn clear_screen_drops_a_selection_on_the_live_screen() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello\r\nworld");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 4);
    // `clear` / `watch` / a rebuilding dev server blanks the screen: the
    // selected text is gone, so the selection must not linger on blanks.
    t.feed(b"\x1b[2J");
    assert!(t.selection().is_none());
}

#[test]
fn clear_screen_keeps_a_selection_in_scrollback() {
    let mut t = Terminal::new(6, 3);
    for i in 0..6u8 {
        t.feed(format!("r{i}\r\n").as_bytes());
    }
    // Scroll to the very top so screen row 0 is "r0".
    t.scroll_by(i32::MAX);
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 1);
    assert_eq!(t.selected_text().as_deref(), Some("r0"));
    // ED 2 only blanks the live screen; history above it is untouched.
    t.feed(b"\x1b[2J");
    assert_eq!(t.selected_text().as_deref(), Some("r0"));
}

#[test]
fn leaving_the_alternate_screen_clears_a_selection() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[?1049h");
    t.feed(b"vim text");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 2);
    assert!(t.selection().is_some());
    // The alternate-screen buffer coords mean nothing on the primary
    // screen, so switching back must drop the selection.
    t.feed(b"\x1b[?1049l");
    assert!(t.selection().is_none());
}

#[test]
fn feed_with_empty_slice_leaves_selection_untouched() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 4);
    t.feed(b"");
    // An empty write from a chatty shell (or a spurious wake) must
    // not eat the user's selection.
    assert!(t.selection().is_some());
}

#[test]
fn resize_clears_an_active_selection() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 4);
    assert!(t.selection().is_some());
    t.resize(12, 4);
    assert!(t.selection().is_none());
}

#[test]
fn resize_that_is_a_semantic_noop_preserves_selection() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 4);
    t.resize(10, 3);
    // No dimension actually changed → the buffer wasn't touched, so
    // the selection stays valid.
    assert!(t.selection().is_some());
}

#[test]
fn scroll_by_preserves_the_selection() {
    let mut t = Terminal::new(6, 3);
    for i in 0..8u8 {
        let seq = format!("row{}\r\n", i);
        t.feed(seq.as_bytes());
    }
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(1, 3);
    assert!(t.selection().is_some());
    t.scroll_by(2);
    // Scrolling doesn't touch the buffer, just the viewport, so the
    // selection stays put in absolute buffer coords.
    assert!(t.selection().is_some());
}

#[test]
fn begin_selection_respects_the_users_viewport_top() {
    // Enough LFs to build ~10 rows of scrollback so the user can
    // actually scroll back and see history at screen_row = 0.
    let mut t = Terminal::new(6, 3);
    for i in 0..10u8 {
        let seq = format!("row{}\r\n", i);
        t.feed(seq.as_bytes());
    }
    // Scroll the viewport up so screen_row 0 is a historical row.
    t.scroll_by(3);
    let vt_before = t.primary.viewport_top;
    t.begin_selection(0, 0, SelectionMode::Character);
    let sel = t.selection().expect("selection set");
    // Buffer row equals viewport_top + screen_row=0 exactly.
    assert_eq!(sel.anchor.row, vt_before);
}

#[test]
fn vt_triple_click_selection_stops_at_erased_wrap_boundary() {
    let mut t = Terminal::new(3, 5);
    t.feed(b"abcdef");
    t.feed(b"\x1b[2K\rXY");
    t.begin_selection(1, 0, SelectionMode::Line);
    assert_eq!(t.selected_text().as_deref(), Some("XY"));
}
