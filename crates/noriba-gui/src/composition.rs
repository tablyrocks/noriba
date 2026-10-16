//! IMM32 in-place composition state and helpers. Windows-independent so
//! the pure logic (attr classification, segmentation) can be unit-tested
//! without spinning up a real IME session.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum AttrStyle {
    /// ATTR_INPUT (0): user is typing, nothing converted yet. Rendered
    /// with an underline (default IME preview look).
    Input,
    /// ATTR_TARGET_CONVERTED (1): current conversion target. Rendered
    /// with a reverse-video / highlight background.
    TargetConverted,
    /// ATTR_TARGET_NOTCONVERTED (3): ATOK inline hint (e.g. `《私》`
    /// annotations that show the fallback candidate next to the actual
    /// target). Rendered dimmed so the eye reads it as secondary.
    Hint,
    /// Any other attr value (2 = ATTR_CONVERTED, 4 = ATTR_INPUT_ERROR,
    /// 5 = ATTR_FIXEDCONVERTED, or an IME-specific extension). Rendered
    /// like Input: dotted while typing, solid while converting (noriba-render's `grid::composition`).
    Unknown,
}

#[allow(dead_code)]
pub fn attr_style(attr: u8) -> AttrStyle {
    match attr {
        0 => AttrStyle::Input,
        1 => AttrStyle::TargetConverted,
        3 => AttrStyle::Hint,
        _ => AttrStyle::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attr_zero_is_input() {
        assert_eq!(attr_style(0), AttrStyle::Input);
    }

    #[test]
    fn attr_one_is_target_converted() {
        assert_eq!(attr_style(1), AttrStyle::TargetConverted);
    }

    #[test]
    fn attr_three_is_hint() {
        assert_eq!(attr_style(3), AttrStyle::Hint);
    }

    #[test]
    fn unknown_attrs_fall_back_to_input_via_unknown_variant() {
        // spike observed only 0/1/3 from ATOK. 2/4/5 are IMM32-defined
        // but not seen in ATOK; MS-IME / Google 日本語入力 may emit them.
        // Reserve them as Unknown so the caller can decide (currently:
        // the renderer underlines it like Input, by mode).
        assert_eq!(attr_style(2), AttrStyle::Unknown);
        assert_eq!(attr_style(4), AttrStyle::Unknown);
        assert_eq!(attr_style(5), AttrStyle::Unknown);
        assert_eq!(attr_style(255), AttrStyle::Unknown);
    }
}

/// A single active IME composition (preedit) session's state. Owned by
/// `App` while a composition is in progress; `None` between compositions.
///
/// `text` is the UTF-8 rendering of the composition string; `attrs` has
/// one entry per **wchar** (UTF-16 code unit) of the composition string —
/// that's how IMM32 delivers `GCS_COMPATTR`, so we keep the byte-parallel
/// layout to make lookups by wchar offset O(1). `cursor_wchar` is the
/// caret position within the composition, expressed in the same wchar
/// units as `attrs`.
///
/// `clauses` is the clause table in IMM32 `GCS_COMPCLAUSE` shape: wchar
/// offsets of every clause start followed by the total length
/// (`[0, …, len]`). It is always either empty (no clause information —
/// the renderer then draws exactly the pre-mac.4 look) or a table that
/// passed `normalize_clauses`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompositionState {
    pub text: String,
    pub attrs: Vec<u8>,
    pub clauses: Vec<u32>,
    pub cursor_wchar: usize,
}

impl CompositionState {
    pub fn new(text: String, attrs: Vec<u8>, cursor_wchar: usize) -> Self {
        Self {
            text,
            attrs,
            clauses: Vec::new(),
            cursor_wchar,
        }
    }

    /// Attach an IME-supplied clause table, validated against this
    /// composition's UTF-16 length. A malformed table becomes "no
    /// clauses" rather than a partially trusted one.
    pub fn with_clauses(mut self, raw: &[u32]) -> Self {
        let len = u32::try_from(self.utf16_len()).unwrap_or(u32::MAX);
        self.clauses = normalize_clauses(raw, len);
        self
    }

