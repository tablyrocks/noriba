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
    /// as `Input` for safety.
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
        // renderer treats Unknown same as Input).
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
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub struct CompositionState {
    pub text: String,
    pub attrs: Vec<u8>,
    pub cursor_wchar: usize,
}

#[allow(dead_code)]
impl CompositionState {
    pub fn new(text: String, attrs: Vec<u8>, cursor_wchar: usize) -> Self {
        Self {
            text,
            attrs,
            cursor_wchar,
        }
    }

    /// Length of the composition string in **wchar** (UTF-16 code unit)
    /// count. This matches the IMM32 convention (`GCS_COMPSTR` is UTF-16,
    /// `GCS_COMPATTR` has one byte per wchar).
    pub fn utf16_len(&self) -> usize {
        self.text.encode_utf16().count()
    }

    /// `attrs.len()`. Provided as a method so callers can assert
    /// `utf16_len() == attrs_len()` without unwrapping the Vec.
    pub fn attrs_len(&self) -> usize {
        self.attrs.len()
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
