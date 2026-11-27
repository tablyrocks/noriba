use super::super::*;

// ---------- Wide-char / UTF-8 ----------

#[test]
fn wide_char_occupies_two_cells_and_advances_cursor_by_two() {
    let mut t = Terminal::new(6, 1);
    t.feed("あA".as_bytes());
    assert_eq!(t.cell(0, 0).ch, 'あ');
    assert_eq!(t.cell(1, 0).ch, ' ');
    assert_eq!(t.cell(2, 0).ch, 'A');
    assert_eq!(t.cursor(), Cursor { col: 3, row: 0 });
}

#[test]
fn wide_char_at_row_edge_wraps_to_the_next_row() {
    let mut t = Terminal::new(3, 2);
    t.feed("Aあ".as_bytes());
    t.feed("あ".as_bytes());
    assert_eq!(t.cell(0, 0).ch, 'A');
    assert_eq!(t.cell(1, 0).ch, 'あ');
    assert_eq!(t.cell(0, 1).ch, 'あ');
    assert_eq!(t.cursor(), Cursor { col: 2, row: 1 });
}

#[test]
fn feed_decodes_multi_byte_utf8_as_a_single_char() {
    let mut t = Terminal::new(4, 1);
    t.feed(&[0xe3, 0x81, 0x82]);
    assert_eq!(t.cell(0, 0).ch, 'あ');
    assert_eq!(t.cell(1, 0).ch, ' ');
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn feed_handles_utf8_split_across_multiple_calls() {
    let mut t = Terminal::new(4, 1);
    t.feed(&[0xe3]);
    t.feed(&[0x81]);
    t.feed(&[0x82]);
    assert_eq!(t.cell(0, 0).ch, 'あ');
}

#[test]
fn ascii_after_multi_byte_utf8_is_placed_two_cells_over() {
    let mut t = Terminal::new(4, 1);
    t.feed("あA".as_bytes());
    assert_eq!(t.cell(0, 0).ch, 'あ');
    assert_eq!(t.cell(2, 0).ch, 'A');
}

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

// ---------- resize / reflow (cols path) ----------
//
// Windows-Terminal-parity note: the cursor sits at an *absolute*
// buffer row after resize, so unlike the old Grid model the reflowed
// content does not bottom-align by default. What survives is the
// logical line the cursor was on — its shell-visible row may end up
// near the top of the new viewport if that's where the reflowed
// logical line lands.

fn row_chars(t: &Terminal, screen_row: u16) -> String {
    let (cols, _) = t.dims();
    let mut s = String::new();
    for c in 0..cols {
        s.push(t.cell(c, screen_row).ch);
    }
    s
}

#[test]
fn narrower_resize_wraps_a_long_line_into_multiple_visual_rows() {
    let mut t = Terminal::new(5, 3);
    t.feed(b"abcde");
    t.resize(3, 3);
    // 'abcde' reflows to ["abc" / "de "]. Cursor was at (col=5, row=0)
    // — right after 'e' — so it stays on the continuation row.
    // In a 3-row viewport with 2 reflowed rows and 1 initial blank
    // row above them, the content occupies screen rows 0 and 1.
    assert_eq!(&row_chars(&t, 0)[..], "abc");
    assert_eq!(&row_chars(&t, 1)[..], "de ");
    assert!(!t.row_wrapped(0));
    assert!(t.row_wrapped(1));
}

#[test]
fn wider_resize_merges_wrapped_visual_rows_back_into_one() {
    let mut t = Terminal::new(3, 3);
    t.feed(b"abcde");
    assert!(t.row_wrapped(1));
    t.resize(10, 3);
    // "abcde" collapses back to one row. Its shell-visible position
    // is the top of the live viewport (since only one row of content
    // exists and the buffer padded blanks below the cursor to fit).
    assert_eq!(&row_chars(&t, 0)[..], "abcde     ");
    assert!(!t.row_wrapped(0));
}

#[test]
fn lf_separated_short_lines_stay_separate_after_resize() {
    let mut t = Terminal::new(5, 3);
    t.feed(b"ab\r\ncd");
    t.resize(10, 3);
    assert_eq!(&row_chars(&t, 0)[..10], "ab        ");
    assert_eq!(&row_chars(&t, 1)[..10], "cd        ");
    assert!(!t.row_wrapped(0));
    assert!(!t.row_wrapped(1));
}

#[test]
fn wide_char_at_new_boundary_forces_wrap_after_reflow() {
    let mut t = Terminal::new(10, 3);
    t.feed("aあb".as_bytes());
    t.resize(3, 3);
    assert_eq!(t.cell(0, 0).ch, 'a');
    assert_eq!(t.cell(1, 0).ch, 'あ');
    assert_eq!(t.cell(0, 1).ch, 'b');
    assert!(t.row_wrapped(1));
}

#[test]
fn trailing_blank_cells_are_trimmed_before_reflow() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"ab");
    t.resize(3, 3);
    assert_eq!(&row_chars(&t, 0)[..], "ab ");
}

