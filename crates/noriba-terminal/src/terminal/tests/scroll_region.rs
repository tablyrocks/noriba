//! v0.4.14: DECSTBM scroll regions and the vertical motions that honour them.
use super::super::*;

/// A `cols` × `rows` terminal whose live row `r` reads `r{r}`, cursor on
/// the last row.
fn numbered(cols: u16, rows: u16) -> Terminal {
    let mut t = Terminal::new(cols, rows);
    for r in 0..rows {
        if r > 0 {
            t.feed(b"\r\n");
        }
        t.feed(format!("r{r}").as_bytes());
    }
    t
}

fn row_text(t: &Terminal, row: u16) -> String {
    (0..t.cols())
        .map(|c| t.cell(c, row).ch)
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn screen(t: &Terminal) -> Vec<String> {
    (0..t.viewport_rows()).map(|r| row_text(t, r)).collect()
}

fn region(t: &Terminal) -> (u16, u16) {
    let s = t.active_screen();
    (s.scroll_top, s.scroll_bottom)
}

#[test]
fn default_region_is_the_whole_screen() {
    let t = Terminal::new(10, 5);
    assert_eq!(region(&t), (0, 4));
}

#[test]
fn decstbm_sets_the_region_and_homes_the_cursor() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r");
    assert_eq!(region(&t), (1, 3));
    assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
}

#[test]
fn decstbm_without_params_selects_the_whole_screen() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[r");
    assert_eq!(region(&t), (0, 4));
}

#[test]
fn invalid_decstbm_is_ignored_and_does_not_move_the_cursor() {
    let mut t = numbered(10, 5);
    // Top at or below bottom, also after clamping the bottom to the screen.
    for seq in [&b"\x1b[4;2r"[..], b"\x1b[3;3r", b"\x1b[7;9r"] {
        t.feed(b"\x1b[5;3H");
        t.feed(seq);
        assert_eq!(region(&t), (0, 4), "{seq:?}");
        assert_eq!(t.cursor(), Cursor { col: 2, row: 4 }, "{seq:?}");
    }
}

#[test]
fn decstbm_bottom_past_the_screen_is_clamped_to_the_last_row() {
    // xterm / VTE / alacritty clamp an out-of-range bottom margin.
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[5;3H\x1b[2;9r");
    assert_eq!(region(&t), (1, 4));
    assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
}

#[test]
fn lf_at_region_bottom_scrolls_only_the_region() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[4;1H\n");
    assert_eq!(screen(&t), ["r0", "r2", "r3", "", "r4"]);
    assert_eq!(t.cursor().row, 3);
    assert_eq!(t.scrollback_len(), 0);
}

#[test]
fn partial_region_scrolling_never_feeds_scrollback() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[1;4r\x1b[4;1H");
    for _ in 0..10 {
        t.feed(b"\n");
    }
    assert_eq!(t.scrollback_len(), 0);
    assert_eq!(t.buffer_len(), 5);
    assert_eq!(row_text(&t, 4), "r4");
}

#[test]
fn full_region_lf_still_feeds_scrollback() {
    let mut t = numbered(10, 5);
    t.feed(b"\n");
    assert_eq!(t.scrollback_len(), 1);
    assert_eq!(screen(&t), ["r1", "r2", "r3", "r4", ""]);
}

#[test]
fn lf_below_the_region_moves_down_then_stays_on_the_bottom_row() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;3r\x1b[4;1H\n");
    assert_eq!(t.cursor().row, 4);
    t.feed(b"\n");
    assert_eq!(t.cursor().row, 4);
    assert_eq!(screen(&t), ["r0", "r1", "r2", "r3", "r4"]);
}

#[test]
fn vt_and_ff_act_as_line_feed() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[1;3H\x0b");
    assert_eq!(t.cursor(), Cursor { col: 2, row: 1 });
    t.feed(b"\x0c");
    assert_eq!(t.cursor(), Cursor { col: 2, row: 2 });
}

#[test]
fn ind_moves_down_keeping_the_column_and_scrolls_at_the_bottom_margin() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[4;3H\x1bD");
    assert_eq!(screen(&t), ["r0", "r2", "r3", "", "r4"]);
    assert_eq!(t.cursor(), Cursor { col: 2, row: 3 });
}

#[test]
fn nel_is_carriage_return_plus_index() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[4;3H\x1bE");
    assert_eq!(screen(&t), ["r0", "r2", "r3", "", "r4"]);
    assert_eq!(t.cursor(), Cursor { col: 0, row: 3 });
}

#[test]
fn ri_at_region_top_scrolls_the_region_down() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[2;1H\x1bM");
    assert_eq!(screen(&t), ["r0", "", "r1", "r2", "r4"]);
    assert_eq!(t.cursor().row, 1);
}

#[test]
fn ri_on_the_top_row_outside_the_region_stays() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[1;1H\x1bM");
    assert_eq!(screen(&t), ["r0", "r1", "r2", "r3", "r4"]);
    assert_eq!(t.cursor().row, 0);
}

#[test]
fn ri_at_the_top_of_a_full_region_inserts_a_blank_top_row() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[1;1H\x1bM");
    assert_eq!(screen(&t), ["", "r0", "r1", "r2", "r3"]);
    assert_eq!(t.buffer_len(), 5);
}

#[test]
fn ri_inside_the_region_just_moves_up() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[4;1H\x1bM");
    assert_eq!(t.cursor().row, 2);
    assert_eq!(screen(&t), ["r0", "r1", "r2", "r3", "r4"]);
}

#[test]
fn region_scroll_cuts_the_wrap_chain_at_the_new_top_row() {
    let mut t = Terminal::new(4, 5);
    // Region rows 1..=3; "abcdef" wraps from row 1 onto row 2.
    t.feed(b"\x1b[2;4r\x1b[2;1Habcdef");
    assert!(t.row_wrapped(2));
    t.feed(b"\x1b[4;1H\n");
    assert_eq!(row_text(&t, 1), "ef");
    assert!(!t.row_wrapped(1));
}

#[test]
fn resize_resets_the_scroll_region() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r");
    t.resize(10, 6);
    assert_eq!(region(&t), (0, 5));
    t.feed(b"\x1b[2;4r");
    t.resize(12, 6);
    assert_eq!(region(&t), (0, 5));
}

#[test]
fn each_screen_keeps_its_own_region() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[?1049h");
    assert_eq!(region(&t), (0, 4));
    t.feed(b"\x1b[3;5r\x1b[?1049l");
    assert_eq!(region(&t), (1, 3));
    t.feed(b"\x1b[?1049h");
    // Entering the alternate screen again starts from a clean region.
    assert_eq!(region(&t), (0, 4));
}

#[test]
fn selection_inside_the_region_moves_with_its_text() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r");
    t.begin_selection(2, 0, SelectionMode::Character);
    t.update_selection(3, 1);
    assert_eq!(t.selected_text().as_deref(), Some("r2\nr3"));
    t.feed(b"\x1b[4;1H\n");
    assert_eq!(t.selected_text().as_deref(), Some("r2\nr3"));
}

#[test]
fn selection_pushed_out_of_the_region_is_dropped() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r");
    t.begin_selection(1, 0, SelectionMode::Character);
    t.update_selection(1, 1);
    t.feed(b"\x1b[4;1H\n");
    assert!(t.selection().is_none());
}

