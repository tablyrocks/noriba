//! v0.4.14: DECSC / DECRC and their SCO aliases.
use super::super::*;

#[test]
fn esc7_esc8_restore_the_position() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[3;5H\x1b7\x1b[1;1H\x1b8");
    assert_eq!(t.cursor(), Cursor { col: 4, row: 2 });
}

#[test]
fn csi_s_u_restore_the_position() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[3;5H\x1b[s\x1b[1;1H\x1b[u");
    assert_eq!(t.cursor(), Cursor { col: 4, row: 2 });
}

#[test]
fn decrc_restores_sgr() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[1;31m\x1b7\x1b[0m\x1b8X");
    let c = t.cell(0, 0);
    assert_eq!(c.ch, 'X');
    assert!(c.attrs.bold);
    assert_eq!(c.fg, Color::Indexed(1));
}

#[test]
fn decrc_restores_the_charset() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b(0\x1b7\x1b(B\x1b8q");
    assert_eq!(t.cell(0, 0).ch, '─');
}

#[test]
fn decrc_without_a_save_homes_and_resets_sgr() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[3;3H\x1b[1m\x1b8X");
    let c = t.cell(0, 0);
    assert_eq!(c.ch, 'X');
    assert!(!c.attrs.bold);
}

#[test]
fn decrc_restores_origin_mode() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[2;4r\x1b[?6h\x1b7\x1b[?6l\x1b8\x1b[1;1H");
    assert_eq!(t.cursor().row, 1);
}

#[test]
fn decrc_restores_a_pending_wrap() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"0123456789\x1b7\x1b[2;1H\x1b8X");
    assert_eq!(t.cell(9, 0).ch, '9');
    assert_eq!(t.cell(0, 1).ch, 'X');
}

#[test]
fn decsc_position_survives_scrollback_eviction() {
    let mut t = Terminal::with_defaults(
        10,
        3,
        TerminalDefaults {
            scrollback_lines: 2,
            ..TerminalDefaults::default()
        },
    );
    t.feed(b"\x1b[2;4H\x1b7");
    for _ in 0..10 {
        t.feed(b"\x1b[3;1H\r\n");
    }
    t.feed(b"\x1b8");
    assert_eq!(t.cursor(), Cursor { col: 3, row: 1 });
}

#[test]
fn decrc_clamps_after_a_resize() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[5;10H\x1b7");
    t.resize(5, 2);
    t.feed(b"\x1b8");
    assert_eq!(t.cursor(), Cursor { col: 4, row: 1 });
}

#[test]
fn each_screen_has_its_own_decsc_slot() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[2;2H\x1b7\x1b[4;4H\x1b[?1049h\x1b[3;3H\x1b7\x1b[?1049l\x1b8");
    assert_eq!(t.cursor(), Cursor { col: 1, row: 1 });
}

#[test]
fn csi_u_with_intermediate_is_not_restore() {
    // Kitty keyboard protocol: `CSI < u` pops flags, `CSI > 1 u` pushes.
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[2;2H\x1b7\x1b[3;3H\x1b[<u\x1b[>1u\x1b[=1;1u");
    assert_eq!(t.cursor(), Cursor { col: 2, row: 2 });
}

#[test]
fn csi_u_with_params_is_ignored() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[2;2H\x1b7\x1b[3;3H\x1b[1u");
    assert_eq!(t.cursor(), Cursor { col: 2, row: 2 });
}