#[test]
fn resize_to_one_column_puts_each_char_on_its_own_row() {
    let mut t = Terminal::new(5, 5);
    t.feed(b"hello");
    t.resize(1, 5);
    assert_eq!(t.cell(0, 0).ch, 'h');
    assert_eq!(t.cell(0, 1).ch, 'e');
    assert_eq!(t.cell(0, 2).ch, 'l');
    assert_eq!(t.cell(0, 3).ch, 'l');
    assert_eq!(t.cell(0, 4).ch, 'o');
    assert!(!t.row_wrapped(0));
    assert!(t.row_wrapped(1));
    assert!(t.row_wrapped(4));
}

#[test]
fn empty_grid_and_scrollback_resize_does_not_panic() {
    let mut t = Terminal::new(10, 3);
    t.resize(5, 2);
    assert_eq!(t.dims(), (5, 2));
}

#[test]
fn same_size_resize_is_a_semantic_noop() {
    let mut t = Terminal::new(4, 2);
    t.feed(b"ab\r\ncd");
    let before_row_0: Vec<char> = (0..4).map(|c| t.cell(c, 0).ch).collect();
    let before_cursor = t.cursor();
    t.resize(4, 2);
    let after_row_0: Vec<char> = (0..4).map(|c| t.cell(c, 0).ch).collect();
    assert_eq!(before_row_0, after_row_0);
    assert_eq!(before_cursor, t.cursor());
}

// ---------- resize / viewport_rows path (Windows Terminal parity) ----------

#[test]
fn shrinking_viewport_hides_top_rows_and_leaves_cursor_at_bottom() {
    // Fill enough content that shrinking the viewport hides the top
    // rows without touching the cursor's absolute buffer position.
    let mut t = Terminal::new(10, 5);
    t.feed(b"line1\r\nline2\r\nline3\r\nline4\r\nline5");
    // Cursor is at end of "line5" (screen row 4, col 5).
    assert_eq!(t.cursor(), Cursor { col: 5, row: 4 });
    let buffer_before = t.buffer_len();

    t.resize(10, 3);

    // Buffer is unchanged in row count.
    assert_eq!(t.buffer_len(), buffer_before);
    // Live viewport now shows the last 3 rows: line3/line4/line5.
    assert!(row_chars(&t, 0).starts_with("line3"));
    assert!(row_chars(&t, 1).starts_with("line4"));
    assert!(row_chars(&t, 2).starts_with("line5"));
    // Cursor stayed at its buffer position, which now maps to the
    // bottom of the new live viewport.
    assert_eq!(t.cursor(), Cursor { col: 5, row: 2 });
}

#[test]
fn growing_viewport_reveals_scrollback_and_cursor_stays_put() {
    // Enough LFs to push a few rows into scrollback, then grow the
    // viewport — the historical rows must climb into the visible
    // area and the cursor must retain its absolute buffer position.
    let mut t = Terminal::new(10, 3);
    t.feed(b"aaa\r\nbbb\r\nccc\r\nddd\r\neee");
    assert!(t.scrollback_len() > 0);
    let cursor_row_before = t.cursor().row;

    t.resize(10, 5);

    // Live viewport now shows more history above the cursor.
    assert_eq!(t.viewport_rows(), 5);
    // Cursor's shell-visible row moved *down* (its absolute buffer
    // position is unchanged, live_top decreased so screen_row grew).
    assert!(t.cursor().row > cursor_row_before);
}

#[test]
fn viewport_only_resize_does_not_disturb_buffer_len() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"aaa\r\nbbb\r\nccc\r\nddd");
    let before = t.buffer_len();
    t.resize(10, 5);
    // Buffer may have padded blanks *below* the cursor if it was
    // shorter than the new viewport, but should never shrink.
    assert!(t.buffer_len() >= before);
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

// ---------- Grapheme cluster helpers ----------

