//! Wide-character, UTF-8 and grapheme-cluster tests, moved out of reflow.rs (#9).
use super::super::*;

// ---------- Wide-char / UTF-8 ----------

#[test]
fn wide_char_occupies_two_cells_and_advances_cursor_by_two() {
    let mut t = Terminal::new(6, 1);
    t.feed("あA".as_bytes());
    assert_eq!(t.cell(0, 0).ch, 'あ');
    assert_eq!(t.cell(1, 0).ch, ' ');
    assert_eq!(t.cell(2, 0).ch, 'A');
    assert_eq!(t.cursor(), Cursor { col: 3, row: 0 });
}

#[test]
fn wide_char_at_row_edge_wraps_to_the_next_row() {
    let mut t = Terminal::new(3, 2);
    t.feed("Aあ".as_bytes());
    t.feed("あ".as_bytes());
    assert_eq!(t.cell(0, 0).ch, 'A');
    assert_eq!(t.cell(1, 0).ch, 'あ');
    assert_eq!(t.cell(0, 1).ch, 'あ');
    assert_eq!(t.cursor(), Cursor { col: 2, row: 1 });
}

#[test]
fn feed_decodes_multi_byte_utf8_as_a_single_char() {
    let mut t = Terminal::new(4, 1);
    t.feed(&[0xe3, 0x81, 0x82]);
    assert_eq!(t.cell(0, 0).ch, 'あ');
    assert_eq!(t.cell(1, 0).ch, ' ');
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn feed_handles_utf8_split_across_multiple_calls() {
    let mut t = Terminal::new(4, 1);
    t.feed(&[0xe3]);
    t.feed(&[0x81]);
    t.feed(&[0x82]);
    assert_eq!(t.cell(0, 0).ch, 'あ');
}

#[test]
fn ascii_after_multi_byte_utf8_is_placed_two_cells_over() {
    let mut t = Terminal::new(4, 1);
    t.feed("あA".as_bytes());
    assert_eq!(t.cell(0, 0).ch, 'あ');
    assert_eq!(t.cell(2, 0).ch, 'A');
}

// ---------- Grapheme cluster helpers ----------

#[test]
fn regional_indicator_scalar_is_recognised() {
    assert!(is_regional_indicator('\u{1F1EF}')); // 🇯
    assert!(is_regional_indicator('\u{1F1F5}')); // 🇵
    assert!(!is_regional_indicator('A'));
    assert!(!is_regional_indicator('🌈'));
}

#[test]
fn regional_indicator_pair_matches_two_ri() {
    assert!(is_regional_indicator_pair("🇯🇵"));
    assert!(is_regional_indicator_pair("🇺🇸"));
    // Single RI should not count as a pair
    assert!(!is_regional_indicator_pair("\u{1F1EF}"));
    // RI + non-RI should not count
    assert!(!is_regional_indicator_pair("\u{1F1EF}A"));
    // Empty
    assert!(!is_regional_indicator_pair(""));
    // 3 RI (not a real flag, but defensive) — should still not match
    // the strict-pair definition
    assert!(!is_regional_indicator_pair("\u{1F1EF}\u{1F1F5}\u{1F1EF}"));
}

#[test]
fn cluster_cell_width_ascii_letter_is_1() {
    assert_eq!(cluster_cell_width("a"), 1);
    assert_eq!(cluster_cell_width("Z"), 1);
}

#[test]
fn cluster_cell_width_cjk_full_is_2() {
    assert_eq!(cluster_cell_width("あ"), 2);
    assert_eq!(cluster_cell_width("漢"), 2);
    assert_eq!(cluster_cell_width("全"), 2);
}

#[test]
fn cluster_cell_width_eaw_wide_emoji_is_2() {
    assert_eq!(cluster_cell_width("🌈"), 2); // U+1F308
    assert_eq!(cluster_cell_width("🐈"), 2); // U+1F408
}

#[test]
fn cluster_cell_width_bmp_presentation_emoji_is_2() {
    // This is the trap case — unicode-width returns 1 for the base
    // scalar but the actual glyph is emoji-wide by default.
    // unicode-properties' EmojiStatus::EmojiPresentation* variants
    // must catch it.
    assert_eq!(cluster_cell_width("✨"), 2); // U+2728, Emoji_Presentation=Yes

    // U+2764 (bare, no VS16) has Emoji_Presentation=No per Unicode
    // data (unicode-properties reports EmojiOther), so it defaults to
    // text presentation; it only becomes wide with VS16, covered by
    // cluster_cell_width_vs16_forces_emoji_wide.
    assert_eq!(cluster_cell_width("❤"), 1);
}

#[test]
fn cluster_cell_width_vs16_forces_emoji_wide() {
    // Explicit emoji presentation via U+FE0F
    assert_eq!(cluster_cell_width("❤\u{FE0F}"), 2);
    assert_eq!(cluster_cell_width("☂\u{FE0F}"), 2);
    assert_eq!(cluster_cell_width("★\u{FE0F}"), 2);
}

#[test]
fn cluster_cell_width_vs15_forces_text_narrow() {
    // Explicit text presentation via U+FE0E must WIN over any
    // default-emoji classification on the base scalar.
    assert_eq!(cluster_cell_width("❤\u{FE0E}"), 1);
    assert_eq!(cluster_cell_width("☂\u{FE0E}"), 1);
}

#[test]
fn cluster_cell_width_zwj_family_is_2() {
    assert_eq!(cluster_cell_width("👨\u{200D}👩\u{200D}👧"), 2);
    assert_eq!(cluster_cell_width("👨\u{200D}👩\u{200D}👧\u{200D}👦"), 2);
}

#[test]
fn cluster_cell_width_skin_tone_modifier_is_2() {
    assert_eq!(cluster_cell_width("👋\u{1F3FB}"), 2); // 👋🏻
    assert_eq!(cluster_cell_width("👋\u{1F3FD}"), 2); // 👋🏽
    assert_eq!(cluster_cell_width("👋\u{1F3FF}"), 2); // 👋🏿
}

#[test]
fn cluster_cell_width_regional_indicator_pair_is_2() {
    assert_eq!(cluster_cell_width("🇯🇵"), 2);
    assert_eq!(cluster_cell_width("🇺🇸"), 2);
}

#[test]
fn cluster_cell_width_control_char_falls_back_to_1() {
    // Control chars are unusual clusters (unicode-segmentation may or
    // may not treat them as their own grapheme), but the fallback
    // must always return at least 1 to keep grid arithmetic sane.
    assert_eq!(cluster_cell_width("\u{0007}"), 1);
}

#[test]
fn cluster_cell_width_empty_is_1_defensively() {
    // handle_print_byte should never send an empty cluster, but the
    // helper must not panic if one arrives.
    assert_eq!(cluster_cell_width(""), 1);
}

// ---------- print_cluster ----------

#[test]
fn print_cluster_ascii_stores_no_text() {
    let mut t = Terminal::new(80, 24);
    t.print_cluster("A");
    let cell = t.cell_at(0, 0);
    assert_eq!(cell.ch, 'A');
    assert!(cell.text.is_none());
    assert_eq!(t.cursor_screen_position().1, 1);
}

#[test]
fn print_cluster_wide_cjk_reserves_2_cells() {
    let mut t = Terminal::new(80, 24);
    t.print_cluster("あ");
    let leader = t.cell_at(0, 0);
    let cont = t.cell_at(0, 1);
    assert_eq!(leader.ch, 'あ');
    assert!(leader.text.is_none()); // single-scalar cluster
    assert_eq!(cont.ch, ' '); // continuation blank
    assert!(cont.text.is_none());
    assert_eq!(t.cursor_screen_position().1, 2);
}

#[test]
fn print_cluster_multiscalar_stores_full_text_in_leader() {
    let mut t = Terminal::new(80, 24);
    t.print_cluster("❤\u{FE0F}");
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.ch, '❤');
    assert_eq!(leader.text.as_deref(), Some("❤\u{FE0F}"));
    assert_eq!(t.cursor_screen_position().1, 2); // VS16 → wide
}

