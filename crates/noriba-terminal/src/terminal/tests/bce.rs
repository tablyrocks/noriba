//! v0.5.12: erase fills with the current background (BCE, #6).
use super::super::*;

fn bce(bg: Color) -> Cell {
    Cell {
        bg,
        ..Cell::default()
    }
}

fn row_bgs(t: &Terminal, row: u16) -> Vec<Color> {
    (0..t.cols()).map(|c| t.cell(c, row).bg).collect()
}

#[test]
fn el_0_fills_the_rest_of_the_line_with_the_current_bg() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[44mAB\x1b[K");
    for c in 2..10 {
        assert_eq!(t.cell(c, 0), bce(Color::Indexed(4)));
    }
    assert_eq!(t.cell(0, 0).ch, 'A');
}

#[test]
fn el_1_and_el_2_fill_with_the_current_bg() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[1;5H\x1b[42m\x1b[1K");
    for c in 0..=4 {
        assert_eq!(t.cell(c, 0), bce(Color::Indexed(2)));
    }
    assert_eq!(t.cell(5, 0).bg, Color::Default);

    t.feed(b"\x1b[2;1H\x1b[43m\x1b[2K");
    for c in 0..10 {
        assert_eq!(t.cell(c, 1), bce(Color::Indexed(3)));
    }
}

#[test]
fn ed_modes_fill_with_the_current_bg() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[48;2;10;20;30m\x1b[2J");
    for r in 0..3 {
        for c in 0..10 {
            assert_eq!(t.cell(c, r), bce(Color::Rgb(10, 20, 30)));
        }
    }

    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[2;3H\x1b[45m\x1b[J");
    for c in 0..10 {
        assert_eq!(t.cell(c, 0).bg, Color::Default);
        assert_eq!(t.cell(c, 2), bce(Color::Indexed(5)));
    }
    for c in 0..2 {
        assert_eq!(t.cell(c, 1).bg, Color::Default);
    }
    for c in 2..10 {
        assert_eq!(t.cell(c, 1), bce(Color::Indexed(5)));
    }

    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[2;3H\x1b[46m\x1b[1J");
    for c in 0..10 {
        assert_eq!(t.cell(c, 0), bce(Color::Indexed(6)));
    }
    for c in 0..=2 {
        assert_eq!(t.cell(c, 1), bce(Color::Indexed(6)));
    }
    assert_eq!(t.cell(3, 1).bg, Color::Default);
}

#[test]
fn ech_fills_with_the_current_bg() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"AAAAA\x1b[2G\x1b[48;2;1;2;3m\x1b[3X");
    for c in 1..4 {
        assert_eq!(t.cell(c, 0), bce(Color::Rgb(1, 2, 3)));
    }
    assert_eq!(t.cell(0, 0).ch, 'A');
    assert_eq!(t.cell(4, 0).ch, 'A');
}

#[test]
fn erase_with_the_default_bg_is_cell_default() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[44m\x1b[49mAB\x1b[K");
    for c in 2..10 {
        assert_eq!(t.cell(c, 0), Cell::default());
    }
}

#[test]
fn erase_copies_only_the_bg() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[1;3;4;7;31;44m\x1b[2K");
    for c in 0..10 {
        assert_eq!(t.cell(c, 0), bce(Color::Indexed(4)));
    }
}

#[test]
fn conpty_rewritten_diff_line_keeps_its_background() {
    // The shape ConPTY sent on 2026-10-19: trailing coloured spaces replaced by EL.
    let mut t = Terminal::new(130, 3);
    t.feed(b"\x1b[48;2;100;30;30m5 diff line text\x1b[K\x1b[0m");
    assert!(
        row_bgs(&t, 0)
            .iter()
            .all(|bg| *bg == Color::Rgb(100, 30, 30))
    );
}

#[test]
fn erase_on_the_alternate_screen_uses_the_current_bg() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[?1049h\x1b[44m\x1b[2J");
    for r in 0..3 {
        for c in 0..10 {
            assert_eq!(t.cell(c, r), bce(Color::Indexed(4)));
        }
    }
}

#[test]
fn erase_after_decrc_uses_the_restored_bg() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[44m\x1b7\x1b[0m\x1b8\x1b[2K");
    for c in 0..10 {
        assert_eq!(t.cell(c, 0), bce(Color::Indexed(4)));
    }
}

#[test]
fn erase_with_a_256_colour_bg() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[48;5;200m\x1b[2K");
    for c in 0..10 {
        assert_eq!(t.cell(c, 0), bce(Color::Indexed(200)));
    }
}