#[test]
fn regional_indicator_scalar_is_recognised() {
    assert!(is_regional_indicator('\u{1F1EF}')); // 🇯
    assert!(is_regional_indicator('\u{1F1F5}')); // 🇵
    assert!(!is_regional_indicator('A'));
    assert!(!is_regional_indicator('🌈'));
}

#[test]
fn regional_indicator_pair_matches_two_ri() {
    assert!(is_regional_indicator_pair("🇯🇵"));
    assert!(is_regional_indicator_pair("🇺🇸"));
    // Single RI should not count as a pair
    assert!(!is_regional_indicator_pair("\u{1F1EF}"));
    // RI + non-RI should not count
    assert!(!is_regional_indicator_pair("\u{1F1EF}A"));
    // Empty
    assert!(!is_regional_indicator_pair(""));
    // 3 RI (not a real flag, but defensive) — should still not match
    // the strict-pair definition
    assert!(!is_regional_indicator_pair("\u{1F1EF}\u{1F1F5}\u{1F1EF}"));
}

#[test]
fn cluster_cell_width_ascii_letter_is_1() {
    assert_eq!(cluster_cell_width("a"), 1);
    assert_eq!(cluster_cell_width("Z"), 1);
}

#[test]
fn cluster_cell_width_cjk_full_is_2() {
    assert_eq!(cluster_cell_width("あ"), 2);
    assert_eq!(cluster_cell_width("漢"), 2);
    assert_eq!(cluster_cell_width("全"), 2);
}

#[test]
fn cluster_cell_width_eaw_wide_emoji_is_2() {
    assert_eq!(cluster_cell_width("🌈"), 2); // U+1F308
    assert_eq!(cluster_cell_width("🐈"), 2); // U+1F408
}

#[test]
fn cluster_cell_width_bmp_presentation_emoji_is_2() {
    // This is the trap case — unicode-width returns 1 for the base
    // scalar but the actual glyph is emoji-wide by default.
    // unicode-properties' EmojiStatus::EmojiPresentation* variants
    // must catch it.
    assert_eq!(cluster_cell_width("✨"), 2); // U+2728, Emoji_Presentation=Yes

    // U+2764 (bare, no VS16) has Emoji_Presentation=No per Unicode
    // data (unicode-properties reports EmojiOther), so it defaults to
    // text presentation; it only becomes wide with VS16, covered by
    // cluster_cell_width_vs16_forces_emoji_wide.
    assert_eq!(cluster_cell_width("❤"), 1);
}

#[test]
fn cluster_cell_width_vs16_forces_emoji_wide() {
    // Explicit emoji presentation via U+FE0F
    assert_eq!(cluster_cell_width("❤\u{FE0F}"), 2);
    assert_eq!(cluster_cell_width("☂\u{FE0F}"), 2);
    assert_eq!(cluster_cell_width("★\u{FE0F}"), 2);
}

#[test]
fn cluster_cell_width_vs15_forces_text_narrow() {
    // Explicit text presentation via U+FE0E must WIN over any
    // default-emoji classification on the base scalar.
    assert_eq!(cluster_cell_width("❤\u{FE0E}"), 1);
    assert_eq!(cluster_cell_width("☂\u{FE0E}"), 1);
}

#[test]
fn cluster_cell_width_zwj_family_is_2() {
    assert_eq!(cluster_cell_width("👨\u{200D}👩\u{200D}👧"), 2);
    assert_eq!(cluster_cell_width("👨\u{200D}👩\u{200D}👧\u{200D}👦"), 2);
}

#[test]
fn cluster_cell_width_skin_tone_modifier_is_2() {
    assert_eq!(cluster_cell_width("👋\u{1F3FB}"), 2); // 👋🏻
    assert_eq!(cluster_cell_width("👋\u{1F3FD}"), 2); // 👋🏽
    assert_eq!(cluster_cell_width("👋\u{1F3FF}"), 2); // 👋🏿
}

#[test]
fn cluster_cell_width_regional_indicator_pair_is_2() {
    assert_eq!(cluster_cell_width("🇯🇵"), 2);
    assert_eq!(cluster_cell_width("🇺🇸"), 2);
}

#[test]
fn cluster_cell_width_control_char_falls_back_to_1() {
    // Control chars are unusual clusters (unicode-segmentation may or
    // may not treat them as their own grapheme), but the fallback
    // must always return at least 1 to keep grid arithmetic sane.
    assert_eq!(cluster_cell_width("\u{0007}"), 1);
}