#[test]
fn print_cluster_family_zwj_occupies_2_cells() {
    let mut t = Terminal::new(80, 24);
    t.print_cluster("👨\u{200D}👩\u{200D}👧");
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.ch, '👨');
    assert_eq!(leader.text.as_deref(), Some("👨\u{200D}👩\u{200D}👧"));
    assert_eq!(t.cursor_screen_position().1, 2);
}

#[test]
fn print_cluster_wraps_at_right_edge_when_2_wide() {
    let mut t = Terminal::new(3, 24);
    t.print_cluster("A");
    t.print_cluster("B");
    // cursor now at col 2, one cell of headroom
    t.print_cluster("🌈"); // width 2 — must wrap to next row
    assert_eq!(t.cursor_screen_position().1, 2);
    let new_leader = t.cell_at(1, 0);
    assert_eq!(new_leader.ch, '🌈');
}

#[test]
fn is_cluster_potentially_incomplete_detects_trailing_zwj() {
    assert!(is_cluster_potentially_incomplete("👨\u{200D}"));
    // Bare ZWJ (nothing before) also counts — degenerate but defensive
    assert!(is_cluster_potentially_incomplete("\u{200D}"));
}

#[test]
fn is_cluster_potentially_incomplete_detects_lone_regional_indicator() {
    assert!(is_cluster_potentially_incomplete("\u{1F1EF}")); // 🇯 alone
    // A pair is complete — no need to keep buffering
    assert!(!is_cluster_potentially_incomplete("🇯🇵"));
}

