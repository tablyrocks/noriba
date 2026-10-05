//! Tests for character and cluster cell width determination.
//! Ambiguous characters (such as circled digits) MUST remain width 1
//! so that terminal grid positions strictly match the host shell / CLI
//! application's internal cursor calculation (PowerShell, Claude Code, etc.).

use noriba_terminal::{Terminal, char_cell_width, is_ambiguous_wide_char};

#[test]
fn test_ambiguous_wide_char_detection() {
    // Circled numbers 1..=20 (U+2460..=U+2473)
    assert!(is_ambiguous_wide_char('①'));
    assert!(is_ambiguous_wide_char('②'));
    assert!(is_ambiguous_wide_char('③'));
    assert!(is_ambiguous_wide_char('⑳'));

    // Parenthesized numbers 1..=20 (U+2474..=U+2487)
    assert!(is_ambiguous_wide_char('⑴'));
    assert!(is_ambiguous_wide_char('⒇'));

    // Numbers with period 1..=20 (U+2488..=U+249B)
    assert!(is_ambiguous_wide_char('⒈'));
    assert!(is_ambiguous_wide_char('⒛'));

    // Parenthesized Latin letters (U+249C..=U+24B5)
    assert!(is_ambiguous_wide_char('⒜'));
    assert!(is_ambiguous_wide_char('⒵'));

    // Circled Latin letters (U+24B6..=U+24E9)
    assert!(is_ambiguous_wide_char('Ⓐ'));
    assert!(is_ambiguous_wide_char('Ⓩ'));
    assert!(is_ambiguous_wide_char('ⓐ'));
    assert!(is_ambiguous_wide_char('ⓩ'));

    // Circled zero and 11..=20 (U+24EA..=U+24F4)
    assert!(is_ambiguous_wide_char('⓪'));
    assert!(is_ambiguous_wide_char('⓫'));
    assert!(is_ambiguous_wide_char('⓴'));

    // Double circled 1..=10 (U+24F5..=U+24FE)
    assert!(is_ambiguous_wide_char('⓵'));
    assert!(is_ambiguous_wide_char('⓾'));

    // Circled zero (U+24FF)
    assert!(is_ambiguous_wide_char('⓿'));

    // Dingbat circled digits (U+2776..=U+2793)
    assert!(is_ambiguous_wide_char('❶'));
    assert!(is_ambiguous_wide_char('❿'));
    assert!(is_ambiguous_wide_char('➀'));
    assert!(is_ambiguous_wide_char('➉'));
    assert!(is_ambiguous_wide_char('➊'));
    assert!(is_ambiguous_wide_char('➓'));

    // Regular characters must NOT be detected as ambiguous wide
    assert!(!is_ambiguous_wide_char('A'));
    assert!(!is_ambiguous_wide_char(' '));
    assert!(!is_ambiguous_wide_char('─'));
    assert!(!is_ambiguous_wide_char('あ'));
}

#[test]
fn test_char_cell_width_preserves_single_cell_for_ambiguous_characters() {
    // For terminal applications (PSReadLine, readline, ink, etc.),
    // ambiguous characters are width 1. Terminal grid must match.
    assert_eq!(char_cell_width('①'), 1);
    assert_eq!(char_cell_width('②'), 1);
    assert_eq!(char_cell_width('③'), 1);
    assert_eq!(char_cell_width('⑴'), 1);
    assert_eq!(char_cell_width('⒈'), 1);
    assert_eq!(char_cell_width('❶'), 1);
    assert_eq!(char_cell_width('➀'), 1);
    assert_eq!(char_cell_width('➊'), 1);

    // Fullwidth CJK remains width 2
    assert_eq!(char_cell_width('あ'), 2);
    assert_eq!(char_cell_width('漢'), 2);
    assert_eq!(char_cell_width('㈱'), 2);
    assert_eq!(char_cell_width('㉑'), 2);

    // ASCII and Box drawing characters remain width 1
    assert_eq!(char_cell_width('A'), 1);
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
fn test_terminal_feed_enclosed_character_advances_one_cell() {
    let mut t = Terminal::new(80, 24);
    t.feed("①②A".as_bytes());

    // '①' occupies 1 cell at col 0
    let cell0 = t.cell_at(0, 0);
    assert_eq!(cell0.ch, '①');

    // '②' occupies 1 cell at col 1
    let cell1 = t.cell_at(0, 1);
    assert_eq!(cell1.ch, '②');

    // 'A' occupies 1 cell at col 2
    let cell2 = t.cell_at(0, 2);
    assert_eq!(cell2.ch, 'A');

    // Cursor position should be at col 3 (row 0), exactly matching shell calculation!
    assert_eq!(t.cursor_screen_position(), (0, 3));
}