#[test]
fn cluster_cell_width_empty_is_1_defensively() {
    // handle_print_byte should never send an empty cluster, but the
    // helper must not panic if one arrives.
    assert_eq!(cluster_cell_width(""), 1);
}

// ---------- print_cluster ----------

#[test]
fn print_cluster_ascii_stores_no_text() {
    let mut t = Terminal::new(80, 24);
    t.print_cluster("A");
    let cell = t.cell_at(0, 0);
    assert_eq!(cell.ch, 'A');
    assert!(cell.text.is_none());
    assert_eq!(t.cursor_screen_position().1, 1);
}

#[test]
fn print_cluster_wide_cjk_reserves_2_cells() {
    let mut t = Terminal::new(80, 24);
    t.print_cluster("あ");
    let leader = t.cell_at(0, 0);
    let cont = t.cell_at(0, 1);
    assert_eq!(leader.ch, 'あ');
    assert!(leader.text.is_none()); // single-scalar cluster
    assert_eq!(cont.ch, ' '); // continuation blank
    assert!(cont.text.is_none());
    assert_eq!(t.cursor_screen_position().1, 2);
}

#[test]
fn print_cluster_multiscalar_stores_full_text_in_leader() {
    let mut t = Terminal::new(80, 24);
    t.print_cluster("❤\u{FE0F}");
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.ch, '❤');
    assert_eq!(leader.text.as_deref(), Some("❤\u{FE0F}"));
    assert_eq!(t.cursor_screen_position().1, 2); // VS16 → wide
}

#[test]
fn print_cluster_family_zwj_occupies_2_cells() {
    let mut t = Terminal::new(80, 24);
    t.print_cluster("👨\u{200D}👩\u{200D}👧");
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.ch, '👨');
    assert_eq!(leader.text.as_deref(), Some("👨\u{200D}👩\u{200D}👧"));
    assert_eq!(t.cursor_screen_position().1, 2);
}

#[test]
fn print_cluster_wraps_at_right_edge_when_2_wide() {
    let mut t = Terminal::new(3, 24);
    t.print_cluster("A");
    t.print_cluster("B");
    // cursor now at col 2, one cell of headroom
    t.print_cluster("🌈"); // width 2 — must wrap to next row
    assert_eq!(t.cursor_screen_position().1, 2);
    let new_leader = t.cell_at(1, 0);
    assert_eq!(new_leader.ch, '🌈');
}

#[test]
fn is_cluster_potentially_incomplete_detects_trailing_zwj() {
    assert!(is_cluster_potentially_incomplete("👨\u{200D}"));
    // Bare ZWJ (nothing before) also counts — degenerate but defensive
    assert!(is_cluster_potentially_incomplete("\u{200D}"));
}

#[test]
fn is_cluster_potentially_incomplete_detects_lone_regional_indicator() {
    assert!(is_cluster_potentially_incomplete("\u{1F1EF}")); // 🇯 alone
    // A pair is complete — no need to keep buffering
    assert!(!is_cluster_potentially_incomplete("🇯🇵"));
}

#[test]
fn is_cluster_potentially_incomplete_returns_false_for_complete_clusters() {
    assert!(!is_cluster_potentially_incomplete("A"));
    assert!(!is_cluster_potentially_incomplete("あ"));
    assert!(!is_cluster_potentially_incomplete("🌈"));
    assert!(!is_cluster_potentially_incomplete("❤\u{FE0F}"));
    assert!(!is_cluster_potentially_incomplete("👋\u{1F3FD}"));
    assert!(!is_cluster_potentially_incomplete("👨\u{200D}👩\u{200D}👧"));
}

#[test]
fn is_cluster_potentially_incomplete_still_ignores_trailing_vs15() {
    // VS15, like VS16, is a presentation-selector terminator — a
    // trailing VS15 does not imply more characters are coming.
    assert!(!is_cluster_potentially_incomplete("❤\u{FE0E}"));
}

#[test]
fn feed_split_zwj_sequence_across_bytes_reassembles_correctly() {
    let mut t = Terminal::new(80, 24);
    // 👨‍👩‍👧 (family) split byte-by-byte to simulate PTY chunking
    let bytes = "👨\u{200D}👩\u{200D}👧".as_bytes();
    for b in bytes {
        t.feed(&[*b]);
    }
    let leader = t.cell_at(0, 0);
    // If the family is reassembled correctly, the leader should hold
    // the full cluster text — not just the first emoji.
    assert_eq!(leader.text.as_deref(), Some("👨\u{200D}👩\u{200D}👧"));
    assert_eq!(t.cursor_screen_position().1, 2);
}