    /// Length of the composition string in **wchar** (UTF-16 code unit)
    /// count. This matches the IMM32 convention (`GCS_COMPSTR` is UTF-16,
    /// `GCS_COMPATTR` has one byte per wchar).
    pub fn utf16_len(&self) -> usize {
        self.text.encode_utf16().count()
    }

    /// `attrs.len()`. Provided as a method so callers can assert
    /// `utf16_len() == attrs_len()` without unwrapping the Vec.
    #[allow(dead_code)] // symmetry helper; no current caller
    pub fn attrs_len(&self) -> usize {
        self.attrs.len()
    }
}

/// Validate a clause table (`[0, …, len_wchar]`, strictly increasing).
/// Returns it unchanged when well formed and an empty table otherwise, so
/// an IME that reports nothing, or garbage, renders exactly like the
/// pre-clause overlay. Zero-length clauses count as malformed.
pub fn normalize_clauses(raw: &[u32], len_wchar: u32) -> Vec<u32> {
    let well_formed = raw.len() >= 2
        && raw[0] == 0
        && raw[raw.len() - 1] == len_wchar
        && raw.windows(2).all(|pair| pair[0] < pair[1]);
    if well_formed {
        raw.to_vec()
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod composition_state_tests {
    use super::*;

    #[test]
    fn utf16_len_counts_wchars_not_bytes_or_chars() {
        // Two full-width kana + one BMP hiragana = 3 wchars.
        let s = CompositionState::new("かんじ".into(), vec![0, 0, 0], 3);
        assert_eq!(s.utf16_len(), 3);
        assert_eq!(s.attrs_len(), 3);
    }

    #[test]
    fn utf16_len_counts_surrogate_pair_as_two_wchars() {
        // U+1F600 (😀) is 2 wchars in UTF-16.
        let s = CompositionState::new("😀".into(), vec![0, 0], 2);
        assert_eq!(s.utf16_len(), 2);
    }

    #[test]
    fn empty_state_is_well_formed() {
        let s = CompositionState::new(String::new(), Vec::new(), 0);
        assert_eq!(s.utf16_len(), 0);
        assert_eq!(s.attrs_len(), 0);
        assert_eq!(s.cursor_wchar, 0);
    }

    #[test]
    fn state_captures_atok_hint_layout() {
        // "I《私》" arrives with attrs [1, 3, 3, 3] and cursor 0 (ATOK
        // inline suggestion). Store it as-is; the renderer maps attrs
        // 0/1/3 to visual styles.
        let s = CompositionState::new("I《私》".into(), vec![1, 3, 3, 3], 0);
        assert_eq!(s.utf16_len(), 4);
        assert_eq!(s.attrs, vec![1, 3, 3, 3]);
    }
}

/// A run of consecutive wchars in the composition string that share the
/// same attribute style. Produced by `segment_attrs`. `end_wchar` is
/// exclusive — half-open interval `[start_wchar, end_wchar)` — so
/// `end - start` is the run length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttrRun {
    pub start_wchar: usize,
    pub end_wchar: usize,
    pub style: AttrStyle,
}

/// Group consecutive wchars sharing the same attribute style into runs
/// so the renderer can paint one styled span per run instead of one per
/// character. Preserves order; empty input yields empty output.
#[allow(dead_code)]
pub fn segment_attrs(attrs: &[u8]) -> Vec<AttrRun> {
    let mut runs: Vec<AttrRun> = Vec::new();
    let mut start: usize = 0;
    while start < attrs.len() {
        let style = attr_style(attrs[start]);
        let mut end = start + 1;
        while end < attrs.len() && attr_style(attrs[end]) == style {
            end += 1;
        }
        runs.push(AttrRun {
            start_wchar: start,
            end_wchar: end,
            style,
        });
        start = end;
    }
    runs
}

#[cfg(test)]
mod segment_tests {
    use super::*;

    #[test]
    fn empty_produces_no_runs() {
        assert!(segment_attrs(&[]).is_empty());
    }

    #[test]
    fn single_attr_produces_one_run() {
        let runs = segment_attrs(&[0, 0, 0]);
        assert_eq!(
            runs,
            vec![AttrRun {
                start_wchar: 0,
                end_wchar: 3,
                style: AttrStyle::Input
            }]
        );
    }

    #[test]
    fn atok_hint_pattern_yields_two_runs() {
        // "I《私》" = [1, 3, 3, 3] → run1 = TargetConverted [0, 1),
        // run2 = Hint [1, 4).
        let runs = segment_attrs(&[1, 3, 3, 3]);
        assert_eq!(
            runs,
            vec![
                AttrRun {
                    start_wchar: 0,
                    end_wchar: 1,
                    style: AttrStyle::TargetConverted
                },
                AttrRun {
                    start_wchar: 1,
                    end_wchar: 4,
                    style: AttrStyle::Hint
                },
            ]
        );
    }

    #[test]
    fn alternating_attrs_yield_one_run_per_char() {
        let runs = segment_attrs(&[0, 1, 0, 1]);
        assert_eq!(runs.len(), 4);
        assert_eq!(runs[0].style, AttrStyle::Input);
        assert_eq!(runs[1].style, AttrStyle::TargetConverted);
    }

    #[test]
    fn unknown_attrs_group_together_and_separately_from_input() {
        // Attrs 2, 4, 5 all map to Unknown → one run.
        let runs = segment_attrs(&[0, 2, 4, 5, 0]);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0].style, AttrStyle::Input);
        assert_eq!(
            runs[1],
            AttrRun {
                start_wchar: 1,
                end_wchar: 4,
                style: AttrStyle::Unknown
            }
        );
        assert_eq!(runs[2].style, AttrStyle::Input);
    }
}

