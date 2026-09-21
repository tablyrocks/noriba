//! Terminal emulator unit tests (moved from inline `mod tests` in terminal/mod.rs).
use super::*;

    use std::time::Instant;

    // ---------- DSR / CPR response infrastructure ----------

    #[test]
    fn drain_out_returns_empty_when_no_response_pending() {
        let mut t = Terminal::new(80, 24);
        assert!(t.drain_out().is_empty());
        assert!(t.drain_out().is_empty()); // idempotent
    }

    #[test]
    fn cpr_at_origin_reports_1_1() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[6n");
        assert_eq!(t.drain_out(), b"\x1b[1;1R".to_vec());
    }

    #[test]
    fn cpr_after_cup_reports_new_position() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[10;20H\x1b[6n");
        assert_eq!(t.drain_out(), b"\x1b[10;20R".to_vec());
    }

    #[test]
    fn cpr_after_printing_reports_advanced_col() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"hello\x1b[6n");
        // 5 chars printed → cursor at col 5 (0-based) → CPR reports 6 (1-based)
        assert_eq!(t.drain_out(), b"\x1b[1;6R".to_vec());
    }

    #[test]
    fn dsr_5_reports_ok() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[5n");
        assert_eq!(t.drain_out(), b"\x1b[0n".to_vec());
    }

    #[test]
    fn unknown_dsr_variant_is_silently_dropped() {
        let mut t = Terminal::new(80, 24);
        // param=99 is not a known DSR selector; must not emit a bogus reply
        t.feed(b"\x1b[99n");
        assert!(t.drain_out().is_empty());
    }

    #[test]
    fn private_dsr_is_silently_dropped() {
        let mut t = Terminal::new(80, 24);
        // \E[?6n = DECXCPR (private CPR variant) — Feature 4 scope-out
        t.feed(b"\x1b[?6n");
        assert!(t.drain_out().is_empty());
    }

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

    // ---------- CSI cursor motion ----------

    #[test]
    fn csi_cuu_moves_cursor_up() {
        let mut t = Terminal::new(10, 5);
        t.set_cursor(Cursor { col: 3, row: 3 });
        t.feed(b"\x1b[2A");
        assert_eq!(t.cursor(), Cursor { col: 3, row: 1 });
    }

    #[test]
    fn csi_cuu_no_param_defaults_to_one() {
        let mut t = Terminal::new(10, 5);
        t.set_cursor(Cursor { col: 3, row: 3 });
        t.feed(b"\x1b[A");
        assert_eq!(t.cursor(), Cursor { col: 3, row: 2 });
    }

    #[test]
    fn csi_cud_moves_cursor_down_bounded_by_lines() {
        let mut t = Terminal::new(10, 5);
        t.set_cursor(Cursor { col: 0, row: 4 });
        t.feed(b"\x1b[3B");
        assert_eq!(t.cursor(), Cursor { col: 0, row: 4 });
    }

    #[test]
    fn csi_cuf_and_cub_move_horizontally() {
        let mut t = Terminal::new(10, 5);
        t.set_cursor(Cursor { col: 5, row: 2 });
        t.feed(b"\x1b[2C");
        assert_eq!(t.cursor(), Cursor { col: 7, row: 2 });
        t.feed(b"\x1b[3D");
        assert_eq!(t.cursor(), Cursor { col: 4, row: 2 });
    }

    #[test]
    fn csi_cup_absolute_positioning_is_one_based() {
        let mut t = Terminal::new(10, 5);
        t.feed(b"\x1b[3;5H");
        assert_eq!(t.cursor(), Cursor { col: 4, row: 2 });
    }

    #[test]
    fn csi_cup_no_params_moves_to_origin() {
        let mut t = Terminal::new(10, 5);
        t.set_cursor(Cursor { col: 4, row: 2 });
        t.feed(b"\x1b[H");
        assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
    }

    // ---------- Erase in line / display ----------

    #[test]
    fn csi_el_0_erases_from_cursor_to_end_of_line() {
        let mut t = Terminal::new(5, 2);
        t.feed(b"abcde");
        t.set_cursor(Cursor { col: 2, row: 0 });
        t.feed(b"\x1b[K");
        assert_eq!(t.cell(0, 0).ch, 'a');
        assert_eq!(t.cell(1, 0).ch, 'b');
        assert_eq!(t.cell(2, 0).ch, ' ');
        assert_eq!(t.cell(3, 0).ch, ' ');
        assert_eq!(t.cell(4, 0).ch, ' ');
    }

    #[test]
    fn csi_el_1_erases_from_start_of_line_to_cursor_inclusive() {
        let mut t = Terminal::new(5, 2);
        t.feed(b"abcde");
        t.set_cursor(Cursor { col: 2, row: 0 });
        t.feed(b"\x1b[1K");
        assert_eq!(t.cell(0, 0).ch, ' ');
        assert_eq!(t.cell(1, 0).ch, ' ');
        assert_eq!(t.cell(2, 0).ch, ' ');
        assert_eq!(t.cell(3, 0).ch, 'd');
        assert_eq!(t.cell(4, 0).ch, 'e');
    }

    #[test]
    fn csi_el_2_erases_entire_line() {
        let mut t = Terminal::new(5, 2);
        t.feed(b"abcde");
        t.feed(b"\x1b[2K");
        for c in 0..5 {
            assert_eq!(t.cell(c, 0).ch, ' ');
        }
    }

    #[test]
    fn csi_ed_2_erases_entire_screen() {
        let mut t = Terminal::new(3, 2);
        t.feed(b"abc\r\ndef");
        t.feed(b"\x1b[2J");
        for r in 0..2 {
            for c in 0..3 {
                assert_eq!(t.cell(c, r).ch, ' ');
            }
        }
    }

    // ---------- SGR ----------

    #[test]
    fn sgr_reset_returns_to_default_colors_and_attrs() {
        let mut t = Terminal::new(3, 1);
        t.feed(b"\x1b[31;1mA\x1b[0mB");
        assert_eq!(t.cell(0, 0).fg, Color::Indexed(1));
        assert!(t.cell(0, 0).attrs.bold);
        assert_eq!(t.cell(1, 0).fg, Color::Default);
        assert!(!t.cell(1, 0).attrs.bold);
    }

    #[test]
    fn sgr_basic_foreground_colors_30_to_37_set_indexed_0_to_7() {
        let mut t = Terminal::new(8, 1);
        for i in 0..8u8 {
            let seq = format!("\x1b[{}mX", 30 + i);
            t.feed(seq.as_bytes());
        }
        for i in 0..8u8 {
            assert_eq!(t.cell(i as u16, 0).fg, Color::Indexed(i));
        }
    }

    #[test]
    fn sgr_bright_foreground_90_to_97_set_indexed_8_to_15() {
        let mut t = Terminal::new(8, 1);
        for i in 0..8u8 {
            let seq = format!("\x1b[{}mY", 90 + i);
            t.feed(seq.as_bytes());
        }
        for i in 0..8u8 {
            assert_eq!(t.cell(i as u16, 0).fg, Color::Indexed(8 + i));
        }
    }

    #[test]
    fn sgr_background_colors_40_to_47_set_indexed_bg() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[41mX");
        assert_eq!(t.cell(0, 0).bg, Color::Indexed(1));
    }

    #[test]
    fn sgr_38_5_n_selects_256_color_foreground() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[38;5;208mA");
        assert_eq!(t.cell(0, 0).fg, Color::Indexed(208));
    }

    #[test]
    fn sgr_38_2_r_g_b_selects_rgb_foreground() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[38;2;255;100;50mA");
        assert_eq!(t.cell(0, 0).fg, Color::Rgb(255, 100, 50));
    }

    #[test]
    fn sgr_48_5_n_selects_256_color_background() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[48;5;123mA");
        assert_eq!(t.cell(0, 0).bg, Color::Indexed(123));
    }

    #[test]
    fn sgr_48_2_r_g_b_selects_rgb_background() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[48;2;20;30;40mA");
        assert_eq!(t.cell(0, 0).bg, Color::Rgb(20, 30, 40));
    }

    #[test]
    fn sgr_extended_color_can_mix_with_other_params() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[1;38;5;196;4mA");
        let cell = t.cell(0, 0);
        assert!(cell.attrs.bold);
        assert_eq!(cell.fg, Color::Indexed(196));
        assert!(cell.attrs.underline);
    }

    #[test]
    fn sgr_extended_color_over_255_gets_clamped() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[38;2;999;500;300mA");
        assert_eq!(t.cell(0, 0).fg, Color::Rgb(255, 255, 255));
    }

    // ---------- Bracketed paste ----------

    #[test]
    fn bracketed_paste_starts_off() {
        let t = Terminal::new(2, 1);
        assert!(!t.bracketed_paste_active());
    }

    #[test]
    fn csi_2004_h_enables_bracketed_paste() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[?2004h");
        assert!(t.bracketed_paste_active());
    }

    #[test]
    fn csi_2004_l_disables_bracketed_paste() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[?2004h");
        t.feed(b"\x1b[?2004l");
        assert!(!t.bracketed_paste_active());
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

    // ---------- Alternate screen (?1049) ----------

    #[test]
    fn dec_1049_sets_enter_alternate_screen_active() {
        let mut t = Terminal::new(80, 24);
        // Write a marker into primary so we can prove alternate is a clean slate
        t.feed(b"hello");
        assert_eq!(t.active(), ActiveScreen::Primary);
        // \x1b[?1049h — enter alternate screen (+ save cursor)
        t.feed(b"\x1b[?1049h");
        assert_eq!(t.active(), ActiveScreen::Alternate);
        // Alternate cursor starts at (0, 0)
        let cur = t.cursor();
        assert_eq!(cur.row, 0);
        assert_eq!(cur.col, 0);
    }

    #[test]
    fn dec_1049_leaves_primary_buffer_untouched_on_enter() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"primary content");
        t.feed(b"\x1b[?1049h");
        // Alt is active; write into alt
        t.feed(b"alt content");
        // Go back to primary
        t.feed(b"\x1b[?1049l");
        assert_eq!(t.active(), ActiveScreen::Primary);
        // Row 0 col 0-14 should still be "primary content"
        let row0 = t.visible_row(0).unwrap();
        let text: String = (0..15).map(|c| row0.cells[c as usize].ch).collect();
        assert_eq!(text, "primary content");
    }

    #[test]
    fn dec_1049_restores_cursor_and_sgr_on_leave() {
        let mut t = Terminal::new(80, 24);
        // Move cursor to (2, 5) with red foreground via SGR
        t.feed(b"\x1b[3;6H\x1b[31mX");
        let before = t.cursor();
        t.feed(b"\x1b[?1049h");
        // Reset SGR + move cursor inside alt
        t.feed(b"\x1b[0m\x1b[10;20H");
        // Restore
        t.feed(b"\x1b[?1049l");
        let after = t.cursor();
        assert_eq!(before.row, after.row);
        assert_eq!(before.col, after.col);
        // (SGR restoration is verified indirectly by writing a char and
        // checking the cell colour in a later coverage-oriented test; the
        // key contract here is cursor position + being back on Primary.)
        assert_eq!(t.active(), ActiveScreen::Primary);
    }

    #[test]
    fn dec_1049_enter_clears_alternate_buffer_between_entries() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?1049h");
        t.feed(b"first entry text");
        t.feed(b"\x1b[?1049l");
        t.feed(b"\x1b[?1049h");
        // Row 0 should be blank on this second entry
        let row0 = t.visible_row(0).unwrap();
        assert_eq!(row0.cells[0].ch, ' ');
    }

    #[test]
    fn dec_1049_enter_clears_selection() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"selectable text");
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(0, 10);
        assert!(t.selection().is_some());
        t.feed(b"\x1b[?1049h");
        assert!(t.selection().is_none());
    }

    #[test]
    fn resize_while_alternate_active_does_not_panic_after_switch_back() {
        let mut t = Terminal::new(80, 24);
        // Fill primary's row 0 completely at the original 80-col width.
        let line: String = "a".repeat(80);
        t.feed(line.as_bytes());
        t.feed(b"\x1b[?1049h");
        // Widen while the alternate screen is active — before the fix,
        // only `alternate.buffer` got rebuilt to 120 cols, leaving
        // `primary.buffer` stuck at 80-wide rows even though `self.cols`
        // became 120.
        t.resize(120, 24);
        t.feed(b"\x1b[?1049l");
        // Move cursor to col 100 (0-based) on row 0 and print — before the
        // fix this indexed primary's still-80-wide row and panicked.
        t.feed(b"\x1b[1;101H");
        t.feed(b"X");
        assert_eq!(t.cursor().col, 101);
    }

    // ---------- Mouse tracking (?1000 / ?1002 / ?1006) ----------

    #[test]
    fn mouse_tracking_starts_off() {
        let t = Terminal::new(80, 24);
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
        assert!(!t.is_mouse_tracking_active());
    }

    #[test]
    fn dec_1000_toggles_normal_tracking() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?1000h");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::Normal);
        assert!(t.is_mouse_tracking_active());
        t.feed(b"\x1b[?1000l");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
    }

    #[test]
    fn dec_1002_toggles_button_event_tracking() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?1002h");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::ButtonEvent);
        t.feed(b"\x1b[?1002l");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
    }

    #[test]
    fn dec_1002_supersedes_1000_when_both_set() {
        // xterm behavior: setting a mode makes it active regardless of what
        // was there. Turning off the currently-active mode drops to Off;
        // turning off a non-active mode is a no-op.
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?1000h");
        t.feed(b"\x1b[?1002h");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::ButtonEvent);
        // Turning off ?1000 while ButtonEvent is active does NOT drop to Off
        t.feed(b"\x1b[?1000l");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::ButtonEvent);
        // Turning off ?1002 does drop to Off
        t.feed(b"\x1b[?1002l");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
    }

    #[test]
    fn mouse_encoding_starts_default() {
        let t = Terminal::new(80, 24);
        assert_eq!(t.mouse_encoding(), MouseEncoding::Default);
    }

    #[test]
    fn dec_1006_toggles_sgr_encoding() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?1006h");
        assert_eq!(t.mouse_encoding(), MouseEncoding::Sgr);
        t.feed(b"\x1b[?1006l");
        assert_eq!(t.mouse_encoding(), MouseEncoding::Default);
    }

    #[test]
    fn multi_param_csi_sets_multiple_modes_at_once() {
        // Realistic multi-mode single CSI: xterm docs advertise this form
        // even though Ink sends one mode per CSI in practice.
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?1000;1006h");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::Normal);
        assert_eq!(t.mouse_encoding(), MouseEncoding::Sgr);
    }

    // ---------- OSC / BEL ----------

    #[test]
    fn osc_0_sets_the_window_title() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b]0;my title\x07");
        assert_eq!(t.title(), Some("my title"));
    }

    #[test]
    fn osc_2_also_sets_the_window_title() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b]2;another\x07");
        assert_eq!(t.title(), Some("another"));
    }

    #[test]
    fn take_title_update_returns_new_title_once() {
        let mut t = Terminal::new(4, 1);
        assert_eq!(t.take_title_update(), None);
        t.feed(b"\x1b]0;first\x07");
        assert_eq!(t.take_title_update().as_deref(), Some("first"));
        assert_eq!(t.take_title_update(), None);
        // Emitting the exact same title string triggers an update again
        t.feed(b"\x1b]0;first\x07");
        assert_eq!(t.take_title_update().as_deref(), Some("first"));
        assert_eq!(t.take_title_update(), None);
    }

    #[test]
    fn unrelated_osc_does_not_touch_the_title() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b]52;c;SGVsbG8=\x07");
        assert!(t.title().is_none());
    }

    #[test]
    fn later_osc_replaces_the_title() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b]0;first\x07");
        t.feed(b"\x1b]0;second\x07");
        assert_eq!(t.title(), Some("second"));
    }

    #[test]
    fn bel_increments_the_take_bell_events_counter() {
        let mut t = Terminal::new(4, 1);
        assert_eq!(t.take_bell_events(), 0);
        t.feed(b"\x07\x07\x07");
        assert_eq!(t.take_bell_events(), 3);
        assert_eq!(t.take_bell_events(), 0);
    }

    #[test]
    fn private_mode_does_not_move_the_cursor() {
        let mut t = Terminal::new(5, 3);
        t.set_cursor(Cursor { col: 2, row: 1 });
        t.feed(b"\x1b[?25h");
        assert_eq!(t.cursor(), Cursor { col: 2, row: 1 });
    }

    #[test]
    fn cwd_is_none_before_shell_emits_osc_7() {
        let t = Terminal::new(80, 24);
        assert_eq!(t.cwd(), None);
    }

    #[test]
    fn osc_7_bel_terminated_sets_cwd() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;file://host/home/yoichiro\x07");
        assert_eq!(t.cwd(), Some("/home/yoichiro"));
    }

    #[test]
    fn osc_7_st_terminated_sets_cwd() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;file://host/home/yoichiro\x1b\\");
        assert_eq!(t.cwd(), Some("/home/yoichiro"));
    }

    #[test]
    fn osc_7_strips_windows_style_host_prefix() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;file://DANDYC:\\Users\\yoichiro\x1b\\");
        assert_eq!(t.cwd(), Some("C:\\Users\\yoichiro"));
    }

    #[test]
    fn osc_7_percent_decodes_payload() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;file://host/home/yo%20ichiro\x07");
        assert_eq!(t.cwd(), Some("/home/yo ichiro"));
    }

    #[test]
    fn osc_7_without_file_scheme_is_ignored() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;not-a-url\x07");
        assert_eq!(t.cwd(), None);
    }

    #[test]
    fn osc_7_empty_payload_is_ignored() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;\x07");
        assert_eq!(t.cwd(), None);
    }

    #[test]
    fn later_osc_7_replaces_the_cwd() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;file://host/first\x07");
        t.feed(b"\x1b]7;file://host/second\x07");
        assert_eq!(t.cwd(), Some("/second"));
    }

    #[test]
    fn malformed_osc_7_after_valid_preserves_prior_cwd() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;file://host/home/yoichiro\x07");
        assert_eq!(t.cwd(), Some("/home/yoichiro"));
        // Malformed follow-up (no file:// scheme) must not clobber the valid cwd.
        t.feed(b"\x1b]7;not-a-url\x07");
        assert_eq!(t.cwd(), Some("/home/yoichiro"));
        // Empty payload also non-destructive.
        t.feed(b"\x1b]7;\x07");
        assert_eq!(t.cwd(), Some("/home/yoichiro"));
    }

    #[test]
    fn osc_7_percent_decodes_multibyte_utf8() {
        let mut t = Terminal::new(80, 24);
        // "/home/やま" — 2 Japanese chars, 6 UTF-8 bytes, encoded as 6 %HH pairs.
        t.feed(b"\x1b]7;file://host/home/%E3%82%84%E3%81%BE\x07");
        assert_eq!(t.cwd(), Some("/home/やま"));
    }

    #[test]
    fn osc_0_does_not_touch_cwd() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]0;my title\x07");
        assert_eq!(t.cwd(), None);
    }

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

    // ---------- Selection auto-invalidation ----------

    #[test]
    fn feed_clears_an_active_selection() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hello");
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(0, 4);
        assert!(t.selection().is_some());
        // Any subsequent shell output wipes the selection.
        t.feed(b"world");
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

    // ---------- ?2026 synchronized output ----------

    #[test]
    fn sync_output_starts_idle() {
        let t = Terminal::new(80, 24);
        assert!(!t.sync_output().is_active_at(Instant::now()));
        assert!(t.sync_output().started_at().is_none());
    }

    #[test]
    fn dec_2026_sets_start_time_and_flag() {
        let mut t = Terminal::new(80, 24);
        let before = Instant::now();
        t.feed(b"\x1b[?2026h");
        let after = Instant::now();
        let start = t.sync_output().started_at().expect("BSU should set start");
        assert!(start >= before && start <= after);
        assert!(t.sync_output().is_active_at(after));
    }

    #[test]
    fn dec_2026_l_clears_sync_state() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?2026h");
        t.feed(b"\x1b[?2026l");
        assert!(t.sync_output().started_at().is_none());
        assert!(!t.sync_output().is_active_at(Instant::now()));
    }

    #[test]
    fn dec_2026_h_when_already_active_keeps_original_start() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?2026h");
        let first = t.sync_output().started_at().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        t.feed(b"\x1b[?2026h");
        let second = t.sync_output().started_at().unwrap();
        assert_eq!(first, second, "nested BSU must not restart the clock");
    }

    #[test]
    fn dec_2026_l_when_idle_is_noop() {
        let mut t = Terminal::new(80, 24);
        // No prior BSU; ESU alone should not panic or set anything.
        t.feed(b"\x1b[?2026l");
        assert!(t.sync_output().started_at().is_none());
    }

    #[test]
    fn sync_output_watchdog_expires_at_deadline() {
        use std::time::Duration;
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?2026h");
        let start = t.sync_output().started_at().unwrap();
        let one_ms_before = start + Duration::from_millis(149);
        let one_ms_after = start + Duration::from_millis(151);
        assert!(
            !t.sync_output()
                .watchdog_expired_at(one_ms_before, Duration::from_millis(150))
        );
        assert!(
            t.sync_output()
                .watchdog_expired_at(one_ms_after, Duration::from_millis(150))
        );
        // is_active_at composes the deadline check
        assert!(t.sync_output().is_active_at(one_ms_before));
        assert!(!t.sync_output().is_active_at(one_ms_after));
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