#[test]
fn feed_split_regional_indicator_across_bytes_becomes_flag() {
    let mut t = Terminal::new(80, 24);
    // 🇯🇵 split byte-by-byte
    let bytes = "🇯🇵".as_bytes();
    for b in bytes {
        t.feed(&[*b]);
    }
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.text.as_deref(), Some("🇯🇵"));
    assert_eq!(t.cursor_screen_position().1, 2);
}

#[test]
fn feed_split_vs16_across_bytes_joins_with_base() {
    let mut t = Terminal::new(80, 24);
    // ❤️ (heart + VS16) split byte-by-byte to simulate PTY chunking
    let bytes = "❤\u{FE0F}".as_bytes();
    for b in bytes {
        t.feed(&[*b]);
    }
    let leader = t.cell_at(0, 0);
    // If the base and VS16 are reassembled correctly, the leader
    // should hold the full cluster text, not just the bare heart.
    assert_eq!(leader.ch, '❤');
    assert_eq!(leader.text.as_deref(), Some("❤\u{FE0F}"));
    assert_eq!(t.cursor_screen_position().1, 2);
}

#[test]
fn feed_ascii_then_vs16_does_not_splice_into_ascii_cell() {
    let mut t = Terminal::new(80, 24);
    // ASCII goes through `print`'s fast path, which must NOT record a
    // `last_leader` — otherwise a VS16 arriving in the next PTY chunk
    // would splice onto the plain 'A' and widen it to 2 cells.
    t.feed(b"A");
    t.feed("\u{FE0F}".as_bytes());
    let a_cell = t.cell_at(0, 0);
    assert_eq!(a_cell.ch, 'A');
    assert!(a_cell.text.is_none(), "'A' must not gain cluster text");
    let vs16_cell = t.cell_at(0, 1);
    // With no valid leader to splice onto, the lone VS16 falls back to
    // being printed as its own (defensive, width=1) cluster.
    assert_eq!(vs16_cell.ch, '\u{FE0F}');
    assert!(vs16_cell.text.is_none());
    assert_eq!(t.cursor_screen_position(), (0, 2));
}

#[test]
fn feed_split_vs15_across_bytes_joins_with_base() {
    let mut t = Terminal::new(80, 24);
    // ❤︎ (heart + VS15) split byte-by-byte to simulate PTY chunking
    let bytes = "❤\u{FE0E}".as_bytes();
    for b in bytes {
        t.feed(&[*b]);
    }
    let leader = t.cell_at(0, 0);
    // If the base and VS15 are reassembled correctly, the leader
    // should hold the full cluster text, not just the bare heart.
    assert_eq!(leader.ch, '❤');
    assert_eq!(leader.text.as_deref(), Some("❤\u{FE0E}"));
    // VS15 forces text presentation, so the cluster stays narrow.
    assert_eq!(t.cursor_screen_position().1, 1);
}

#[test]
fn feed_split_skin_tone_across_bytes_joins_with_base() {
    let mut t = Terminal::new(80, 24);
    // 👋🏽 (wave + skin-tone modifier) split byte-by-byte
    let bytes = "👋\u{1F3FD}".as_bytes();
    for b in bytes {
        t.feed(&[*b]);
    }
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.ch, '👋');
    assert_eq!(leader.text.as_deref(), Some("👋\u{1F3FD}"));
    assert_eq!(t.cursor_screen_position().1, 2);
}

// ---------- extract_row_slice cluster preservation ----------

#[test]
fn extract_row_slice_returns_full_cluster_text_for_multiscalar_leader() {
    let mut t = Terminal::new(80, 24);
    t.feed("A❤\u{FE0F}B".as_bytes());
    // Cell 0 = 'A', Cells 1..=2 = ❤️ (leader + continuation), Cell 3 = 'B'
    let row = &t.active_screen().buffer[t.live_top()];
    let extracted = extract_row_slice(row, 0, 3);
    assert_eq!(extracted, "A❤\u{FE0F}B");
}

#[test]
fn extract_row_slice_returns_full_family_cluster() {
    let mut t = Terminal::new(80, 24);
    t.feed("👨\u{200D}👩\u{200D}👧".as_bytes());
    let row = &t.active_screen().buffer[t.live_top()];
    let extracted = extract_row_slice(row, 0, 1);
    assert_eq!(extracted, "👨\u{200D}👩\u{200D}👧");
}

