use super::super::*;

// ---------- Basic printable / control chars ----------

#[test]
fn feed_printable_ascii_writes_cells_left_to_right() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hi");
    assert_eq!(t.cell(0, 0).ch, 'h');
    assert_eq!(t.cell(1, 0).ch, 'i');
    assert_eq!(t.cell(2, 0).ch, ' ');
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn feed_wraps_to_next_row_when_reaching_right_edge() {
    let mut t = Terminal::new(3, 3);
    t.feed(b"abcd");
    assert_eq!(t.cell(0, 0).ch, 'a');
    assert_eq!(t.cell(2, 0).ch, 'c');
    assert_eq!(t.cell(0, 1).ch, 'd');
    assert_eq!(t.cursor(), Cursor { col: 1, row: 1 });
}

#[test]
fn feed_skips_non_printable_below_0x20_and_above_0x7e_in_this_task() {
    let mut t = Terminal::new(5, 2);
    t.feed(b"\x00A\x01B");
    assert_eq!(t.cell(0, 0).ch, 'A');
    assert_eq!(t.cell(1, 0).ch, 'B');
}

#[test]
fn cr_returns_cursor_to_column_zero() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abc\r");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
}

#[test]
fn lf_moves_cursor_down_one_row_keeping_column() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abc\n");
    assert_eq!(t.cursor(), Cursor { col: 3, row: 1 });
}

#[test]
fn crlf_moves_to_start_of_next_row() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abc\r\n");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 1 });
}

#[test]
fn backspace_moves_cursor_left_but_stops_at_column_zero() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"ab\x08");
    assert_eq!(t.cursor(), Cursor { col: 1, row: 0 });
    t.feed(b"\x08\x08\x08");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
}

#[test]
fn horizontal_tab_advances_to_next_multiple_of_eight() {
    let mut t = Terminal::new(40, 3);
    t.feed(b"\t");
    assert_eq!(t.cursor(), Cursor { col: 8, row: 0 });
    t.feed(b"X\t");
    assert_eq!(t.cursor(), Cursor { col: 16, row: 0 });
}

#[test]
fn bell_is_consumed_without_moving_cursor_or_writing() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x07");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
    assert_eq!(t.cell(0, 0).ch, ' ');
}

// ---------- Cursor visibility (DECTCEM, ?25) ----------

#[test]
fn cursor_visible_starts_true() {
    let t = Terminal::new(2, 1);
    assert!(t.cursor_visible());
}

#[test]
fn csi_25_l_hides_cursor() {
    let mut t = Terminal::new(2, 1);
    t.feed(b"\x1b[?25l");
    assert!(!t.cursor_visible());
}

#[test]
fn csi_25_h_shows_cursor() {
    let mut t = Terminal::new(2, 1);
    t.feed(b"\x1b[?25l");
    t.feed(b"\x1b[?25h");
    assert!(t.cursor_visible());
}

#[test]
fn csi_multi_param_25_and_2004_toggle_together() {
    // Verify the shared handle_private_mode loop still routes each
    // param independently when a single CSI carries several modes.
    let mut t = Terminal::new(2, 1);
    t.feed(b"\x1b[?25;2004h");
    assert!(t.cursor_visible());
    assert!(t.bracketed_paste_active());
    t.feed(b"\x1b[?25;2004l");
    assert!(!t.cursor_visible());
    assert!(!t.bracketed_paste_active());
}

#[test]
fn cursor_visibility_survives_grid_resize() {
    let mut t = Terminal::new(4, 2);
    t.feed(b"\x1b[?25l");
    t.resize(8, 4);
    assert!(!t.cursor_visible());
}

// ---------- DECSCUSR ----------

#[test]
fn cursor_defaults_to_blinking_block() {
    let t = Terminal::new(4, 1);
    assert_eq!(t.cursor_style(), CursorStyle::Block);
    assert!(t.cursor_blinking());
}

