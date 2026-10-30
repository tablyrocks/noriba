//! The color palette type (spec §6.1). The values of the 16 app themes
//! live in `tokens::themes` (`Palette::for_theme`).

use noriba_render::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// The Windows logo blue (Microsoft's brand colour), used for the
/// remote-terminal Windows badge in every theme.
pub const BRAND_WINDOWS: Rgb = Rgb::new(0x00, 0x78, 0xD4);

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Convert to a `[r, g, b, a]` array of unit floats. Kept D2D-free
    /// (returns a plain array) so this file stays on non-Windows targets.
    pub fn to_rgba_f32(&self, alpha: f32) -> [f32; 4] {
        [
            self.r as f32 / 255.0,
            self.g as f32 / 255.0,
            self.b as f32 / 255.0,
            alpha.clamp(0.0, 1.0),
        ]
    }

    /// This colour blended at `alpha` over `bg` (straight alpha), opaque.
    pub fn over(self, bg: Rgb, alpha: f32) -> Rgb {
        let a = alpha.clamp(0.0, 1.0);
        let mix = |f: u8, b: u8| (f as f32 * a + b as f32 * (1.0 - a)).round() as u8;
        Rgb::new(mix(self.r, bg.r), mix(self.g, bg.g), mix(self.b, bg.b))
    }

    /// This colour at `alpha` as a Canvas `Color`. Goes through
    /// `to_rgba_f32`, so the four f32 values are bit-identical to what the
    /// Direct2D paths built from it (alpha clamped to `0.0..=1.0`).
    pub fn with_alpha(self, alpha: f32) -> Color {
        let [r, g, b, a] = self.to_rgba_f32(alpha);
        Color { r, g, b, a }
    }
}

/// Opaque conversion — the same as `rgb.with_alpha(1.0)`.
impl From<Rgb> for Color {
    fn from(rgb: Rgb) -> Self {
        rgb.with_alpha(1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    // Canvas & surfaces
    pub canvas: Rgb,
    pub surface: Rgb,
    /// Subtle fill tinted toward `tertiary` (hover rows, chips).
    pub surface_subtle: Rgb,
    /// Subtle fill tinted toward `secondary`.
    pub surface_secondary_subtle: Rgb,
    // Brand roles
    pub primary: Rgb,
    pub primary_soft: Rgb,
    /// Text and icons drawn on `primary_soft`.
    pub on_primary_soft: Rgb,
    pub secondary: Rgb,
    pub secondary_soft: Rgb,
    pub tertiary: Rgb,
    // Text & lines
    pub on_surface: Rgb,
    pub on_surface_variant: Rgb,
    pub outline: Rgb,
    pub outline_variant: Rgb,
    // Terminal card chrome (dark in every theme)
    pub terminal_bg: Rgb,
    pub terminal_header: Rgb,
    pub terminal_border: Rgb,
    /// Default terminal body text in the chrome (headers, backdrop).
    pub terminal_fg: Rgb,
    /// Backdrop glyph tones (`BackdropTone::Mint` / `Sky`).
    pub terminal_accent_1: Rgb,
    pub terminal_accent_2: Rgb,
    // Status
    pub error: Rgb,
    /// Destructive actions (delete confirmations, etc.).
    pub danger: Rgb,
    /// v0.4.23: "waiting for input" accent.
    pub attention: Rgb,
    /// v0.4.23: fill of a waiting sidebar row.
    pub attention_soft: Rgb,
    /// Text on a `primary` fill (filled buttons).
    pub on_primary: Rgb,
    /// Text on a `danger` fill (destructive buttons).
    pub on_danger: Rgb,
    /// Modal scrim (alpha is applied by the drawer).
    pub scrim: Rgb,
    /// Visual bell flash over the terminal body.
    pub bell_flash: Rgb,
    /// Session status (preview card labels, completion toasts). They sit
    /// on the dark terminal chrome in every theme.
    pub status_running: Rgb,
    pub status_success: Rgb,
    pub status_failed: Rgb,
    /// The same colors tuned for the dark `terminal_header` (equal to the
    /// base value when that already reads there).
    pub status_running_on_header: Rgb,
    pub status_success_on_header: Rgb,
    pub status_failed_on_header: Rgb,
    pub attention_on_header: Rgb,
    /// Tints of the elevation shadows (alpha lives in `elevation.rs`).
    pub shadow_primary: Rgb,
    pub shadow_secondary: Rgb,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_alpha_matches_to_rgba_f32() {
        let c = Rgb::new(0x12, 0xAB, 0xFE);
        for alpha in [0.0f32, 0.37, 1.5] {
            let [r, g, b, a] = c.to_rgba_f32(alpha);
            let got = c.with_alpha(alpha);
            assert_eq!(got.r.to_bits(), r.to_bits());
            assert_eq!(got.g.to_bits(), g.to_bits());
            assert_eq!(got.b.to_bits(), b.to_bits());
            assert_eq!(got.a.to_bits(), a.to_bits());
        }
        // 1.5 is clamped, exactly like `to_rgba_f32`.
        assert_eq!(c.with_alpha(1.5).a, 1.0);
    }

    #[test]
    fn rgb_to_rgba_f32_matches_normalization() {
        let c = Rgb::new(255, 0, 128);
        let a = c.to_rgba_f32(1.0);
        assert!((a[0] - 1.0).abs() < f32::EPSILON);
        assert_eq!(a[1], 0.0);
        assert!((a[2] - 128.0 / 255.0).abs() < f32::EPSILON);
        assert_eq!(a[3], 1.0);
    }

    #[test]
    fn rgb_to_rgba_f32_clamps_alpha() {
        let c = Rgb::new(0, 0, 0);
        assert_eq!(c.to_rgba_f32(2.0)[3], 1.0);
        assert_eq!(c.to_rgba_f32(-0.5)[3], 0.0);
    }
}
