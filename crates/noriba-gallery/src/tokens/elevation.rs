//! Elevation / shadow tokens (spec §6.4).

use crate::tokens::palette::{Palette, Rgb};

const PRIMARY_TEAL: Rgb = Palette::mint_and_sky_studio_light().primary_teal;
const SECONDARY_SKY: Rgb = Palette::mint_and_sky_studio_light().secondary_sky;

#[derive(Debug, Clone, Copy)]
pub struct ShadowLayer {
    pub color: Rgb,
    pub alpha: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur_radius: f32,
    pub spread: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elevation {
    Level0,
    Level1,
    Level2,
    TerminalGlow,
}

const LEVEL_1: [ShadowLayer; 2] = [
    ShadowLayer {
        color: PRIMARY_TEAL,
        alpha: 0.05,
        offset_x: 0.0,
        offset_y: 4.0,
        blur_radius: 20.0,
        spread: -2.0,
    },
    ShadowLayer {
        color: SECONDARY_SKY,
        alpha: 0.04,
        offset_x: 0.0,
        offset_y: 2.0,
        blur_radius: 6.0,
        spread: -1.0,
    },
];

const LEVEL_2: [ShadowLayer; 2] = [
    ShadowLayer {
        color: PRIMARY_TEAL,
        alpha: 0.08,
        offset_x: 0.0,
        offset_y: 12.0,
        blur_radius: 32.0,
        spread: -4.0,
    },
    ShadowLayer {
        color: SECONDARY_SKY,
        alpha: 0.06,
        offset_x: 0.0,
        offset_y: 4.0,
        blur_radius: 12.0,
        spread: -2.0,
    },
];

const TERMINAL_GLOW: [ShadowLayer; 1] = [ShadowLayer {
    color: PRIMARY_TEAL,
    alpha: 0.14,
    offset_x: 0.0,
    offset_y: 8.0,
    blur_radius: 30.0,
    spread: 0.0,
}];

impl Elevation {
    pub fn shadow_layers(&self) -> &'static [ShadowLayer] {
        match self {
            Self::Level0 => &[],
            Self::Level1 => &LEVEL_1,
            Self::Level2 => &LEVEL_2,
            Self::TerminalGlow => &TERMINAL_GLOW,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level0_has_no_layers() {
        assert!(Elevation::Level0.shadow_layers().is_empty());
    }

    #[test]
    fn level1_has_two_layers_teal_then_sky() {
        let layers = Elevation::Level1.shadow_layers();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].color, PRIMARY_TEAL);
        assert!((layers[0].alpha - 0.05).abs() < f32::EPSILON);
        assert_eq!(layers[0].blur_radius, 20.0);
        assert_eq!(layers[1].color, SECONDARY_SKY);
        assert!((layers[1].alpha - 0.04).abs() < f32::EPSILON);
    }

    #[test]
    fn terminal_glow_is_cyan_ambient_single_layer() {
        let layers = Elevation::TerminalGlow.shadow_layers();
        assert_eq!(layers.len(), 1);
        assert!((layers[0].alpha - 0.14).abs() < f32::EPSILON);
        assert_eq!(layers[0].blur_radius, 30.0);
    }
}
