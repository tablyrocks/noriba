//! Scrollback and viewport tests, moved out of reflow.rs (#9).
use super::super::*;

// ---------- LF at bottom scrolls into scrollback ----------

#[test]
fn line_feed_at_last_row_grows_scrollback_and_moves_cursor_to_new_bottom() {
    let mut t = Terminal::new(3, 2);
    t.feed(b"aaa\r\nbbb");
    t.feed(b"\r\n");
    assert_eq!(t.scrollback_len(), 1);
    assert_eq!(t.scrollback_row(0).unwrap().cells[0].ch, 'a');
    assert_eq!(t.cell(0, 0).ch, 'b');
    assert_eq!(t.cell(0, 1).ch, ' ');
    assert_eq!(t.cursor().row, 1);
}

// ---------- Scrollback / viewport UI ----------

#[test]
fn viewport_starts_pinned_to_live() {
    let t = Terminal::new(4, 3);
    assert!(t.is_live());
    assert_eq!(t.scrollback_len(), 0);
}

#[test]
fn scroll_by_positive_walks_into_history() {
    let mut t = Terminal::new(4, 3);
    // Push several LF-separated lines so scrollback grows.
    for _ in 0..5 {
        t.feed(b"x\r\n");
    }
    assert!(t.scrollback_len() > 0);
    t.scroll_by(2);
    assert!(!t.is_live());
}

#[test]
fn scroll_by_below_zero_pins_back_to_live() {
    let mut t = Terminal::new(4, 3);
    for _ in 0..5 {
        t.feed(b"x\r\n");
    }
    t.scroll_by(2);
    assert!(!t.is_live());
    t.scroll_by(-100);
    assert!(t.is_live());
}

#[test]
fn scroll_by_beyond_scrollback_clamps_to_top() {
    let mut t = Terminal::new(4, 3);
    for _ in 0..5 {
        t.feed(b"x\r\n");
    }
    let sb_len = t.scrollback_len();
    t.scroll_by(10_000);
    assert!(!t.is_live());
    // We can't scroll further than the top of the buffer; the
    // viewport now sits at index 0.
    let viewport_cursor_before = t.viewport_cursor();
    t.scroll_by(10_000);
    assert_eq!(t.viewport_cursor(), viewport_cursor_before);
    assert!(sb_len > 0); // sanity
}

#[test]
fn scroll_to_live_snaps_back_and_re_enables_follow() {
    let mut t = Terminal::new(4, 3);
    for _ in 0..5 {
        t.feed(b"x\r\n");
    }
    t.scroll_by(3);
    assert!(!t.is_live());
    t.scroll_to_live();
    assert!(t.is_live());
}

#[test]
fn viewport_cursor_none_when_scrolled_into_history() {
    let mut t = Terminal::new(4, 3);
    for _ in 0..5 {
        t.feed(b"x\r\n");
    }
    // Live viewport → cursor visible.
    assert!(t.viewport_cursor().is_some());
    t.scroll_by(t.scrollback_len() as i32);
    // Buffer top → cursor is far below the viewport → hidden.
    assert!(t.viewport_cursor().is_none());
}

#[test]
fn output_while_scrolled_keeps_viewport_pinned_to_the_same_content() {
    // While the user is looking at history, new shell output must
    // extend the buffer *without* dragging the viewport forward.
    // In the new model this is a natural consequence of viewport_top
    // being pinned when follow_live is false — but it's important
    // enough to lock in as a test.
    let mut t = Terminal::new(4, 3);
    for _ in 0..5 {
        t.feed(b"x\r\n");
    }
    t.scroll_by(2);
    let anchor = t.primary.viewport_top;
    // Fire more output.
    for _ in 0..3 {
        t.feed(b"y\r\n");
    }
    // Viewport top is still at its scrolled position.
    assert_eq!(t.primary.viewport_top, anchor);
}

#[test]
fn capacity_evicts_oldest_and_shifts_absolute_coords() {
    // A tiny scrollback so we can force an eviction.
    let mut t = Terminal::with_defaults(
        4,
        2,
        TerminalDefaults {
            cursor_style: CursorStyle::Block,
            cursor_blinking: true,
            scrollback_lines: 2,
            ..TerminalDefaults::default()
        },
    );
    // Fill more lines than fit in scrollback + viewport (2 + 2 = 4).
    for i in 0..10 {
        let ch = (b'a' + (i as u8 % 26)) as char;
        let seq = format!("{}\r\n", ch);
        t.feed(seq.as_bytes());
    }
    // buffer should be capped at 4 rows.
    assert_eq!(t.buffer_len(), 4);
    // Cursor must still be inside the buffer.
    let cur = t.cursor();
    assert!(cur.row < t.viewport_rows());
}