#[cfg(test)]
mod clause_tests {
    use super::*;

    #[test]
    fn well_formed_tables_pass_through() {
        assert_eq!(normalize_clauses(&[0, 2, 4], 4), vec![0, 2, 4]);
        // One clause covering everything is still a table.
        assert_eq!(normalize_clauses(&[0, 3], 3), vec![0, 3]);
    }

    #[test]
    fn empty_input_is_no_clauses() {
        assert!(normalize_clauses(&[], 4).is_empty());
        assert!(normalize_clauses(&[], 0).is_empty());
    }

    #[test]
    fn a_table_not_starting_at_zero_is_rejected() {
        assert!(normalize_clauses(&[1, 2, 4], 4).is_empty());
    }

    #[test]
    fn a_non_increasing_table_is_rejected() {
        assert!(normalize_clauses(&[0, 3, 2, 4], 4).is_empty());
        // Zero-length clauses (duplicates) are malformed too.
        assert!(normalize_clauses(&[0, 2, 2, 4], 4).is_empty());
    }

    #[test]
    fn a_table_not_ending_at_len_is_rejected() {
        assert!(normalize_clauses(&[0, 2], 4).is_empty());
        assert!(normalize_clauses(&[0, 2, 5], 4).is_empty());
    }

    #[test]
    fn a_lone_start_offset_is_rejected() {
        assert!(normalize_clauses(&[0], 0).is_empty());
        assert!(normalize_clauses(&[0], 4).is_empty());
    }

    #[test]
    fn new_state_has_no_clauses_and_with_clauses_normalizes_against_utf16_len() {
        let s = CompositionState::new("変換候補".into(), vec![1, 1, 2, 2], 2);
        assert!(s.clauses.is_empty());
        let s = s.with_clauses(&[0, 2, 4]);
        assert_eq!(s.clauses, vec![0, 2, 4]);
        // "𩸽定" is 3 UTF-16 units: a table ending at 2 (the scalar
        // count) is malformed.
        let s = CompositionState::new("𩸽定".into(), vec![0, 0, 0], 3).with_clauses(&[0, 2]);
        assert!(s.clauses.is_empty());
        let s = CompositionState::new("𩸽定".into(), vec![0, 0, 0], 3).with_clauses(&[0, 2, 3]);
        assert_eq!(s.clauses, vec![0, 2, 3]);
    }
}

