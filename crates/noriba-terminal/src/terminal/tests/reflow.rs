use super::super::*;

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

// ---------- Cursor on a wide character's continuation cell (#9) ----------

/// `a`, a wide character on columns 1-2, `b`; the cursor on column `cup_col` (1-based, as CUP takes it).
fn wide_line_with_cursor_at(cols: u16, cup_col: u16) -> Terminal {
    let mut t = Terminal::new(cols, 3);
    t.feed("a\u{6f22}b".as_bytes());
    t.feed(format!("\x1b[1;{cup_col}H").as_bytes());
    t
}

#[test]
fn cursor_on_a_continuation_cell_stays_there_when_widened() {
    let mut t = wide_line_with_cursor_at(10, 3);
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
    t.resize(20, 3);
    assert_eq!(t.cell(1, 0).ch, '\u{6f22}');
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn cursor_on_a_continuation_cell_stays_there_when_narrowed() {
    let mut t = wide_line_with_cursor_at(10, 3);
    t.resize(6, 3);
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
    let mut t = wide_line_with_cursor_at(10, 3);
    t.resize(3, 3);
    // The wide character still ends row 0; the cursor must not move on to `b` on row 1.
    assert_eq!(t.cell(1, 0).ch, '\u{6f22}');
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn cursor_follows_a_wide_character_pushed_to_the_next_row_and_back() {
    let mut t = Terminal::new(10, 3);
    t.feed("abc\u{6f22}d".as_bytes());
    t.feed(b"\x1b[1;5H");
    assert_eq!(t.cursor(), Cursor { col: 4, row: 0 });
    t.resize(4, 3);
    assert_eq!(t.cell(0, 1).ch, '\u{6f22}');
    assert_eq!(t.cursor(), Cursor { col: 1, row: 1 });
    t.resize(10, 3);
    // The blank gap left at the end of row 0 by the pushed character stays in
    // the logical line, so the character is on columns 4-5 and the cursor on 5.
    assert_eq!(t.cell(4, 0).ch, '\u{6f22}');
    assert_eq!(t.cursor(), Cursor { col: 5, row: 0 });
}

#[test]
fn cursor_on_a_continuation_cell_inside_a_wrapped_line_keeps_its_character() {
    let mut t = Terminal::new(6, 4);
    // Row 0 `abcdef` wraps; row 1 is `g`, the wide character on columns 1-2, `h`.
    t.feed("abcdefg\u{6f22}h".as_bytes());
    t.feed(b"\x1b[2;3H");
    assert_eq!(t.cursor(), Cursor { col: 2, row: 1 });
    for cols in [4u16, 12, 5, 6] {
        t.resize(cols, 4);
        let c = t.cursor();
        assert!(c.col >= 1, "cols {cols}: {c:?}");
        assert_eq!(
            t.cell(c.col - 1, c.row).ch,
            '\u{6f22}',
            "cols {cols}: {c:?}"
        );
    }
    // `g`, the spill gap and the wide character (columns 2-3): the cursor is on 3.
    assert_eq!(t.cursor(), Cursor { col: 3, row: 1 });
}

#[test]
fn cursor_on_a_wide_leader_or_after_the_character_is_not_moved() {
    let mut t = wide_line_with_cursor_at(10, 2);
    t.resize(20, 3);
    assert_eq!(t.cursor(), Cursor { col: 1, row: 0 });
    let mut t = wide_line_with_cursor_at(10, 4);
    t.resize(20, 3);
    assert_eq!(t.cursor(), Cursor { col: 3, row: 0 });
}

#[test]
fn pending_wrap_after_a_wide_character_still_lands_after_it() {
    let mut t = Terminal::new(4, 3);
    t.feed("ab\u{6f22}".as_bytes());
    t.resize(10, 3);
    assert_eq!(t.cursor(), Cursor { col: 4, row: 0 });
}

#[test]
fn cursor_on_a_continuation_cell_stays_there_on_the_alternate_screen() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[?1049h");
    t.feed("a\u{6f22}b".as_bytes());
    t.feed(b"\x1b[1;3H");
    t.resize(20, 3);
    assert_eq!(t.active(), ActiveScreen::Alternate);
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn narrowing_to_one_column_keeps_the_cursor_on_screen_without_a_pending_wrap() {
    let mut t = wide_line_with_cursor_at(10, 3);
    t.resize(1, 3);
    // One column per row: `a`, the wide character's row, `b`. The cursor
    // stays on the wide character's row, not on `a` or `b`.
    assert_eq!(t.cell(0, 0).ch, 'a');
    assert_eq!(t.cell(0, 2).ch, 'b');
    assert_eq!(t.cursor(), Cursor { col: 0, row: 1 });
    assert!(!t.primary.pending_wrap);
}

#[test]
fn random_resizes_with_wide_characters_keep_the_cursor_in_bounds() {
    // xorshift64, fixed seed: the same sequence on every run and on every OS.
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % n
    };
    for _ in 0..200 {
        let mut cols = 1 + next(40) as u16;
        let rows = 1 + next(6) as u16;
        let mut t = Terminal::new(cols, rows);
        for _ in 0..(1 + next(60)) {
            match next(6) {
                0 => t.feed("\u{6f22}".as_bytes()),
                1 => t.feed("\u{3042}\u{3044}".as_bytes()),
                2 => t.feed(b"\r\n"),
                3 => {
                    let r = 1 + next(rows as u64);
                    let c = 1 + next(cols as u64);
                    t.feed(format!("\x1b[{r};{c}H").as_bytes())
                }
                _ => t.feed(&[b'a' + next(26) as u8]),
            }
        }
        for _ in 0..8 {
            cols = 1 + next(40) as u16;
            t.resize(cols, rows);
            let c = t.cursor();
            assert!(c.col < cols, "col {} at {cols} cols", c.col);
            assert!(c.row < rows, "row {} at {rows} rows", c.row);
            // `cursor()` saturates at the live top, so also check the raw row:
            // it must not sit above the live screen.
            let live_top = t.primary.buffer.len() - rows as usize;
            assert!(
                (live_top..t.primary.buffer.len()).contains(&t.primary.cursor_row),
                "raw row {} outside {live_top}..{}",
                t.primary.cursor_row,
                t.primary.buffer.len()
            );
            assert_eq!(t.live_rows().count(), rows as usize);
            assert!(t.live_rows().all(|r| r.cells.len() == cols as usize));
        }
    }
}

#[test]
fn pending_wrap_after_a_wide_character_in_a_one_column_row_is_not_a_continuation_cell() {
    let mut t = Terminal::new(1, 3);
    t.feed("\u{6f22}".as_bytes());
    assert_eq!(t.cell(0, 0).ch, '\u{6f22}');
    assert!(t.primary.pending_wrap);
    t.resize(10, 3);
    assert_eq!(t.cell(0, 0).ch, '\u{6f22}');
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}
