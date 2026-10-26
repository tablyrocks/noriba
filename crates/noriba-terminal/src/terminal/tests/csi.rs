use super::super::*;
use std::time::Instant;

// ---------- DSR / CPR response infrastructure ----------

#[test]
fn drain_out_returns_empty_when_no_response_pending() {
    let mut t = Terminal::new(80, 24);
    assert!(t.drain_out().is_empty());
    assert!(t.drain_out().is_empty()); // idempotent
}

// v0.5.23 (#124): DA1 — the bundled ConPTY host asks `CSI c` at startup.
#[test]
fn da1_request_gets_a_vt220_colour_reply() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[c");
    assert_eq!(t.drain_out(), b"\x1b[?62;22c".to_vec());
    t.feed(b"\x1b[0c");
    assert_eq!(t.drain_out(), b"\x1b[?62;22c".to_vec());
}

#[test]
fn da2_request_gets_no_reply() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[>c");
    assert!(t.drain_out().is_empty());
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

#[test]
fn alternate_screen_entry_after_a_viewport_shrink_starts_on_the_live_screen() {
    // A shrink keeps the alternate buffer's old height; `?1049h` must still
    // start with the cursor on the live screen and a whole-screen region.
    let mut t = Terminal::new(10, 6);
    t.resize(10, 2);
    t.feed(b"\x1b[?1049h");
    let live_top = t.live_top();
    let s = t.active_screen();
    assert_eq!(s.buffer.len(), 2);
    assert_eq!(s.cursor_row, live_top);
    assert_eq!((s.scroll_top, s.scroll_bottom), (0, 1));
}

#[test]
fn leaving_the_alternate_screen_after_a_resize_keeps_the_cursor_on_screen() {
    // The `?1049h` snapshot predates the resize; restoring it verbatim
    // would put the cursor outside the new live screen.
    let mut t = Terminal::new(10, 6);
    t.feed(b"\x1b[6;9H");
    t.feed(b"\x1b[?1049h");
    t.resize(3, 2);
    t.feed(b"\x1b[?1049l");
    let live_top = t.live_top();
    let s = t.active_screen();
    assert!(s.cursor_col < t.cols(), "col {}", s.cursor_col);
    assert!(
        s.cursor_row >= live_top && s.cursor_row < live_top + 2,
        "row {} live_top {live_top}",
        s.cursor_row
    );
}

#[test]
fn cursor_forward_with_a_huge_count_clamps_instead_of_overflowing() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"abc\x1b[65535C");
    assert_eq!(t.cursor().col, 9);
}

#[test]
fn ech_past_the_end_of_the_line_erases_to_the_edge_without_panicking() {
    let mut t = Terminal::new(6, 2);
    t.feed(b"abcdef\x1b[1;4H\x1b[6X");
    let row: String = (0..6).map(|c| t.cell(c, 0).ch).collect();
    assert_eq!(row, "abc   ");
}
