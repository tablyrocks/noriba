//! #5: RIS (`ESC c`) returns the terminal to its initial state.
use super::super::*;

const RIS: &[u8] = b"\x1bc";

fn row_text(t: &Terminal, row: u16) -> String {
    (0..t.cols()).map(|c| t.cell(c, row).ch).collect()
}

#[test]
fn ris_returns_every_mode_to_its_default() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[?7l\x1b[?6h\x1b[?1h\x1b[?25l\x1b[?2004h\x1b[?1004h");
    t.feed(b"\x1b[?1002h\x1b[?1006h\x1b[?2026h");
    t.feed(b"\x1b[1;3;4;7;31;44m\x1b(0\x1b)0\x0e");
    // Steady bar: differs from the default on both the shape and the blink flag.
    t.feed(b"\x1b[6 q");
    t.feed(RIS);
    // Compare with a fresh terminal, so a default changed in `with_defaults`
    // but not in `reset_to_initial_state` (or the reverse) is caught.
    let fresh = Terminal::new(10, 5);
    assert_eq!(t.cursor_visible(), fresh.cursor_visible());
    assert_eq!(t.cursor_key_app_mode(), fresh.cursor_key_app_mode());
    assert_eq!(t.bracketed_paste_active(), fresh.bracketed_paste_active());
    assert_eq!(t.focus_reporting(), fresh.focus_reporting());
    assert_eq!(t.cursor_style(), fresh.cursor_style());
    assert_eq!(t.cursor_blinking(), fresh.cursor_blinking());
    assert_eq!(t.mouse_tracking(), fresh.mouse_tracking());
    assert_eq!(t.mouse_encoding(), fresh.mouse_encoding());
    assert_eq!(
        t.sync_output().started_at(),
        fresh.sync_output().started_at()
    );
    // Fields without an accessor.
    assert_eq!(t.autowrap, fresh.autowrap);
    assert_eq!(t.origin_mode, fresh.origin_mode);
    assert_eq!(t.current_attrs, fresh.current_attrs);
    assert_eq!(t.current_fg, fresh.current_fg);
    assert_eq!(t.current_bg, fresh.current_bg);
    assert_eq!(t.charsets, fresh.charsets);
    assert_eq!(t.gl, fresh.gl);
    // DECAWM is back on: the eleventh glyph wraps to the next row.
    t.feed(b"0123456789X");
    assert_eq!(t.cell(0, 1).ch, 'X');
    // DECOM is back off: CUP 1;1 inside a 2..4 region lands on the screen's
    // top row, not on the region's top margin.
    t.feed(b"\x1b[2;4r\x1b[1;1H");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
}

#[test]
fn text_after_ris_starts_at_home_with_a_default_pen() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[1;3;4;7;31;44m\x1b]8;;https://a.example/\x1b\\\x1b[3;5Hold");
    t.feed(RIS);
    t.feed(b"N");
    let c = t.cell(0, 0);
    assert_eq!(c.ch, 'N');
    assert_eq!(c.attrs, Attributes::default());
    assert_eq!(c.fg, Color::Default);
    assert_eq!(c.bg, Color::Default);
    assert!(c.link.is_none());
    assert_eq!(row_text(&t, 2).trim(), "");
    assert_eq!(t.cursor(), Cursor { col: 1, row: 0 });
}

#[test]
fn ris_returns_both_charsets_and_gl_to_ascii() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b(0\x1b)0\x0e");
    t.feed(RIS);
    t.feed(b"q\x0eq");
    assert_eq!(t.cell(0, 0).ch, 'q');
    assert_eq!(t.cell(1, 0).ch, 'q');
}

#[test]
fn ris_returns_gl_to_g0() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b(0\x1b)0\x0e");
    t.feed(RIS);
    // G1 is DEC graphics again, but GL must be G0 (ASCII): had GL stayed on
    // G1 this would print the line-drawing glyph instead of `q`.
    t.feed(b"\x1b)0q");
    assert_eq!(t.cell(0, 0).ch, 'q');
}

#[test]
fn ris_on_the_alternate_screen_returns_to_a_blank_primary() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"primary\x1b[?1049halt");
    t.feed(RIS);
    assert_eq!(t.active(), ActiveScreen::Primary);
    for row in 0..3 {
        assert_eq!(row_text(&t, row).trim(), "", "row {row}");
    }
    assert!(
        t.alternate
            .buffer
            .iter()
            .all(|r| r.cells.iter().all(|c| c.ch == ' '))
    );
    assert!(t.alternate.saved_cursor.is_none());
    // Black-box sanity only (leaving while already on the primary screen
    // returns early); the saved slot is proven by the direct assert above.
    t.feed(b"ab\x1b[?1049l");
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn ris_drops_the_scrollback_and_it_grows_again_afterwards() {
    let mut t = Terminal::new(10, 3);
    for i in 0..10 {
        t.feed(format!("line{i}\r\n").as_bytes());
    }
    assert!(t.scrollback_len() > 0);
    t.feed(RIS);
    assert_eq!(t.scrollback_len(), 0);
    t.scroll_by(5);
    assert!(t.is_live());
    assert_eq!(t.viewport_top(), 0);
    for i in 0..10 {
        t.feed(format!("more{i}\r\n").as_bytes());
    }
    assert!(t.scrollback_len() > 0);
}

#[test]
fn ris_while_browsing_history_snaps_back_to_live() {
    let mut t = Terminal::new(10, 3);
    for i in 0..10 {
        t.feed(format!("line{i}\r\n").as_bytes());
    }
    t.scroll_by(4);
    assert!(!t.is_live());
    t.feed(RIS);
    assert!(t.is_live());
    assert_eq!(t.viewport_cursor(), Some((0, 0)));
}

#[test]
fn ris_drops_the_selection() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 3);
    assert!(t.selection().is_some());
    t.feed(RIS);
    assert!(t.selection().is_none());
}

