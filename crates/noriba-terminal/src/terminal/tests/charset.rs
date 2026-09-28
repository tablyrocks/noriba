//! ESC intermediate sequences (SCS) and the DEC Special Graphics charset.
use super::super::*;

/// Text of live-viewport row `row`, trailing blanks trimmed.
fn row_text(t: &Terminal, row: u16) -> String {
    let s: String = (0..t.cols()).map(|c| t.cell(c, row).ch).collect();
    s.trim_end().to_string()
}

#[test]
fn scs_designate_g0_ascii_prints_nothing() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b(Bx");
    assert_eq!(row_text(&t, 0), "x");
    assert_eq!(t.cursor(), Cursor { col: 1, row: 0 });
}

#[test]
fn sgr0_terminfo_sequence_leaves_no_stray_b() {
    // xterm-256color `sgr0` is `\E(B\E[m`; repeated resets must not print.
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b(B\x1b[m\x1b(B\x1b[mX");
    assert_eq!(row_text(&t, 0), "X");
}

#[test]
fn dec_special_graphics_in_g0_draws_box_corners() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b(0lqk\x1b(B");
    assert_eq!(row_text(&t, 0), "┌─┐");
    t.feed(b"q");
    assert_eq!(row_text(&t, 0), "┌─┐q");
}

#[test]
fn shift_out_and_shift_in_switch_between_g1_and_g0() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b)0\x0eq\x0fq");
    assert_eq!(row_text(&t, 0), "─q");
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn unknown_scs_final_falls_back_to_ascii_and_prints_nothing() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b(0\x1b(Z A");
    assert_eq!(row_text(&t, 0), " A");
    t.feed(b"q");
    assert_eq!(row_text(&t, 0), " Aq");
}

#[test]
fn decaln_and_other_unimplemented_esc_sequences_print_nothing() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b#8");
    assert_eq!(row_text(&t, 0), "");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
    t.feed(b"a\x1b7b\x1b8c\x1b=d\x1b>e\x1b%Gf\x1b*0g");
    assert_eq!(row_text(&t, 0), "abcdefg");
}

#[test]
fn esc_restarts_an_unfinished_escape_sequence() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b(\x1b(Bx");
    assert_eq!(row_text(&t, 0), "x");
}

#[test]
fn can_and_sub_abort_an_escape_sequence() {
    let mut t = Terminal::new(10, 3);
    // CAN aborts, so the following `0` is ordinary text and the charset
    // stays ASCII.
    t.feed(b"\x1b(\x180q\x1b\x1aq");
    assert_eq!(row_text(&t, 0), "0qq");
}

#[test]
fn dec_special_graphics_maps_full_xterm_table() {
    let mut t = Terminal::new(40, 3);
    t.feed(b"\x1b(0_`abcdefghijklmnopqrstuvwxyz{|}~");
    assert_eq!(row_text(&t, 0), " ◆▒␉␌␍␊°±␤␋┘┐┌└┼⎺⎻─⎼⎽├┤┴┬│≤≥π≠£·");
}

#[test]
fn dec_special_graphics_leaves_bytes_below_0x5f_and_utf8_untouched() {
    let mut t = Terminal::new(20, 3);
    t.feed("\x1b(0AZ09 あq".as_bytes());
    assert_eq!(row_text(&t, 0), "AZ09 あ ─");
}

#[test]
fn dec_special_graphics_keeps_current_sgr() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[31m\x1b(0q");
    let c = t.cell(0, 0);
    assert_eq!(c.ch, '─');
    assert_eq!(c.fg, Color::Indexed(1));
}

#[test]
fn csi_only_stream_is_unchanged() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[1;31mab\x1b[0mc\x1b[2;1Hd\x1b[K");
    assert_eq!(row_text(&t, 0), "abc");
    assert_eq!(row_text(&t, 1), "d");
    assert_eq!(t.cell(0, 0).fg, Color::Indexed(1));
    assert_eq!(t.cell(2, 0).fg, Color::Default);
    assert_eq!(t.cursor(), Cursor { col: 1, row: 1 });
}
