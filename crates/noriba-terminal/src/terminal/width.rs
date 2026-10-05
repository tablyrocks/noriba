use unicode_properties::{EmojiStatus, UnicodeEmoji};
use unicode_width::UnicodeWidthChar;

/// Returns whether `ch` is an enclosed character or circled digit that
/// should be treated as wide (2 cells).
///
/// Under Unicode East Asian Width (UAX #11), Enclosed Alphanumerics
/// (U+2460..=U+24FF) and Dingbats circled digits (U+2776..=U+2793) are
/// classified as East Asian Ambiguous (A). Standard `unicode-width` returns
/// 1 in non-CJK mode. However, East Asian fallback fonts (such as Meiryo,
/// Yu Gothic, Hiragino Sans) render these glyphs at full-width (1em = 2 cells).
/// If assigned 1 cell, the glyph overflows into the adjacent cell, clobbering
/// subsequent characters and being erased by cursor redraws.
/// We explicitly treat them as wide (2 cells) while keeping DEC box drawing
/// characters (U+2500..=U+257F) at 1 cell so TUI layouts remain intact.
pub fn is_enclosed_wide_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{2460}'..='\u{24FF}' // Enclosed Alphanumerics (①..⑳, ⑴..⒇, ⒈..⒛, Ⓐ..ⓩ, ⓪..⓿)
            | '\u{2776}'..='\u{2793}' // Dingbats circled numbers (❶..❿, ➀..➉, ➊..➓)
            | '\u{3200}'..='\u{32FF}' // Enclosed CJK Letters and Months (㉑..㉟, ㊱..㊿, ㈱, ㊤, etc.)
    )
}

pub fn char_cell_width(ch: char) -> u16 {
    if is_enclosed_wide_char(ch) {
        return 2;
    }
    UnicodeWidthChar::width(ch).unwrap_or(1).max(1) as u16
}

/// Whether `c` is a Unicode regional indicator symbol (U+1F1E6..=U+1F1FF).
/// A flag emoji is formed by pairing two of these (e.g. 🇯 + 🇵 = 🇯🇵).
/// Kept as a free function so `cluster_cell_width` and any future
/// flag-aware code share the same predicate.
pub(super) fn is_regional_indicator(c: char) -> bool {
    matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
}

/// Whether `cluster` is exactly two regional indicator scalars (i.e. a
/// flag). Strict pair check — a single RI is not a flag, and 3+ RI
/// clusters (which `unicode-segmentation` won't produce for well-formed
/// text but which defensive code should reject) are also not flags.
pub(super) fn is_regional_indicator_pair(cluster: &str) -> bool {
    let mut it = cluster.chars();
    match (it.next(), it.next(), it.next()) {
        (Some(a), Some(b), None) => is_regional_indicator(a) && is_regional_indicator(b),
        _ => false,
    }
}

/// Cell width for a grapheme cluster (see spec §7.4). Cascades through:
///   1. Cluster contains U+FE0E (VS15) — forces text presentation → 1
///   2. Cluster contains U+FE0F (VS16) — forces emoji presentation → 2
///   3. First scalar has emoji_presentation=Yes per Unicode TR#51
///      (`unicode_properties::UnicodeEmoji::emoji_status`) → 2
///   4. Cluster is a regional-indicator pair (flag) → 2
///   5. Fallback to unicode-width on the first scalar (via
///      `char_cell_width`) — preserves the pre-Feature-4 behavior for
///      any cluster that doesn't match an emoji rule.
///
/// The VS scans run against `cluster[first_char.len_utf8()..]` (i.e.
/// everything *after* the first scalar) so a raw VS16/VS15 as the sole
/// scalar doesn't false-trigger a wide judgement — such a cluster is
/// pathological, but we err on the side of narrow to avoid gobbling
/// two cells for what will render as nothing.
pub fn cluster_cell_width(cluster: &str) -> u16 {
    let first = match cluster.chars().next() {
        Some(c) => c,
        None => return 1, // defensive: never expect empty, don't panic
    };
    let rest = &cluster[first.len_utf8()..];
    if rest.contains('\u{FE0E}') {
        return 1;
    }
    if rest.contains('\u{FE0F}') {
        return 2;
    }
    if matches!(
        first.emoji_status(),
        EmojiStatus::EmojiPresentation
            | EmojiStatus::EmojiPresentationAndModifierBase
            | EmojiStatus::EmojiPresentationAndEmojiComponent
            | EmojiStatus::EmojiPresentationAndModifierAndEmojiComponent
    ) {
        return 2;
    }
    if is_regional_indicator_pair(cluster) {
        return 2;
    }
    char_cell_width(first)
}