#[test]
fn terminal_with_defaults_honours_the_supplied_cursor_style() {
    let t = Terminal::with_defaults(
        4,
        1,
        TerminalDefaults {
            cursor_style: CursorStyle::Bar,
            cursor_blinking: false,
            scrollback_lines: 100,
            ..TerminalDefaults::default()
        },
    );
    assert_eq!(t.cursor_style(), CursorStyle::Bar);
    assert!(!t.cursor_blinking());
}

#[test]
fn decscusr_0_and_1_both_select_blinking_block() {
    for seq in [b"\x1b[0 q".as_ref(), b"\x1b[1 q".as_ref()] {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b[2 q");
        assert!(!t.cursor_blinking());
        t.feed(seq);
        assert_eq!(t.cursor_style(), CursorStyle::Block);
        assert!(t.cursor_blinking());
    }
}

#[test]
fn decscusr_2_selects_steady_block() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b[2 q");
    assert_eq!(t.cursor_style(), CursorStyle::Block);
    assert!(!t.cursor_blinking());
}

#[test]
fn decscusr_3_and_4_select_underscore() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b[3 q");
    assert_eq!(t.cursor_style(), CursorStyle::Underscore);
    assert!(t.cursor_blinking());
    t.feed(b"\x1b[4 q");
    assert_eq!(t.cursor_style(), CursorStyle::Underscore);
    assert!(!t.cursor_blinking());
}

#[test]
fn decscusr_5_and_6_select_bar() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b[5 q");
    assert_eq!(t.cursor_style(), CursorStyle::Bar);
    assert!(t.cursor_blinking());
    t.feed(b"\x1b[6 q");
    assert_eq!(t.cursor_style(), CursorStyle::Bar);
    assert!(!t.cursor_blinking());
}

#[test]
fn decscusr_no_param_defaults_to_blinking_block() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b[6 q");
    t.feed(b"\x1b[ q");
    assert_eq!(t.cursor_style(), CursorStyle::Block);
    assert!(t.cursor_blinking());
}

#[test]
fn decscusr_unknown_param_leaves_state_unchanged() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b[5 q");
    t.feed(b"\x1b[9 q");
    assert_eq!(t.cursor_style(), CursorStyle::Bar);
    assert!(t.cursor_blinking());
}

#[test]
fn plain_csi_q_without_space_intermediate_does_not_touch_cursor_style() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b[5 q");
    t.feed(b"\x1b[q");
    assert_eq!(t.cursor_style(), CursorStyle::Bar);
    assert!(t.cursor_blinking());
}

#[test]
fn set_cursor_style_overrides_current_value() {
    let mut t = Terminal::new(4, 1);
    assert_eq!(t.cursor_style(), CursorStyle::Block);
    t.set_cursor_style(CursorStyle::Underscore);
    assert_eq!(t.cursor_style(), CursorStyle::Underscore);
    t.set_cursor_style(CursorStyle::Bar);
    assert_eq!(t.cursor_style(), CursorStyle::Bar);
}

#[test]
fn set_cursor_blinking_overrides_current_value() {
    let mut t = Terminal::new(4, 1);
    assert!(t.cursor_blinking());
    t.set_cursor_blinking(false);
    assert!(!t.cursor_blinking());
    t.set_cursor_blinking(true);
    assert!(t.cursor_blinking());
}

#[test]
fn set_cursor_style_survives_until_next_decscusr() {
    let mut t = Terminal::new(4, 1);
    t.set_cursor_style(CursorStyle::Bar);
    t.set_cursor_blinking(false);
    assert_eq!(t.cursor_style(), CursorStyle::Bar);
    assert!(!t.cursor_blinking());
    // Shell DECSCUSR still wins after an external set.
    t.feed(b"\x1b[3 q");
    assert_eq!(t.cursor_style(), CursorStyle::Underscore);
    assert!(t.cursor_blinking());
}
