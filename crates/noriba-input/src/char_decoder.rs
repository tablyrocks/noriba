//! UTF-16 → `char` decoder that tolerates being fed one code unit at a time.
//!
//! Windows delivers keyboard characters via `WM_CHAR` as UTF-16 code units. A
//! scalar value outside the Basic Multilingual Plane arrives as *two*
//! consecutive `WM_CHAR` messages carrying a surrogate pair; a naive
//! `char::from_u32(u as u32)` drops both because surrogates are not valid
//! scalar values on their own. `CharDecoder` buffers a lone high surrogate
//! until its low-surrogate partner arrives and then returns the combined
//! scalar. Isolated surrogates (which occur when the OS misdelivers, or when
//! the composition state is torn down mid-pair) are quietly dropped rather
//! than surfaced as garbage.

const HIGH_SURROGATE_START: u16 = 0xD800;
const HIGH_SURROGATE_END: u16 = 0xDBFF;
const LOW_SURROGATE_START: u16 = 0xDC00;
const LOW_SURROGATE_END: u16 = 0xDFFF;

#[derive(Debug, Default)]
pub struct CharDecoder {
    pending_high: Option<u16>,
}

impl CharDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one UTF-16 code unit. Returns `Some(char)` when a complete
    /// Unicode scalar has been assembled; `None` while a surrogate pair is
    /// still in progress or when an invalid unit is dropped.
    pub fn feed(&mut self, unit: u16) -> Option<char> {
        if is_high_surrogate(unit) {
            // A fresh high surrogate replaces any half-completed pair —
            // there is no way to render the orphan and keeping it around
            // would let a future low surrogate silently attach to the wrong
            // character.
            self.pending_high = Some(unit);
            return None;
        }
        if is_low_surrogate(unit) {
            let high = self.pending_high.take()?;
            let scalar = combine_surrogates(high, unit);
            return char::from_u32(scalar);
        }
        // A plain BMP unit invalidates any pending high surrogate for the
        // same reason as above.
        self.pending_high = None;
        char::from_u32(unit as u32)
    }
}

fn is_high_surrogate(unit: u16) -> bool {
    (HIGH_SURROGATE_START..=HIGH_SURROGATE_END).contains(&unit)
}

fn is_low_surrogate(unit: u16) -> bool {
    (LOW_SURROGATE_START..=LOW_SURROGATE_END).contains(&unit)
}

fn combine_surrogates(high: u16, low: u16) -> u32 {
    0x10000
        + (((high as u32 - HIGH_SURROGATE_START as u32) << 10)
            | (low as u32 - LOW_SURROGATE_START as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bmp_scalar_passes_through_immediately() {
        let mut d = CharDecoder::new();
        assert_eq!(d.feed(b'A' as u16), Some('A'));
        // Japanese hiragana か (U+304B) is inside the BMP.
        assert_eq!(d.feed(0x304B), Some('か'));
    }

    #[test]
    fn surrogate_pair_combines_into_astral_scalar() {
        let mut d = CharDecoder::new();
        // 😊 SMILING FACE WITH SMILING EYES = U+1F60A = D83D DE0A
        assert_eq!(d.feed(0xD83D), None);
        assert_eq!(d.feed(0xDE0A), Some('😊'));
    }

    #[test]
    fn lone_low_surrogate_is_dropped() {
        let mut d = CharDecoder::new();
        // A low surrogate with no preceding high has no valid interpretation.
        assert_eq!(d.feed(0xDE0A), None);
    }

    #[test]
    fn high_then_bmp_drops_the_orphaned_high() {
        let mut d = CharDecoder::new();
        assert_eq!(d.feed(0xD83D), None);
        assert_eq!(d.feed(b'z' as u16), Some('z'));
        // Confirm the orphan really is gone: a lone low afterwards must be
        // dropped, not paired with the earlier high.
        assert_eq!(d.feed(0xDE0A), None);
    }

    #[test]
    fn high_then_high_keeps_only_the_latest() {
        let mut d = CharDecoder::new();
        assert_eq!(d.feed(0xD83D), None);
        assert_eq!(d.feed(0xD83C), None);
        // Only the second high should pair with the low: D83C DE0A ⇒ U+1F20A.
        // If the code had held on to D83D, the result would have been
        // U+1F60A (😊) — this asserts against exactly that regression.
        assert_eq!(d.feed(0xDE0A), Some(char::from_u32(0x1F20A).unwrap()));
    }

    #[test]
    fn multiple_astral_scalars_in_sequence_decode_independently() {
        let mut d = CharDecoder::new();
        // 🎉 PARTY POPPER = U+1F389 = D83C DF89
        assert_eq!(d.feed(0xD83C), None);
        assert_eq!(d.feed(0xDF89), Some('🎉'));
        // 🚀 ROCKET = U+1F680 = D83D DE80
        assert_eq!(d.feed(0xD83D), None);
        assert_eq!(d.feed(0xDE80), Some('🚀'));
    }
}