/// `NSUnderlineStyleThick`: the macOS input methods mark the clause being
/// converted with a thick underline and the others with a single one.
/// Mirrored as a plain constant so the mapping stays OS-neutral and
/// testable anywhere; `platform/macos/tests/ime.rs` pins it to AppKit's value.
pub const NS_UNDERLINE_STYLE_THICK: isize = 0x02;

/// One effective-attribute run of an `NSAttributedString` preedit, in
/// UTF-16 units: the run's `NSMarkedClauseSegment` value (if any) and its
/// `NSUnderlineStyle` value (0 when absent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkedSegment {
    pub start: usize,
    pub len: usize,
    pub clause: Option<isize>,
    pub underline: isize,
}

/// What an attributed preedit says beyond its text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MarkedDecoration {
    /// Per-UTF-16-unit attrs (1 = thick-underlined target clause, 0 =
    /// anything else), or `None` when no run was thick — the caller then
    /// keeps its `selectedRange` estimate.
    pub attrs: Option<Vec<u8>>,
    /// Raw clause table `[first start, …, utf16_len]`, empty when no run
    /// carried `NSMarkedClauseSegment`. Not yet validated: it goes through
    /// `CompositionState::with_clauses`.
    pub clauses: Vec<u32>,
}

/// Map attributed-preedit runs to the IMM32-shaped `(attrs, clauses)` the
/// shared composition model uses (spec §5-3).
pub fn marked_decoration(utf16_len: usize, segments: &[MarkedSegment]) -> MarkedDecoration {
    let mut attrs = vec![0u8; utf16_len];
    let mut any_thick = false;
    let mut any_clause = false;
    let mut clauses: Vec<u32> = Vec::new();
    let mut previous_clause: Option<Option<isize>> = None;
    for segment in segments {
        let start = segment.start.min(utf16_len);
        let end = segment.start.saturating_add(segment.len).min(utf16_len);
        if start >= end {
            continue;
        }
        if segment.underline & NS_UNDERLINE_STYLE_THICK != 0 {
            any_thick = true;
            attrs[start..end].fill(1);
        }
        any_clause |= segment.clause.is_some();
        if previous_clause != Some(segment.clause) {
            clauses.push(start as u32);
        }
        previous_clause = Some(segment.clause);
    }
    if any_clause {
        clauses.push(utf16_len as u32);
    } else {
        clauses.clear();
    }
    MarkedDecoration {
        attrs: any_thick.then_some(attrs),
        clauses,
    }
}

#[cfg(test)]
mod marked_decoration_tests {
    use super::*;

    fn seg(start: usize, len: usize, clause: Option<isize>, underline: isize) -> MarkedSegment {
        MarkedSegment {
            start,
            len,
            clause,
            underline,
        }
    }

    #[test]
    fn no_segments_means_no_decoration() {
        assert_eq!(marked_decoration(4, &[]), MarkedDecoration::default());
        assert_eq!(marked_decoration(0, &[]), MarkedDecoration::default());
    }

    #[test]
    fn kotoeri_conversion_maps_thick_to_target_and_segments_to_clauses() {
        // "変換候補": clause 0 thick (target), clause 1 single.
        let d = marked_decoration(4, &[seg(0, 2, Some(0), 2), seg(2, 2, Some(1), 1)]);
        assert_eq!(d.attrs, Some(vec![1, 1, 0, 0]));
        assert_eq!(d.clauses, vec![0, 2, 4]);
    }

    #[test]
    fn typing_without_a_thick_run_falls_back_to_the_selection_estimate() {
        let d = marked_decoration(3, &[seg(0, 3, None, 1)]);
        assert_eq!(d.attrs, None);
        assert!(d.clauses.is_empty());
    }