#[test]
fn selection_straddling_the_region_is_dropped() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(2, 1);
    t.feed(b"\x1b[4;1H\n");
    assert!(t.selection().is_none());
}

#[test]
fn selection_outside_the_region_is_untouched() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r");
    t.begin_selection(4, 0, SelectionMode::Character);
    t.update_selection(4, 1);
    t.feed(b"\x1b[4;1H\n");
    assert_eq!(t.selected_text().as_deref(), Some("r4"));
}

#[test]
fn rotate_selection_covering_the_whole_range_and_beyond_is_dropped() {
    let mut t = numbered(10, 5);
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(4, 1);
    let live_top = t.live_top();
    t.rotate_selection(live_top + 1..=live_top + 3, -1);
    assert!(t.selection().is_none());
}

#[test]
fn partial_region_scroll_while_browsing_scrollback_keeps_the_view() {
    let mut t = Terminal::new(10, 3);
    for i in 0..10 {
        t.feed(format!("h{i}\r\n").as_bytes());
    }
    // Scroll far enough that only scrollback rows are on screen.
    t.scroll_by(3);
    let before: Vec<String> = (0..3)
        .map(|r| {
            t.visible_row(r)
                .unwrap()
                .cells
                .iter()
                .map(|c| c.ch)
                .collect::<String>()
        })
        .collect();
    t.feed(b"\x1b[1;2r\x1b[2;1H\n");
    let after: Vec<String> = (0..3)
        .map(|r| {
            t.visible_row(r)
                .unwrap()
                .cells
                .iter()
                .map(|c| c.ch)
                .collect::<String>()
        })
        .collect();
    assert_eq!(before, after);
    assert!(!t.is_live());
}

// ---------- SU / SD ----------