#[test]
fn extract_row_slice_still_works_for_single_scalar_cells() {
    let mut t = Terminal::new(80, 24);
    t.feed("hello".as_bytes());
    let row = &t.active_screen().buffer[t.live_top()];
    let extracted = extract_row_slice(row, 0, 4);
    assert_eq!(extracted, "hello");
}

#[test]
fn growing_then_shrinking_back_keeps_a_top_prompt_on_screen() {
    // #139 repro: a fresh shell prints its prompt on row 0; hiding the
    // carousel grows the viewport and showing it again shrinks it back.
    let mut t = Terminal::new(20, 5);
    t.feed(b"PS> ");
    t.resize(20, 8);
    t.resize(20, 5);
    assert!(
        row_chars(&t, 0).starts_with("PS> "),
        "{:?}",
        row_chars(&t, 0)
    );
    assert_eq!(t.cursor(), Cursor { col: 4, row: 0 });
}

#[test]
fn shrinking_back_drops_only_blank_rows_below_the_cursor() {
    // Output below the cursor is kept, so the top rows hide as before.
    let mut t = Terminal::new(10, 5);
    t.feed(b"aaa\r\nbbb\r\nccc\r\nddd\x1b[1;1H");
    t.resize(10, 8);
    t.resize(10, 3);
    assert!(
        row_chars(&t, 0).starts_with("bbb"),
        "{:?}",
        row_chars(&t, 0)
    );
    assert!(
        row_chars(&t, 2).starts_with("ddd"),
        "{:?}",
        row_chars(&t, 2)
    );
}

// ---------- Line-fill trimming (#79) ----------

#[test]
fn trailing_coloured_fill_does_not_split_the_line_when_narrowed() {
    let mut t = Terminal::new(10, 4);
    t.feed(b"ab\x1b[44m\x1b[K\x1b[0m\r\nX");
    t.resize(5, 4);
    assert_eq!(t.cell(0, 0).ch, 'a');
    assert_eq!(t.cell(1, 0).ch, 'b');
    assert!(!t.row_wrapped(1));
    assert_eq!(t.cell(0, 1).ch, 'X');
}

#[test]
fn coloured_blank_between_text_is_kept_on_reflow() {
    use crate::cell::Color;
    let mut t = Terminal::new(5, 3);
    t.feed(b"a\x1b[41m \x1b[0mb");
    t.resize(8, 3);
    assert_eq!(t.cell(1, 0).bg, Color::Indexed(1));
    assert_eq!(t.cell(2, 0).ch, 'b');
}

#[test]
fn styled_trailing_blank_is_not_treated_as_line_fill() {
    use crate::cell::Color;
    let mut t = Terminal::new(5, 3);
    t.feed(b"ab\x1b[41;4m   \x1b[0m");
    t.resize(8, 3);
    assert_eq!(t.cell(2, 0).bg, Color::Indexed(1));
    assert!(t.cell(2, 0).attrs.underline);
}

#[test]
fn reflow_shrinking_coloured_line_does_not_split() {
    use crate::cell::Color;
    let mut t = Terminal::new(80, 4);
    t.feed(b"abcdefghijklmnopqrst\x1b[44m\x1b[K\x1b[0m\r\nX");
    t.resize(60, 4);
    assert!(!t.row_wrapped(0));
    assert!(!t.row_wrapped(1));
    assert_eq!(t.cell(0, 1).ch, 'X');
    for c in 0..20u16 {
        assert_ne!(t.cell(c, 0).ch, ' ', "col {c}");
    }
    for c in 20..60u16 {
        assert_eq!(t.cell(c, 0).ch, ' ', "col {c}");
        assert_eq!(t.cell(c, 0).bg, Color::Indexed(4), "col {c}");
    }
}

#[test]
fn reflow_full_width_coloured_blank_row_preserves_single_row() {
    use crate::cell::Color;
    let mut t = Terminal::new(20, 4);
    t.feed(b"\x1b[44m\x1b[2K\x1b[0m\r\nX");
    t.resize(10, 4);
    for c in 0..10u16 {
        assert_eq!(t.cell(c, 0).bg, Color::Indexed(4), "narrow col {c}");
    }
    assert!(!t.row_wrapped(1));
    assert_eq!(t.cell(0, 1).ch, 'X');
    t.resize(30, 4);
    for c in 0..30u16 {
        assert_eq!(t.cell(c, 0).bg, Color::Indexed(4), "wide col {c}");
    }
    assert!(!t.row_wrapped(1));
    assert_eq!(t.cell(0, 1).ch, 'X');
}

