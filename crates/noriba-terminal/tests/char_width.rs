//! Tests for character and cluster cell width determination,
//! specifically verifying that enclosed characters and CJK symbols
//! are treated as wide (2 cells) while box drawing characters remain 1 cell.

use noriba_terminal::{Terminal, char_cell_width};

#[test]
fn test_enclosed_alphanumerics_are_wide() {
    // Circled numbers 1..=20 (U+2460..=U+2473)
    assert_eq!(char_cell_width('①'), 2);
    assert_eq!(char_cell_width('②'), 2);
    assert_eq!(char_cell_width('③'), 2);
    assert_eq!(char_cell_width('⑳'), 2);

    // Parenthesized numbers 1..=20 (U+2474..=U+2487)
    assert_eq!(char_cell_width('⑴'), 2);
    assert_eq!(char_cell_width('⒇'), 2);

    // Numbers with period 1..=20 (U+2488..=U+249B)
    assert_eq!(char_cell_width('⒈'), 2);
    assert_eq!(char_cell_width('⒛'), 2);

    // Parenthesized Latin letters (U+249C..=U+24B5)
    assert_eq!(char_cell_width('⒜'), 2);
    assert_eq!(char_cell_width('⒵'), 2);

    // Circled Latin letters (U+24B6..=U+24E9)
    assert_eq!(char_cell_width('Ⓐ'), 2);
    assert_eq!(char_cell_width('Ⓩ'), 2);
    assert_eq!(char_cell_width('ⓐ'), 2);
    assert_eq!(char_cell_width('ⓩ'), 2);

    // Circled zero and 11..=20 (U+24EA..=U+24F4)
    assert_eq!(char_cell_width('⓪'), 2);
    assert_eq!(char_cell_width('⓫'), 2);
    assert_eq!(char_cell_width('⓴'), 2);

    // Double circled 1..=10 (U+24F5..=U+24FE)
    assert_eq!(char_cell_width('⓵'), 2);
    assert_eq!(char_cell_width('⓾'), 2);

    // Circled zero (U+24FF)
    assert_eq!(char_cell_width('⓿'), 2);
}

#[test]
fn test_dingbats_circled_numbers_are_wide() {
    // Dingbat Negative Circled Digit One to Ten (U+2776..=U+277F)
    assert_eq!(char_cell_width('❶'), 2);
    assert_eq!(char_cell_width('❿'), 2);

    // Dingbat Circled Sans-Serif Digit One to Ten (U+2780..=U+2789)
    assert_eq!(char_cell_width('➀'), 2);
    assert_eq!(char_cell_width('➉'), 2);

    // Dingbat Negative Circled Sans-Serif Digit One to Ten (U+278A..=U+2793)
    assert_eq!(char_cell_width('➊'), 2);
    assert_eq!(char_cell_width('➓'), 2);
}

#[test]
fn test_enclosed_cjk_symbols_are_wide() {
    // Parenthesized Ideographs (U+3220..=U+3229)
    assert_eq!(char_cell_width('㈠'), 2);
    assert_eq!(char_cell_width('㈩'), 2);

    // Parenthesized CJK words like (株), (有) (U+3230..=U+3243)
    assert_eq!(char_cell_width('㈱'), 2);
    assert_eq!(char_cell_width('㈲'), 2);
    assert_eq!(char_cell_width('㈳'), 2);

    // Circled numbers 21..=35 (U+3251..=U+325F)
    assert_eq!(char_cell_width('㉑'), 2);
    assert_eq!(char_cell_width('㉟'), 2);

    // Circled Ideographs (U+3280..=U+3290)
    assert_eq!(char_cell_width('㊀'), 2);
    assert_eq!(char_cell_width('㊊'), 2);
    assert_eq!(char_cell_width('㊐'), 2);

    // Circled CJK characters like ㊤, ㊥, ㊦, ㊞ (U+3291..=U+32A1)
    assert_eq!(char_cell_width('㊤'), 2);
    assert_eq!(char_cell_width('㊥'), 2);
    assert_eq!(char_cell_width('㊦'), 2);
    assert_eq!(char_cell_width('㊞'), 2);

    // Circled numbers 36..=50 (U+32A2..=U+32BF)
    assert_eq!(char_cell_width('㊱'), 2);
    assert_eq!(char_cell_width('㊿'), 2);

    // Circled Katakana (U+32D0..=U+32FE)
    assert_eq!(char_cell_width('㋐'), 2);
    assert_eq!(char_cell_width('㋾'), 2);
}

#[test]
fn test_cjk_compatibility_are_wide() {
    // Squared CJK words (U+3300..=U+33FF)
    assert_eq!(char_cell_width('㌀'), 2);
    assert_eq!(char_cell_width('㍿'), 2);
}

#[test]
fn test_enclosed_ideographic_supplement() {
    // Squared CJK (U+1F200..=U+1F2FF)
    assert_eq!(char_cell_width('🈐'), 2);
    assert_eq!(char_cell_width('🈻'), 2);
}

#[test]
fn test_box_drawing_characters_remain_single_cell() {
    // DEC box drawing characters (U+2500..=U+257F) MUST remain width 1
    // so TUI layouts (htop, tmux, etc.) do not break!
    for ch in [
        '─', '│', '┌', '┐', '└', '┘', '├', '┤', '┬', '┴', '┼', '╭', '╮', '╯', '╰', '═', '║',
    ] {
        assert_eq!(
            char_cell_width(ch),
            1,
            "Box drawing character '{ch}' must be width 1"
        );
    }
}

#[test]
fn test_terminal_feed_enclosed_character_advances_two_cells() {
    let mut t = Terminal::new(80, 24);
    t.feed("①A".as_bytes());

    // '①' occupies 2 cells: col 0 has leader, col 1 has continuation space
    let cell0 = t.cell_at(0, 0);
    assert_eq!(cell0.ch, '①');
    let cell1 = t.cell_at(0, 1);
    assert_eq!(cell1.ch, ' ');

    // 'A' occupies col 2
    let cell2 = t.cell_at(0, 2);
    assert_eq!(cell2.ch, 'A');

    // Cursor should be at col 3 (row 0)
    assert_eq!(t.cursor_screen_position(), (0, 3));
}