#[test]
fn is_cluster_potentially_incomplete_returns_false_for_complete_clusters() {
    assert!(!is_cluster_potentially_incomplete("A"));
    assert!(!is_cluster_potentially_incomplete("あ"));
    assert!(!is_cluster_potentially_incomplete("🌈"));
    assert!(!is_cluster_potentially_incomplete("❤\u{FE0F}"));
    assert!(!is_cluster_potentially_incomplete("👋\u{1F3FD}"));
    assert!(!is_cluster_potentially_incomplete("👨\u{200D}👩\u{200D}👧"));
}

#[test]
fn is_cluster_potentially_incomplete_still_ignores_trailing_vs15() {
    // VS15, like VS16, is a presentation-selector terminator — a
    // trailing VS15 does not imply more characters are coming.
    assert!(!is_cluster_potentially_incomplete("❤\u{FE0E}"));
}

#[test]
fn feed_split_zwj_sequence_across_bytes_reassembles_correctly() {
    let mut t = Terminal::new(80, 24);
    // 👨‍👩‍👧 (family) split byte-by-byte to simulate PTY chunking
    let bytes = "👨\u{200D}👩\u{200D}👧".as_bytes();
    for b in bytes {
        t.feed(&[*b]);
    }
    let leader = t.cell_at(0, 0);
    // If the family is reassembled correctly, the leader should hold
    // the full cluster text — not just the first emoji.
    assert_eq!(leader.text.as_deref(), Some("👨\u{200D}👩\u{200D}👧"));
    assert_eq!(t.cursor_screen_position().1, 2);
}

#[test]
fn feed_split_regional_indicator_across_bytes_becomes_flag() {
    let mut t = Terminal::new(80, 24);
    // 🇯🇵 split byte-by-byte
    let bytes = "🇯🇵".as_bytes();
    for b in bytes {
        t.feed(&[*b]);
    }
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.text.as_deref(), Some("🇯🇵"));
    assert_eq!(t.cursor_screen_position().1, 2);
}

