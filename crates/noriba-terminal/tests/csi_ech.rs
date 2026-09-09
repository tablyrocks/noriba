//! Integration tests for ECH (CSI Ps X — Erase Character).
//!
//! ECH is the CSI Ink (Claude Code's UI library) uses most heavily for
//! its differential redraw path: after moving the cursor to an absolute
//! position, it emits `\E[<n>X` to blank out the previous glyphs before
//! writing new ones. Without ECH the "old" glyphs stay on screen and
//! the layout appears to double-print — precisely the `/diff` corruption
//! we saw on the branch.

use noriba_terminal::{Cell, Terminal};

fn setup(cols: u16, rows: u16) -> Terminal {
    Terminal::new(cols, rows)
}

fn is_blank(c: &Cell) -> bool {
    c.ch == ' ' && c.text.is_none()
}

#[test]
fn ech_default_erases_one_cell() {
    let mut t = setup(20, 5);
    t.feed(b"AAAAA");
    // Cursor is now at col 5 after 5 prints; move to col 1 (1-based 2 via CHA).
    t.feed(b"\x1b[2G");
    t.feed(b"\x1b[X"); // ECH default (=1)
    let c0 = t.cell(0, 0);
    let c1 = t.cell(1, 0);
    let c2 = t.cell(2, 0);
    assert_eq!(c0.ch, 'A', "col 0 preserved");
    assert!(is_blank(&c1), "col 1 erased: {:?}", c1);
    assert_eq!(c2.ch, 'A', "col 2 preserved");
}

#[test]
fn ech_with_count_erases_multiple_cells() {
    let mut t = setup(20, 5);
    t.feed(b"AAAAA");
    t.feed(b"\x1b[2G"); // cursor at col 1
    t.feed(b"\x1b[3X"); // erase 3 cells (cols 1,2,3)
    assert_eq!(t.cell(0, 0).ch, 'A', "col 0 preserved");
    assert!(is_blank(&t.cell(1, 0)), "col 1 erased");
    assert!(is_blank(&t.cell(2, 0)), "col 2 erased");
    assert!(is_blank(&t.cell(3, 0)), "col 3 erased");
    assert_eq!(t.cell(4, 0).ch, 'A', "col 4 preserved");
}

#[test]
fn ech_param_zero_treated_as_one() {
    let mut t = setup(20, 5);
    t.feed(b"AAAAA");
    t.feed(b"\x1b[2G"); // cursor at col 1
    t.feed(b"\x1b[0X"); // ECH 0 -> treated as 1 (xterm convention)
    assert_eq!(t.cell(0, 0).ch, 'A');
    assert!(is_blank(&t.cell(1, 0)));
    assert_eq!(t.cell(2, 0).ch, 'A');
}

#[test]
fn ech_clamps_to_end_of_line() {
    let mut t = setup(20, 5);
    t.feed(b"AAAAAAAAAAAAAAAAAAAA"); // fill 20 cells
    t.feed(b"\x1b[11G"); // cursor at col 10
    t.feed(b"\x1b[999X"); // ECH huge count -> clamp to EOL (cols 10..20)
    for c in 0..10 {
        assert_eq!(t.cell(c, 0).ch, 'A', "col {} preserved", c);
    }
    for c in 10..20 {
        assert!(is_blank(&t.cell(c, 0)), "col {} erased", c);
    }
}

#[test]
fn ech_does_not_move_cursor() {
    let mut t = setup(20, 5);
    t.feed(b"AAAAA");
    t.feed(b"\x1b[2G"); // cursor at col 1 (0-based)
    let before = t.cursor();
    t.feed(b"\x1b[3X"); // ECH 3
    let after = t.cursor();
    assert_eq!(before.col, after.col, "cursor col unchanged");
    assert_eq!(before.row, after.row, "cursor row unchanged");
}

#[test]
fn ech_works_in_alt_screen() {
    let mut t = setup(20, 5);
    t.feed(b"\x1b[?1049h"); // enter alt screen
    t.feed(b"BBBBB");
    t.feed(b"\x1b[2G"); // cursor at col 1
    t.feed(b"\x1b[2X"); // erase 2
    assert_eq!(t.cell(0, 0).ch, 'B', "alt: col 0 preserved");
    assert!(is_blank(&t.cell(1, 0)), "alt: col 1 erased");
    assert!(is_blank(&t.cell(2, 0)), "alt: col 2 erased");
    assert_eq!(t.cell(3, 0).ch, 'B', "alt: col 3 preserved");
    t.feed(b"\x1b[?1049l"); // leave alt screen
}

#[test]
fn ech_then_write_matches_ink_diff_redraw_pattern() {
    // Simulate Ink's clear-then-write pattern:
    //   CUP row 1 col 1 -> ECH 5 -> write "HI"
    // Expected result: "HI   " (2 new chars + 3 spaces from ECH, not
    // overlaid on top of old "OLDXX").
    let mut t = setup(20, 5);
    t.feed(b"OLDXX"); // old content at cols 0..5
    t.feed(b"\x1b[1;1H"); // CUP row 1 col 1 (0-based (0,0))
    t.feed(b"\x1b[5X"); // erase 5
    t.feed(b"HI"); // overwrite first 2 cells
    assert_eq!(t.cell(0, 0).ch, 'H');
    assert_eq!(t.cell(1, 0).ch, 'I');
    assert!(is_blank(&t.cell(2, 0)), "col 2 stays blank after ECH");
    assert!(is_blank(&t.cell(3, 0)), "col 3 stays blank after ECH");
    assert!(is_blank(&t.cell(4, 0)), "col 4 stays blank after ECH");
}
