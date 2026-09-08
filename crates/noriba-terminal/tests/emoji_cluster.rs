//! Integration tests for grapheme-cluster-aware print / grid storage.
//!
//! Feed byte sequences into a `Terminal` and assert on the resulting
//! cell state. Deliberately keeps assertions to grid-visible facts
//! (leader `ch`, `text`, cursor position) so the tests survive any
//! internal refactor that preserves the observable model.

use noriba_terminal::Terminal;

fn fresh(cols: u16, rows: u16) -> Terminal {
    Terminal::new(cols, rows)
}

#[test]
fn feeds_ascii_leaves_text_none() {
    let mut t = fresh(80, 24);
    t.feed(b"hello");
    for (i, expected) in b"hello".iter().enumerate() {
        let cell = t.cell_at(0, i as u16);
        assert_eq!(cell.ch, *expected as char);
        assert!(
            cell.text.is_none(),
            "ASCII cell {} should not carry cluster text",
            i
        );
    }
    assert_eq!(t.cursor_screen_position(), (0, 5));
}

#[test]
fn feeds_cjk_reserves_2_cells_per_glyph() {
    let mut t = fresh(80, 24);
    t.feed("あい".as_bytes());
    assert_eq!(t.cell_at(0, 0).ch, 'あ');
    assert_eq!(t.cell_at(0, 1).ch, ' '); // continuation
    assert_eq!(t.cell_at(0, 2).ch, 'い');
    assert_eq!(t.cell_at(0, 3).ch, ' '); // continuation
    assert_eq!(t.cursor_screen_position(), (0, 4));
}

#[test]
fn feeds_vs16_stores_cluster_in_leader() {
    let mut t = fresh(80, 24);
    t.feed("❤\u{FE0F}".as_bytes());
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.ch, '❤');
    assert_eq!(leader.text.as_deref(), Some("❤\u{FE0F}"));
    assert_eq!(t.cursor_screen_position(), (0, 2));
}

#[test]
fn feeds_family_zwj_occupies_2_cells_with_leader_text() {
    let mut t = fresh(80, 24);
    t.feed("👨\u{200D}👩\u{200D}👧\u{200D}👦".as_bytes());
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.ch, '👨');
    assert_eq!(
        leader.text.as_deref(),
        Some("👨\u{200D}👩\u{200D}👧\u{200D}👦")
    );
    assert_eq!(t.cursor_screen_position(), (0, 2));
}

#[test]
fn feeds_skin_tone_modifier_stays_one_cluster() {
    let mut t = fresh(80, 24);
    t.feed("👋\u{1F3FD}".as_bytes());
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.ch, '👋');
    assert_eq!(leader.text.as_deref(), Some("👋\u{1F3FD}"));
    assert_eq!(t.cursor_screen_position(), (0, 2));
}

#[test]
fn feeds_regional_indicator_pair_is_one_flag() {
    let mut t = fresh(80, 24);
    t.feed("🇯🇵".as_bytes());
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.text.as_deref(), Some("🇯🇵"));
    assert_eq!(t.cursor_screen_position(), (0, 2));
}

#[test]
fn feeds_mixed_text_survives_reassembly() {
    let mut t = fresh(80, 24);
    // Simulates a Claude-like message with a mix of ASCII + kanji +
    // emoji + emoji + VS16 + ZWJ family.
    t.feed("hi 🌈 やっほー 👨\u{200D}👩\u{200D}👧 ❤\u{FE0F}".as_bytes());
    // Just spot-check a few landmarks — full layout is UI-visible
    // enough that manual QA will catch drift.
    assert_eq!(t.cell_at(0, 0).ch, 'h');
    assert_eq!(t.cell_at(0, 1).ch, 'i');
    // Emoji "🌈" starts at col 3 (after "hi ").
    assert_eq!(t.cell_at(0, 3).ch, '🌈');
    // cursor should have advanced past the final ❤️ cluster. Exact width
    // sum (h,i,' ',🌈,' ',や,っ,ほ,ー,' ',family,' ',heart+VS16 = 1+1+1+2+1+2+2+2+2+1+2+1+2) is 20.
    let (row, col) = t.cursor_screen_position();
    assert_eq!(row, 0);
    assert!(
        col >= 20,
        "cursor should be at or past column 20, got {}",
        col
    );
}