#[test]
fn feed_split_vs16_across_bytes_joins_with_base() {
    let mut t = Terminal::new(80, 24);
    // ❤️ (heart + VS16) split byte-by-byte to simulate PTY chunking
    let bytes = "❤\u{FE0F}".as_bytes();
    for b in bytes {
        t.feed(&[*b]);
    }
    let leader = t.cell_at(0, 0);
    // If the base and VS16 are reassembled correctly, the leader
    // should hold the full cluster text, not just the bare heart.
    assert_eq!(leader.ch, '❤');
    assert_eq!(leader.text.as_deref(), Some("❤\u{FE0F}"));
    assert_eq!(t.cursor_screen_position().1, 2);
}

#[test]
fn feed_ascii_then_vs16_does_not_splice_into_ascii_cell() {
    let mut t = Terminal::new(80, 24);
    // ASCII goes through `print`'s fast path, which must NOT record a
    // `last_leader` — otherwise a VS16 arriving in the next PTY chunk
    // would splice onto the plain 'A' and widen it to 2 cells.
    t.feed(b"A");
    t.feed("\u{FE0F}".as_bytes());
    let a_cell = t.cell_at(0, 0);
    assert_eq!(a_cell.ch, 'A');
    assert!(a_cell.text.is_none(), "'A' must not gain cluster text");
    let vs16_cell = t.cell_at(0, 1);
    // With no valid leader to splice onto, the lone VS16 falls back to
    // being printed as its own (defensive, width=1) cluster.
    assert_eq!(vs16_cell.ch, '\u{FE0F}');
    assert!(vs16_cell.text.is_none());
    assert_eq!(t.cursor_screen_position(), (0, 2));
}

#[test]
fn feed_split_vs15_across_bytes_joins_with_base() {
    let mut t = Terminal::new(80, 24);
    // ❤︎ (heart + VS15) split byte-by-byte to simulate PTY chunking
    let bytes = "❤\u{FE0E}".as_bytes();
    for b in bytes {
        t.feed(&[*b]);
    }
    let leader = t.cell_at(0, 0);
    // If the base and VS15 are reassembled correctly, the leader
    // should hold the full cluster text, not just the bare heart.
    assert_eq!(leader.ch, '❤');
    assert_eq!(leader.text.as_deref(), Some("❤\u{FE0E}"));
    // VS15 forces text presentation, so the cluster stays narrow.
    assert_eq!(t.cursor_screen_position().1, 1);
}

#[test]
fn feed_split_skin_tone_across_bytes_joins_with_base() {
    let mut t = Terminal::new(80, 24);
    // 👋🏽 (wave + skin-tone modifier) split byte-by-byte
    let bytes = "👋\u{1F3FD}".as_bytes();
    for b in bytes {
        t.feed(&[*b]);
    }
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.ch, '👋');
    assert_eq!(leader.text.as_deref(), Some("👋\u{1F3FD}"));
    assert_eq!(t.cursor_screen_position().1, 2);
}

// ---------- extract_row_slice cluster preservation ----------

#[test]
fn extract_row_slice_returns_full_cluster_text_for_multiscalar_leader() {
    let mut t = Terminal::new(80, 24);
    t.feed("A❤\u{FE0F}B".as_bytes());
    // Cell 0 = 'A', Cells 1..=2 = ❤️ (leader + continuation), Cell 3 = 'B'
    let row = &t.active_screen().buffer[t.live_top()];
    let extracted = extract_row_slice(row, 0, 3);
    assert_eq!(extracted, "A❤\u{FE0F}B");
}

#[test]
fn extract_row_slice_returns_full_family_cluster() {
    let mut t = Terminal::new(80, 24);
    t.feed("👨\u{200D}👩\u{200D}👧".as_bytes());
    let row = &t.active_screen().buffer[t.live_top()];
    let extracted = extract_row_slice(row, 0, 1);
    assert_eq!(extracted, "👨\u{200D}👩\u{200D}👧");
}

#[test]
fn extract_row_slice_still_works_for_single_scalar_cells() {
    let mut t = Terminal::new(80, 24);
    t.feed("hello".as_bytes());
    let row = &t.active_screen().buffer[t.live_top()];
    let extracted = extract_row_slice(row, 0, 4);
    assert_eq!(extracted, "hello");
}