#[test]
fn su_scrolls_the_region_up_regardless_of_the_cursor() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[1;1H\x1b[2S");
    assert_eq!(screen(&t), ["r0", "r3", "", "", "r4"]);
    assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
}

#[test]
fn sd_scrolls_the_region_down() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[T");
    assert_eq!(screen(&t), ["r0", "", "r1", "r2", "r4"]);
}

#[test]
fn su_on_a_full_region_feeds_scrollback_and_keeps_the_cursor_on_screen() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[3;2H\x1b[2S");
    assert_eq!(screen(&t), ["r2", "r3", "r4", "", ""]);
    assert_eq!(t.scrollback_len(), 2);
    assert_eq!(t.cursor(), Cursor { col: 1, row: 2 });
}

#[test]
fn su_and_sd_counts_are_clamped_to_the_region() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[65535S");
    assert_eq!(screen(&t), ["r0", "", "", "", "r4"]);
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[65535T");
    assert_eq!(screen(&t), ["r0", "", "", "", "r4"]);
}

#[test]
fn sd_with_several_params_is_ignored() {
    // `CSI Ps;Ps;Ps;Ps;Ps T` is xterm's old highlight-mouse-tracking start.
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[1;2;3;4;5T");
    assert_eq!(screen(&t), ["r0", "r1", "r2", "r3", "r4"]);
}

#[test]
fn sd_with_intermediate_is_ignored() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[>0T");
    assert_eq!(screen(&t), ["r0", "r1", "r2", "r3", "r4"]);
}

// ---------- margin-aware vertical motion ----------

#[test]
fn cuu_inside_the_region_stops_at_the_top_margin() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[3;1H\x1b[9A");
    assert_eq!(t.cursor().row, 1);
}

#[test]
fn cuu_above_the_region_stops_at_the_screen_top() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[3;4r\x1b[2;1H\x1b[9A");
    assert_eq!(t.cursor().row, 0);
}

#[test]
fn cud_inside_the_region_stops_at_the_bottom_margin() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[2;1H\x1b[9B");
    assert_eq!(t.cursor().row, 3);
}

#[test]
fn cud_below_the_region_stops_at_the_screen_bottom() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[1;2r\x1b[4;1H\x1b[9B");
    assert_eq!(t.cursor().row, 4);
}

#[test]
fn cnl_and_cpl_honour_the_margins() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[2;5H\x1b[9E");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 3 });
    t.feed(b"\x1b[1;5H\x1b[3;5H\x1b[9F");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 1 });
}

// ---------- DECOM ----------

#[test]
fn decom_makes_cup_relative_to_the_region_and_clamps_to_it() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[?6h\x1b[1;1H");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 1 });
    t.feed(b"\x1b[9;1H");
    assert_eq!(t.cursor().row, 3);
}

#[test]
fn setting_decom_homes_to_the_region_top() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[5;5H\x1b[?6h");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 1 });
}

#[test]
fn resetting_decom_homes_to_the_screen_top() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[?6h\x1b[3;3H\x1b[?6l");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
}

#[test]
fn decom_cpr_reports_region_relative_rows() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[?6h\x1b[2;3H\x1b[6n");
    assert_eq!(t.drain_out(), b"\x1b[2;3R".to_vec());
}

#[test]
fn decom_vpa_is_relative_to_the_region() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[2;4r\x1b[?6h\x1b[2d");
    assert_eq!(t.cursor().row, 2);
}

#[test]
fn decstbm_under_decom_homes_to_the_region_top() {
    let mut t = numbered(10, 5);
    t.feed(b"\x1b[?6h\x1b[2;4r");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 1 });
}

/// 6x6 terminal: row 1 holds `aaaaaa` wrapping into `bb` on row 2, and the
/// scroll region is rows 0..=1, so row 2 sits just below the bottom margin.
fn wrapped_below_the_region() -> Terminal {
    let mut t = Terminal::new(6, 6);
    t.feed(b"\x1b[2;1Haaaaaabb\x1b[1;2r");
    let live_top = t.active_screen().viewport_top;
    assert!(t.active_screen().buffer[live_top + 2].wrapped);
    t
}

#[test]
fn region_ops_clear_the_wrap_flag_of_the_row_below_the_bottom_margin() {
    let cases: [(&str, &[u8]); 5] = [
        ("LF at bottom margin", b"\x1b[2;1H\n"),
        ("SU", b"\x1b[S"),
        ("SD", b"\x1b[T"),
        ("IL", b"\x1b[1;1H\x1b[L"),
        ("DL", b"\x1b[1;1H\x1b[M"),
    ];
    let stale: Vec<&str> = cases
        .iter()
        .filter(|(_, seq)| {
            let mut t = wrapped_below_the_region();
            t.feed(seq);
            let live_top = t.active_screen().viewport_top;
            t.active_screen().buffer[live_top + 2].wrapped
        })
        .map(|(name, _)| *name)
        .collect();
    assert!(
        stale.is_empty(),
        "row 2 still marked as a continuation of the region's bottom row after: {stale:?}"
    );
}

#[test]
fn reflow_after_a_region_scroll_does_not_join_the_row_below_the_margin() {
    let mut t = wrapped_below_the_region();
    t.feed(b"\x1b[2;1H\nZZ");
    t.resize(12, 6);
    assert_eq!(row_text(&t, 1), "ZZ");
    assert_eq!(row_text(&t, 2), "bb");
}
