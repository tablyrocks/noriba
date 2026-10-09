//! Elevation / shadow tokens (spec §6.4).

use crate::tokens::palette::{Palette, Rgb};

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
enum Tint {
    Primary,
    Secondary,
}

#[derive(Debug, Clone, Copy)]
struct LayerTemplate {
    tint: Tint,
    alpha: f32,
    offset_x: f32,
    offset_y: f32,
    blur_radius: f32,
    spread: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elevation {
    Level0,
    Level1,
    Level2,
    TerminalGlow,
}

const LEVEL_1: [LayerTemplate; 2] = [
    LayerTemplate {
        tint: Tint::Primary,
        alpha: 0.05,
        offset_x: 0.0,
        offset_y: 4.0,
        blur_radius: 20.0,
        spread: -2.0,
    },
    LayerTemplate {
        tint: Tint::Secondary,
        alpha: 0.04,
        offset_x: 0.0,
        offset_y: 2.0,
        blur_radius: 6.0,
        spread: -1.0,
    },
];

const LEVEL_2: [LayerTemplate; 2] = [
    LayerTemplate {
        tint: Tint::Primary,
        alpha: 0.08,
        offset_x: 0.0,
        offset_y: 12.0,
        blur_radius: 32.0,
        spread: -4.0,
    },
    LayerTemplate {
        tint: Tint::Secondary,
        alpha: 0.06,
        offset_x: 0.0,
        offset_y: 4.0,
        blur_radius: 12.0,
        spread: -2.0,
    },
];

const TERMINAL_GLOW: [LayerTemplate; 1] = [LayerTemplate {
    tint: Tint::Primary,
    alpha: 0.14,
    offset_x: 0.0,
    offset_y: 8.0,
    blur_radius: 30.0,
    spread: 0.0,
}];

impl Elevation {
    /// Layers of this level, tinted by `palette` (empty for `Level0`).
    pub fn shadow_layers(&self, palette: &Palette) -> Vec<ShadowLayer> {
        let templates: &[LayerTemplate] = match self {
            Elevation::Level0 => &[],
            Elevation::Level1 => &LEVEL_1,
            Elevation::Level2 => &LEVEL_2,
            Elevation::TerminalGlow => &TERMINAL_GLOW,
        };
        templates
            .iter()
            .map(|t| ShadowLayer {
                color: match t.tint {
                    Tint::Primary => palette.shadow_primary,
                    Tint::Secondary => palette.shadow_secondary,
                },
                alpha: t.alpha,
                offset_x: t.offset_x,
                offset_y: t.offset_y,
                blur_radius: t.blur_radius,
                spread: t.spread,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level0_has_no_layers() {
        assert!(
            Elevation::Level0
                .shadow_layers(&Palette::for_theme(noriba_config::AppTheme::default()))
                .is_empty()
        );
    }

    #[test]
    fn level1_is_tinted_primary_then_secondary() {
        let mut p = Palette::for_theme(noriba_config::AppTheme::default());
        p.shadow_primary = Rgb::new(1, 2, 3);
        p.shadow_secondary = Rgb::new(4, 5, 6);
        let layers = Elevation::Level1.shadow_layers(&p);
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].color, Rgb::new(1, 2, 3));
        assert_eq!(layers[1].color, Rgb::new(4, 5, 6));
        assert_eq!(layers[0].alpha, 0.05);
        assert_eq!(layers[0].blur_radius, 20.0);
        assert!((layers[1].alpha - 0.04).abs() < f32::EPSILON);
    }

    #[test]
    fn terminal_glow_is_cyan_ambient_single_layer() {
        let layers = Elevation::TerminalGlow
            .shadow_layers(&Palette::for_theme(noriba_config::AppTheme::default()));
        assert_eq!(layers.len(), 1);
        assert!((layers[0].alpha - 0.14).abs() < f32::EPSILON);
        assert_eq!(layers[0].blur_radius, 30.0);
    }
}