    #[test]
    fn runs_split_by_underline_inside_one_clause_do_not_split_the_clause() {
        let d = marked_decoration(
            4,
            &[
                seg(0, 1, Some(0), 2),
                seg(1, 1, Some(0), 2),
                seg(2, 2, Some(1), 1),
            ],
        );
        assert_eq!(d.clauses, vec![0, 2, 4]);
        assert_eq!(d.attrs, Some(vec![1, 1, 0, 0]));
    }

    #[test]
    fn a_run_without_the_clause_attribute_is_its_own_clause() {
        let d = marked_decoration(4, &[seg(0, 2, Some(0), 2), seg(2, 2, None, 1)]);
        assert_eq!(d.clauses, vec![0, 2, 4]);
    }

    #[test]
    fn thick_with_a_pattern_bit_is_still_thick_but_double_is_not() {
        // Thick | PatternDot (0x0100) and Double (0x09).
        let d = marked_decoration(2, &[seg(0, 1, Some(0), 0x0102), seg(1, 1, Some(1), 0x09)]);
        assert_eq!(d.attrs, Some(vec![1, 0]));
    }

    #[test]
    fn out_of_range_runs_clamp_to_the_string() {
        let d = marked_decoration(4, &[seg(0, 10, Some(0), 2)]);
        assert_eq!(d.attrs, Some(vec![1, 1, 1, 1]));
        assert_eq!(d.clauses, vec![0, 4]);
        // An empty / fully out-of-range run contributes nothing.
        let d = marked_decoration(2, &[seg(0, 2, Some(0), 1), seg(5, 1, Some(1), 2)]);
        assert_eq!(d.attrs, None);
        assert_eq!(d.clauses, vec![0, 2]);
    }

    #[test]
    fn the_raw_table_is_normalized_downstream() {
        // A walker that skipped the first unit yields a table starting at 1;
        // `with_clauses` then drops it.
        let d = marked_decoration(3, &[seg(1, 2, Some(0), 1)]);
        assert_eq!(d.clauses, vec![1, 3]);
        let s = CompositionState::new("abc".into(), vec![0; 3], 3).with_clauses(&d.clauses);
        assert!(s.clauses.is_empty());
    }
}

#[cfg(test)]
mod clause_bytes_tests {
    use super::*;

    #[test]
    fn little_endian_dwords_decode_to_offsets() {
        let bytes = [0, 0, 0, 0, 2, 0, 0, 0, 4, 0, 0, 0];
        assert_eq!(clause_bytes_to_offsets(&bytes), vec![0, 2, 4]);
        let wide = 0x0001_0203u32.to_le_bytes();
        assert_eq!(clause_bytes_to_offsets(&wide), vec![0x0001_0203]);
    }

    #[test]
    fn a_trailing_partial_dword_is_dropped() {
        assert_eq!(clause_bytes_to_offsets(&[0, 0, 0, 0, 3, 0]), vec![0]);
    }

    #[test]
    fn empty_bytes_decode_to_no_offsets() {
        assert!(clause_bytes_to_offsets(&[]).is_empty());
    }

    #[test]
    fn decoded_imm32_tables_normalize_like_any_other() {
        // MS-IME "変換候補" in two clauses.
        let raw = clause_bytes_to_offsets(&[0, 0, 0, 0, 2, 0, 0, 0, 4, 0, 0, 0]);
        assert_eq!(normalize_clauses(&raw, 4), vec![0, 2, 4]);
        // An IME that reports a table for a different string length.
        assert!(normalize_clauses(&raw, 5).is_empty());
    }
}

/// Decode an IMM32 `GCS_COMPCLAUSE` buffer — a DWORD array whose size
/// `ImmGetCompositionStringW` reports in **bytes** — into clause offsets.
/// Read from a byte buffer so no alignment is assumed; a trailing partial
/// DWORD is dropped. Validation is `normalize_clauses`' job.
pub fn clause_bytes_to_offsets(bytes: &[u8]) -> Vec<u32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|dword| u32::from_le_bytes(*dword))
        .collect()
}
