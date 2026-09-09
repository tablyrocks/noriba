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
