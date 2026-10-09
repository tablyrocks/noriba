//! Mint & Sky Studio color palette (spec §6.1).
//!
//! Values are the design-system-authoritative hex codes from the
//! DESIGN.md — never round, blend, or approximate them here.

use noriba_render::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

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
    /// Tints of the elevation shadows (alpha lives in `elevation.rs`).
    pub shadow_primary: Rgb,
    pub shadow_secondary: Rgb,
}

impl Palette {
    /// The v0.2 Mint & Sky Studio light palette. Removed in Task 9 of
    /// v0.5.3, when the app and gallery switch to `Palette::for_theme`.
    pub const fn mint_and_sky_studio_light() -> Self {
        Self {
            canvas: Rgb::new(0xF4, 0xFA, 0xF8),
            surface: Rgb::new(0xFF, 0xFF, 0xFF),
            surface_subtle: Rgb::new(0xE6, 0xF7, 0xF3),
            surface_secondary_subtle: Rgb::new(0xE0, 0xF2, 0xFE),
            primary: Rgb::new(0x0D, 0x94, 0x88),
            primary_soft: Rgb::new(0x99, 0xF6, 0xE4),
            on_primary_soft: Rgb::new(0x00, 0x50, 0x49),
            secondary: Rgb::new(0x02, 0x84, 0xC7),
            secondary_soft: Rgb::new(0xBA, 0xE6, 0xFD),
            tertiary: Rgb::new(0x05, 0x96, 0x69),
            on_surface: Rgb::new(0x0A, 0x1E, 0x22),
            on_surface_variant: Rgb::new(0x3D, 0x49, 0x47),
            outline: Rgb::new(0x6D, 0x7A, 0x77),
            outline_variant: Rgb::new(0xBC, 0xC9, 0xC6),
            terminal_bg: Rgb::new(0x0B, 0x0F, 0x17),
            terminal_header: Rgb::new(0x11, 0x18, 0x27),
            terminal_border: Rgb::new(0x1E, 0x29, 0x3B),
            terminal_fg: Rgb::new(0xD1, 0xD5, 0xDB),
            terminal_accent_1: Rgb::new(0x6E, 0xE7, 0xB7),
            terminal_accent_2: Rgb::new(0x7D, 0xD3, 0xFC),
            error: Rgb::new(0xBA, 0x1A, 0x1A),
            danger: Rgb::new(0xDC, 0x26, 0x26),
            attention: Rgb::new(0xF5, 0x9E, 0x0B),
            attention_soft: Rgb::new(0xFE, 0xF3, 0xC7),
            on_primary: Rgb::new(0xFF, 0xFF, 0xFF),
            on_danger: Rgb::new(0xFF, 0xFF, 0xFF),
            scrim: Rgb::new(0x00, 0x00, 0x00),
            bell_flash: Rgb::new(0xFF, 0xFF, 0xFF),
            status_running: Rgb::new(0x3B, 0x82, 0xF6),
            status_success: Rgb::new(0x22, 0xC5, 0x5E),
            status_failed: Rgb::new(0xEF, 0x44, 0x44),
            shadow_primary: Rgb::new(0x0D, 0x94, 0x88),
            shadow_secondary: Rgb::new(0x02, 0x84, 0xC7),
        }
    }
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

    #[test]
    fn light_palette_canvas_matches_spec() {
        let p = Palette::mint_and_sky_studio_light();
        assert_eq!(p.canvas, Rgb::new(0xF4, 0xFA, 0xF8));
    }

    #[test]
    fn light_palette_primary_matches_spec() {
        let p = Palette::mint_and_sky_studio_light();
        assert_eq!(p.primary, Rgb::new(0x0D, 0x94, 0x88));
    }

    #[test]
    fn light_palette_terminal_bg_matches_spec() {
        let p = Palette::mint_and_sky_studio_light();
        assert_eq!(p.terminal_bg, Rgb::new(0x0B, 0x0F, 0x17));
    }

    #[test]
    fn terminal_fg_is_the_mockups_gray_300() {
        let p = Palette::mint_and_sky_studio_light();
        assert_eq!(p.terminal_fg, Rgb::new(0xD1, 0xD5, 0xDB));
    }

    #[test]
    fn danger_is_red_family() {
        let palette = Palette::mint_and_sky_studio_light();
        // R > 0.5, G < 0.3, B < 0.3
        let r = palette.danger.r as f32 / 255.0;
        let g = palette.danger.g as f32 / 255.0;
        let b = palette.danger.b as f32 / 255.0;
        assert!(r > 0.5, "danger.r should be > 0.5, was {}", r);
        assert!(g < 0.3, "danger.g should be < 0.3, was {}", g);
        assert!(b < 0.3, "danger.b should be < 0.3, was {}", b);
    }

    #[test]
    fn mint_palette_carries_the_former_hard_coded_colors() {
        let p = Palette::mint_and_sky_studio_light();
        assert_eq!(p.on_primary, Rgb::new(0xFF, 0xFF, 0xFF));
        assert_eq!(p.on_danger, Rgb::new(0xFF, 0xFF, 0xFF));
        assert_eq!(p.scrim, Rgb::new(0, 0, 0));
        assert_eq!(p.bell_flash, Rgb::new(0xFF, 0xFF, 0xFF));
        assert_eq!(p.status_running, Rgb::new(0x3B, 0x82, 0xF6));
        assert_eq!(p.status_success, Rgb::new(0x22, 0xC5, 0x5E));
        assert_eq!(p.status_failed, Rgb::new(0xEF, 0x44, 0x44));
        assert_eq!(p.shadow_primary, p.primary);
        assert_eq!(p.shadow_secondary, p.secondary);
    }
}