#[test]
fn ris_returns_the_scroll_region_to_the_whole_screen() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[1;2r");
    t.feed(RIS);
    // A whole-screen region scrolls into scrollback; a partial one never does.
    t.feed(b"a\r\nb\r\nc\r\nd");
    assert_eq!(t.scrollback_len(), 1);
}

#[test]
fn ris_empties_the_decsc_slot() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[1;31m\x1b[3;5H\x1b7");
    t.feed(RIS);
    t.feed(b"\x1b[2;2H\x1b8X");
    let c = t.cell(0, 0);
    assert_eq!(c.ch, 'X');
    assert!(!c.attrs.bold);
    assert_eq!(c.fg, Color::Default);
}

#[test]
fn ris_keeps_the_shell_context_and_everything_queued_for_the_gui() {
    let mut t = Terminal::new(20, 3);
    t.feed(b"\x1b]0;my title\x07");
    t.feed(b"\x1b]7;file://host/home/yoichiro\x07");
    t.feed(b"\x1b]133;P;home=/home/yoichiro\x07");
    t.feed(b"\x1b]133;A\x07");
    t.feed(b"\x1b]9;Agent turn complete\x07");
    t.feed(b"\x1b]7501;state=working\x07");
    t.feed(b"\x07");
    t.feed(RIS);
    assert_eq!(t.title(), Some("my title"));
    assert_eq!(t.take_title_update().as_deref(), Some("my title"));
    assert_eq!(t.cwd(), Some("/home/yoichiro"));
    assert_eq!(t.home(), Some("/home/yoichiro"));
    assert!(!t.take_shell_events().is_empty());
    assert_eq!(t.take_notifications().len(), 1);
    assert_eq!(t.take_program_status_events().len(), 1);
    assert_eq!(t.take_bell_events(), 1);
}

#[test]
fn ris_keeps_replies_queued_before_it_and_adds_none() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[6n\x1bc");
    assert_eq!(t.drain_out(), b"\x1b[1;1R".to_vec());
    t.feed(RIS);
    assert!(t.drain_out().is_empty());
}

#[test]
fn ris_keeps_the_size() {
    let mut t = Terminal::new(10, 3);
    t.resize(17, 6);
    t.feed(RIS);
    assert_eq!(t.dims(), (17, 6));
    assert_eq!(t.live_rows().count(), 6);
    assert!(t.live_rows().all(|r| r.cells.len() == 17));
    assert_eq!(t.alternate.buffer.len(), 6);
    assert!(t.alternate.buffer.iter().all(|r| r.cells.len() == 17));
    t.feed(b"\x1b[?1049h\x1b[6;17HZ");
    assert_eq!(t.cell(16, 5).ch, 'Z');
}

#[test]
fn ris_returns_the_cursor_shape_to_the_configured_default() {
    let defaults = TerminalDefaults {
        cursor_style: CursorStyle::Bar,
        cursor_blinking: false,
        ..TerminalDefaults::default()
    };
    let mut t = Terminal::with_defaults(10, 3, defaults);
    t.feed(b"\x1b[1 q");
    assert_eq!(
        (t.cursor_style(), t.cursor_blinking()),
        (CursorStyle::Block, true)
    );
    t.feed(RIS);
    assert_eq!(
        (t.cursor_style(), t.cursor_blinking()),
        (CursorStyle::Bar, false)
    );
}

#[test]
fn ris_follows_a_cursor_setting_changed_after_start() {
    let mut t = Terminal::new(10, 3);
    t.set_cursor_style(CursorStyle::Underscore);
    t.set_cursor_blinking(false);
    t.feed(b"\x1b[5 q");
    assert_eq!(
        (t.cursor_style(), t.cursor_blinking()),
        (CursorStyle::Bar, true)
    );
    t.feed(RIS);
    assert_eq!(
        (t.cursor_style(), t.cursor_blinking()),
        (CursorStyle::Underscore, false)
    );
}

#[test]
fn ris_split_across_feeds_still_resets() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[?1000hold\x1b");
    t.feed(b"c");
    assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
    assert_eq!(row_text(&t, 0).trim(), "");
}

#[test]
fn esc_with_an_intermediate_and_final_c_is_not_ris() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"ab\x1b(cX");
    assert_eq!(row_text(&t, 0).trim(), "abX");
}

#[test]
fn ris_alone_is_a_content_change() {
    let mut t = Terminal::new(10, 3);
    t.take_fed_change();
    t.feed(RIS);
    assert_eq!(t.take_fed_change(), FedChange::Content);
}

#[test]
fn ris_keeps_the_app_version_reported_by_xtversion() {
    let defaults = TerminalDefaults {
        app_version: Some("9.8.7"),
        ..TerminalDefaults::default()
    };
    let mut t = Terminal::with_defaults(10, 3, defaults);
    t.feed(RIS);
    t.feed(b"\x1b[>0q");
    assert_eq!(t.drain_out(), b"\x1bP>|noriba 9.8.7\x1b\\".to_vec());
}
