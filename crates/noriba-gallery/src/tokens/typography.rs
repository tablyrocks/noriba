//! Typography tokens (spec §6.2). Maps each design role to a font
//! family + size + weight + line-height + letter-spacing tuple. No
//! DirectWrite dependency; the actual IDWriteTextFormat is built in
//! `fonts.rs` (Task 3) from these tokens.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontFamily {
    PlusJakartaSans,
    JetBrainsMono,
    MaterialSymbols,
    /// "Noriba Brand Glyphs": the Windows and Apple logos subset from Font
    /// Awesome Free Brands and renamed (OFL Reserved Font Name).
    Brands,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextStyle {
    HeadlineMd,
    HeadlineSm,
    BodyMd,
    BodySm,
    LabelLg,
    LabelMd,
    LabelSm,
    LabelXs,
    CodeBody,
}

impl TextStyle {
    pub fn family(&self) -> FontFamily {
        match self {
            Self::HeadlineMd | Self::HeadlineSm | Self::BodyMd | Self::BodySm => {
                FontFamily::PlusJakartaSans
            }
            Self::LabelLg | Self::LabelMd | Self::LabelSm | Self::LabelXs | Self::CodeBody => {
                FontFamily::JetBrainsMono
            }
        }
    }

    pub fn size_px(&self) -> f32 {
        match self {
            Self::HeadlineMd => 22.0,
            Self::HeadlineSm => 18.0,
            Self::BodyMd => 14.0,
            Self::BodySm => 12.0,
            Self::LabelLg => 13.0,
            Self::LabelMd => 12.0,
            Self::LabelSm => 11.0,
            Self::LabelXs => 9.0,
            Self::CodeBody => 13.0,
        }
    }

    pub fn weight(&self) -> u16 {
        match self {
            Self::HeadlineMd | Self::HeadlineSm => 600,
            Self::BodyMd | Self::BodySm | Self::CodeBody => 400,
            Self::LabelLg | Self::LabelXs => 600,
            Self::LabelMd | Self::LabelSm => 500,
        }
    }

    pub fn line_height_px(&self) -> f32 {
        match self {
            Self::HeadlineMd => 28.0,
            Self::HeadlineSm => 24.0,
            Self::BodyMd => 20.0,
            Self::BodySm => 18.0,
            Self::LabelLg => 18.0,
            Self::LabelMd => 16.0,
            Self::LabelSm => 14.0,
            Self::LabelXs => 12.0,
            Self::CodeBody => 22.0,
        }
    }

    pub fn letter_spacing_em(&self) -> f32 {
        match self {
            Self::HeadlineMd => -0.01,
            Self::LabelLg => 0.02,
            Self::LabelMd => 0.01,
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headline_md_matches_spec() {
        let s = TextStyle::HeadlineMd;
        assert_eq!(s.family(), FontFamily::PlusJakartaSans);
        assert_eq!(s.size_px(), 22.0);
        assert_eq!(s.weight(), 600);
        assert_eq!(s.line_height_px(), 28.0);
        assert!((s.letter_spacing_em() - -0.01).abs() < f32::EPSILON);
    }

    #[test]
    fn label_lg_uses_jetbrains_mono() {
        let s = TextStyle::LabelLg;
        assert_eq!(s.family(), FontFamily::JetBrainsMono);
        assert_eq!(s.size_px(), 13.0);
        assert_eq!(s.weight(), 600);
    }

    #[test]
    fn label_xs_matches_spec() {
        let s = TextStyle::LabelXs;
        assert_eq!(s.family(), FontFamily::JetBrainsMono);
        assert_eq!(s.size_px(), 9.0);
        assert_eq!(s.weight(), 600);
        assert_eq!(s.line_height_px(), 12.0);
    }

    #[test]
    fn code_body_uses_jetbrains_mono_regular() {
        let s = TextStyle::CodeBody;
        assert_eq!(s.family(), FontFamily::JetBrainsMono);
        assert_eq!(s.weight(), 400);
    }

    #[test]
    fn body_md_has_no_letter_spacing() {
        assert_eq!(TextStyle::BodyMd.letter_spacing_em(), 0.0);
    }
}