#[test]
fn reflow_wrapped_coloured_line_pads_only_last_chunk() {
    use crate::cell::Color;
    let mut t = Terminal::new(20, 4);
    t.feed(b"abcdefghijklmno\x1b[44m\x1b[K\x1b[0m\r\nX");
    t.resize(10, 4);
    assert!(!t.row_wrapped(0));
    assert!(t.row_wrapped(1));
    assert!(!t.row_wrapped(2));
    assert_eq!(t.cell(0, 1).ch, 'k');
    for c in 0..10u16 {
        assert_eq!(t.cell(c, 0).bg, Color::Default, "chunk 1 col {c}");
    }
    for c in 0..5u16 {
        assert_ne!(t.cell(c, 1).ch, ' ');
        assert_eq!(t.cell(c, 1).bg, Color::Default);
    }
    for c in 5..10u16 {
        assert_eq!(t.cell(c, 1).bg, Color::Indexed(4), "chunk 2 col {c}");
    }
    assert_eq!(t.cell(0, 2).ch, 'X');
}

#[test]
fn reflow_trailing_coloured_blanks_only_peels_last_uniform_run() {
    use crate::cell::Color;
    let mut t = Terminal::new(10, 4);
    t.feed(b"ab\x1b[41m  \x1b[44m\x1b[K\x1b[0m");
    t.feed(b"\r\nX");
    t.resize(6, 4);
    assert!(!t.row_wrapped(1));
    assert_eq!(t.cell(0, 1).ch, 'X');
    assert_eq!(t.cell(2, 0).bg, Color::Indexed(1));
    assert_eq!(t.cell(3, 0).bg, Color::Indexed(1));
    assert_eq!(t.cell(4, 0).bg, Color::Indexed(4));
    assert_eq!(t.cell(5, 0).bg, Color::Indexed(4));
}

#[test]
fn reflow_powerline_badge_does_not_leak_fill() {
    use crate::cell::Color;
    let mut t = Terminal::new(20, 4);
    t.feed(b"\x1b[44m ~ \x1b[0m\r\nX");
    t.resize(30, 4);
    for c in 3..30u16 {
        assert_eq!(t.cell(c, 0).bg, Color::Default, "col {c}");
    }
}

#[test]
fn reflow_trailing_whitespace_marker_does_not_leak_fill() {
    use crate::cell::Color;
    let mut t = Terminal::new(20, 4);
    t.feed(b"+foo\x1b[41m   \x1b[m\r\nX");
    t.resize(30, 4);
    for c in 7..30u16 {
        assert_eq!(t.cell(c, 0).bg, Color::Default, "col {c}");
    }
}

#[test]
fn reflow_cursor_after_badge_stays_put() {
    let mut t = Terminal::new(20, 4);
    t.feed(b"\x1b[44m ~ \x1b[0m");
    t.resize(30, 4);
    assert_eq!(t.cursor().col, 3);
}

#[test]
fn reflow_mid_line_ech_is_not_line_fill() {
    use crate::cell::Color;
    let mut t = Terminal::new(20, 4);
    t.feed(b"\x1b[44m\x1b[5X\x1b[0m");
    t.resize(30, 4);
    for c in 5..30u16 {
        assert_eq!(t.cell(c, 0).bg, Color::Default, "col {c}");
    }
}

#[test]
fn reflow_wide_char_spill_gap_in_non_last_chunk_stays_default() {
    use crate::cell::Color;
    let mut t = Terminal::new(20, 4);
    t.feed("abcdefghi\u{3042}\u{3044}\u{3046}\x1b[44m\x1b[K\x1b[0m\r\nX".as_bytes());
    t.resize(10, 4);
    assert!(!t.row_wrapped(0));
    assert!(t.row_wrapped(1));
    assert_eq!(t.cell(9, 0).bg, Color::Default);
    assert_eq!(t.cell(0, 1).ch, '\u{3042}');
    for c in 6..10u16 {
        assert_eq!(t.cell(c, 1).bg, Color::Indexed(4), "last chunk col {c}");
    }
    assert_eq!(t.cell(0, 2).ch, 'X');
}

