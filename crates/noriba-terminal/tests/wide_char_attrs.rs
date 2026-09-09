use noriba_terminal::{Color, Terminal};

#[test]
fn wide_char_continuation_cell_inherits_background_color() {
    let mut t = Terminal::new(20, 5);
    // SGR 41 = red background, then print full-width "あ" (width==2)
    t.feed(b"\x1b[41m");
    t.feed("あ".as_bytes());
    let leader = t.cell(0, 0); // col 0, row 0
    let continuation = t.cell(1, 0); // col 1, row 0
    assert_eq!(leader.bg, Color::Indexed(1), "leader bg");
    assert_eq!(continuation.bg, Color::Indexed(1), "continuation bg");
}

#[test]
fn wide_char_continuation_cell_inherits_foreground_and_attrs() {
    let mut t = Terminal::new(20, 5);
    // SGR 1 (bold) + 34 (blue fg) + 41 (red bg)
    t.feed(b"\x1b[1;34;41m");
    t.feed("漢".as_bytes());
    let leader = t.cell(0, 0);
    let cont = t.cell(1, 0);
    assert_eq!(leader.fg, Color::Indexed(4));
    assert_eq!(cont.fg, Color::Indexed(4), "continuation fg");
    assert_eq!(cont.bg, Color::Indexed(1), "continuation bg");
    assert!(cont.attrs.bold, "continuation bold");
}

#[test]
fn wide_char_continuation_cell_char_is_space() {
    let mut t = Terminal::new(20, 5);
    t.feed(b"\x1b[41m");
    t.feed("あ".as_bytes());
    let cont = t.cell(1, 0);
    assert_eq!(cont.ch, ' ');
    assert!(cont.text.is_none());
}

#[test]
fn cluster_wide_char_continuation_also_inherits_bg() {
    // Multi-scalar emoji cluster (e.g. "❤️" = U+2764 + VS16) is width==2.
    let mut t = Terminal::new(20, 5);
    t.feed(b"\x1b[42m"); // green bg
    t.feed("\u{2764}\u{FE0F}".as_bytes());
    let leader = t.cell(0, 0);
    let cont = t.cell(1, 0);
    assert_eq!(leader.bg, Color::Indexed(2));
    assert_eq!(cont.bg, Color::Indexed(2), "cluster continuation bg");
}

#[test]
fn ascii_after_wide_char_bg_isolated() {
    // Regression: ensure "wide bg fill" doesn't spill onto the next
    // real cell. After 「あ」 at col 0-1, an ASCII at col 2 must
    // carry the current SGR bg (which is the same red), but the
    // *cell right after that*, if under default bg, must stay default.
    let mut t = Terminal::new(20, 5);
    t.feed(b"\x1b[41m");
    t.feed("あA".as_bytes());
    t.feed(b"\x1b[0m"); // reset
    t.feed(b"B");
    assert_eq!(t.cell(0, 0).bg, Color::Indexed(1));
    assert_eq!(t.cell(1, 0).bg, Color::Indexed(1));
    assert_eq!(t.cell(2, 0).bg, Color::Indexed(1)); // 'A'
    assert_eq!(t.cell(3, 0).bg, Color::Default); // 'B'
}