#[test]
fn reflow_exact_fit_round_trip_keeps_line_fill() {
    use crate::cell::Color;
    let mut t = Terminal::new(40, 4);
    t.feed(b"abcdefghijklmnopqrst\x1b[44m\x1b[K\x1b[0m\r\nX");
    // 20 chars at 10 cols fill two chunks exactly, leaving no padding cells.
    t.resize(10, 4);
    assert!(t.row_wrapped(1));
    t.resize(40, 4);
    assert!(!t.row_wrapped(1));
    assert_eq!(t.cell(0, 1).ch, 'X');
    for c in 0..20u16 {
        assert_eq!(t.cell(c, 0).ch, (b'a' + c as u8) as char, "col {c}");
    }
    for c in 20..40u16 {
        assert_eq!(t.cell(c, 0).bg, Color::Indexed(4), "col {c}");
    }
}

// ---------- Row::fill_bg hint invalidation (#79) ----------

/// After `setup`, widen an exact-fit row and assert nothing past `from` is blue.
fn assert_no_phantom_band(setup: &[u8], from: u16) {
    use crate::cell::Color;
    let mut t = Terminal::new(40, 4);
    t.feed(b"abcdefghij\x1b[44m\x1b[K\x1b[0m\r\nX");
    t.resize(10, 4);
    t.feed(setup);
    t.resize(40, 4);
    for c in from..40u16 {
        assert_ne!(
            t.cell(c, 0).bg,
            Color::Indexed(4),
            "phantom band at col {c}"
        );
    }
}

#[test]
fn rewriting_exact_fit_row_with_full_width_text_leaves_no_phantom_fill() {
    assert_no_phantom_band(b"\x1b[1;1H0123456789", 10);
}

#[test]
fn clearing_screen_then_writing_leaves_no_phantom_fill() {
    assert_no_phantom_band(b"\x1b[2J\x1b[1;1Hhi", 2);
}

#[test]
fn erase_in_line_on_exact_fit_row_leaves_no_phantom_fill() {
    assert_no_phantom_band(b"\x1b[1;1Hhello\x1b[0m\x1b[K", 5);
}

// ---------- End-to-end VT sequences + reflow (#79) ----------

#[test]
fn vt_blue_el_line_narrowed_has_no_extra_row_and_fill_spans_new_width() {
    use crate::cell::Color;
    let mut t = Terminal::new(80, 5);
    t.feed(b"\x1b[44mdiff text\x1b[K\x1b[0m\r\nsecond row");
    t.resize(20, 5);
    assert_eq!(row_chars(&t, 0).trim_end(), "diff text");
    assert_eq!(row_chars(&t, 1).trim_end(), "second row");
    assert!(!t.row_wrapped(1));
    for c in 0..20u16 {
        assert_eq!(t.cell(c, 0).bg, Color::Indexed(4), "fill col {c}");
    }
    assert_eq!(t.cell(0, 2).ch, ' ');
}

#[test]
fn vt_full_width_green_erase_narrowed_stays_one_green_row() {
    use crate::cell::Color;
    let mut t = Terminal::new(80, 5);
    t.feed(b"\x1b[42m\x1b[2K\x1b[0m");
    t.resize(40, 5);
    for c in 0..40u16 {
        assert_eq!(t.cell(c, 0).bg, Color::Indexed(2), "green col {c}");
    }
    assert!(!t.row_wrapped(1));
    for c in 0..40u16 {
        assert_eq!(t.cell(c, 1).bg, Color::Default, "row 1 col {c}");
    }
}

#[test]
fn vt_coloured_text_with_fill_narrowed_then_widened() {
    use crate::cell::Color;
    let mut t = Terminal::new(40, 5);
    t.feed(b"\x1b[44m diff text \x1b[K\x1b[0m\r\nnext");
    t.resize(20, 5);
    assert!(!t.row_wrapped(1));
    assert_eq!(row_chars(&t, 0).trim(), "diff text");
    for c in 0..20u16 {
        assert_eq!(t.cell(c, 0).bg, Color::Indexed(4), "narrow col {c}");
    }
    assert_eq!(row_chars(&t, 1).trim_end(), "next");
    t.resize(60, 5);
    assert!(!t.row_wrapped(1));
    assert_eq!(row_chars(&t, 0).trim(), "diff text");
    for c in 0..60u16 {
        assert_eq!(t.cell(c, 0).bg, Color::Indexed(4), "wide col {c}");
    }
    assert_eq!(row_chars(&t, 1).trim_end(), "next");
}
