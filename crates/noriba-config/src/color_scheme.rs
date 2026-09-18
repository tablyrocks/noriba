use crate::color::RgbColor;
use crate::schema::ThemeConfig;

/// Preset defining a complete terminal color theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorSchemePreset {
    pub id: &'static str,
    pub display_name: &'static str,
    pub default_fg: RgbColor,
    pub default_bg: RgbColor,
    pub selection_bg: RgbColor,
    pub palette: [RgbColor; 16],
    /// Representative colors for UI preview chips (background, foreground, accent).
    pub preview_dots: [RgbColor; 3],
}

impl ColorSchemePreset {
    /// Convert this preset into a `ThemeConfig` suitable for renderer consumption.
    pub fn to_theme_config(&self) -> ThemeConfig {
        ThemeConfig {
            default_fg: self.default_fg,
            default_bg: self.default_bg,
            palette: self.palette,
            selection_bg: self.selection_bg,
        }
    }
}

pub static BUILTIN_SCHEMES: [ColorSchemePreset; 11] = [
    // 1. noriba-dark: default dark theme
    ColorSchemePreset {
        id: "noriba-dark",
        display_name: "noriba Dark",
        default_fg: RgbColor(220, 220, 220),
        default_bg: RgbColor(24, 24, 24),
        selection_bg: RgbColor(58, 91, 143),
        palette: [
            RgbColor(0, 0, 0),
            RgbColor(170, 0, 0),
            RgbColor(0, 170, 0),
            RgbColor(170, 85, 0),
            RgbColor(0, 0, 170),
            RgbColor(170, 0, 170),
            RgbColor(0, 170, 170),
            RgbColor(170, 170, 170),
            RgbColor(85, 85, 85),
            RgbColor(255, 85, 85),
            RgbColor(85, 255, 85),
            RgbColor(255, 255, 85),
            RgbColor(85, 85, 255),
            RgbColor(255, 85, 255),
            RgbColor(85, 255, 255),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(24, 24, 24),
            RgbColor(220, 220, 220),
            RgbColor(58, 91, 143),
        ],
    },
    // 2. noriba-light: white base theme
    ColorSchemePreset {
        id: "noriba-light",
        display_name: "noriba Light",
        default_fg: RgbColor(33, 37, 41),
        default_bg: RgbColor(248, 249, 250),
        selection_bg: RgbColor(179, 215, 255),
        palette: [
            RgbColor(0, 0, 0),
            RgbColor(205, 49, 49),
            RgbColor(16, 124, 16),
            RgbColor(148, 152, 0),
            RgbColor(4, 81, 165),
            RgbColor(188, 5, 188),
            RgbColor(5, 152, 188),
            RgbColor(85, 85, 85),
            RgbColor(102, 102, 102),
            RgbColor(205, 49, 49),
            RgbColor(20, 206, 20),
            RgbColor(181, 186, 0),
            RgbColor(4, 81, 165),
            RgbColor(188, 5, 188),
            RgbColor(5, 152, 188),
            RgbColor(165, 165, 165),
        ],
        preview_dots: [
            RgbColor(248, 249, 250),
            RgbColor(33, 37, 41),
            RgbColor(179, 215, 255),
        ],
    },
    // 3. campbell: Windows Terminal standard dark theme
    ColorSchemePreset {
        id: "campbell",
        display_name: "Campbell",
        default_fg: RgbColor(204, 204, 204),
        default_bg: RgbColor(12, 12, 12),
        selection_bg: RgbColor(255, 255, 255),
        palette: [
            RgbColor(12, 12, 12),
            RgbColor(197, 15, 31),
            RgbColor(19, 161, 14),
            RgbColor(193, 156, 0),
            RgbColor(0, 55, 218),
            RgbColor(136, 23, 152),
            RgbColor(58, 150, 221),
            RgbColor(204, 204, 204),
            RgbColor(118, 118, 118),
            RgbColor(231, 72, 86),
            RgbColor(22, 198, 12),
            RgbColor(249, 241, 165),
            RgbColor(59, 120, 255),
            RgbColor(180, 0, 158),
            RgbColor(97, 214, 214),
            RgbColor(242, 242, 242),
        ],
        preview_dots: [
            RgbColor(12, 12, 12),
            RgbColor(204, 204, 204),
            RgbColor(58, 150, 221),
        ],
    },
    // 4. campbell-powershell: Campbell with PowerShell navy background
    ColorSchemePreset {
        id: "campbell-powershell",
        display_name: "Campbell PowerShell",
        default_fg: RgbColor(204, 204, 204),
        default_bg: RgbColor(1, 36, 86),
        selection_bg: RgbColor(255, 255, 255),
        palette: [
            RgbColor(12, 12, 12),
            RgbColor(197, 15, 31),
            RgbColor(19, 161, 14),
            RgbColor(193, 156, 0),
            RgbColor(0, 55, 218),
            RgbColor(136, 23, 152),
            RgbColor(58, 150, 221),
            RgbColor(204, 204, 204),
            RgbColor(118, 118, 118),
            RgbColor(231, 72, 86),
            RgbColor(22, 198, 12),
            RgbColor(249, 241, 165),
            RgbColor(59, 120, 255),
            RgbColor(180, 0, 158),
            RgbColor(97, 214, 214),
            RgbColor(242, 242, 242),
        ],
        preview_dots: [
            RgbColor(1, 36, 86),
            RgbColor(204, 204, 204),
            RgbColor(59, 120, 255),
        ],
    },
    // 5. one-half-dark: Clean, balanced modern dark theme
    ColorSchemePreset {
        id: "one-half-dark",
        display_name: "One Half Dark",
        default_fg: RgbColor(220, 223, 228),
        default_bg: RgbColor(40, 44, 52),
        selection_bg: RgbColor(71, 78, 93),
        palette: [
            RgbColor(40, 44, 52),
            RgbColor(224, 108, 117),
            RgbColor(152, 195, 121),
            RgbColor(229, 192, 123),
            RgbColor(97, 175, 239),
            RgbColor(198, 120, 221),
            RgbColor(86, 182, 194),
            RgbColor(220, 223, 228),
            RgbColor(92, 99, 112),
            RgbColor(224, 108, 117),
            RgbColor(152, 195, 121),
            RgbColor(229, 192, 123),
            RgbColor(97, 175, 239),
            RgbColor(198, 120, 221),
            RgbColor(86, 182, 194),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(40, 44, 52),
            RgbColor(97, 175, 239),
            RgbColor(152, 195, 121),
        ],
    },
    // 6. one-half-light: Clean, balanced modern light theme
    ColorSchemePreset {
        id: "one-half-light",
        display_name: "One Half Light",
        default_fg: RgbColor(56, 58, 66),
        default_bg: RgbColor(250, 250, 250),
        selection_bg: RgbColor(191, 206, 233),
        palette: [
            RgbColor(56, 58, 66),
            RgbColor(228, 86, 73),
            RgbColor(80, 161, 79),
            RgbColor(193, 131, 1),
            RgbColor(1, 132, 188),
            RgbColor(166, 38, 164),
            RgbColor(9, 151, 179),
            RgbColor(250, 250, 250),
            RgbColor(79, 82, 93),
            RgbColor(223, 108, 117),
            RgbColor(152, 195, 121),
            RgbColor(229, 192, 123),
            RgbColor(97, 175, 239),
            RgbColor(198, 120, 221),
            RgbColor(86, 182, 194),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(250, 250, 250),
            RgbColor(56, 58, 66),
            RgbColor(1, 132, 188),
        ],
    },
    // 3. nord: Arctic ice
    ColorSchemePreset {
        id: "nord",
        display_name: "Nord",
        default_fg: RgbColor(216, 222, 233),
        default_bg: RgbColor(46, 52, 64),
        selection_bg: RgbColor(67, 76, 94),
        palette: [
            RgbColor(59, 66, 82),
            RgbColor(191, 97, 106),
            RgbColor(163, 190, 140),
            RgbColor(235, 203, 139),
            RgbColor(129, 161, 193),
            RgbColor(180, 142, 173),
            RgbColor(136, 192, 208),
            RgbColor(229, 233, 240),
            RgbColor(76, 86, 106),
            RgbColor(191, 97, 106),
            RgbColor(163, 190, 140),
            RgbColor(235, 203, 139),
            RgbColor(129, 161, 193),
            RgbColor(180, 142, 173),
            RgbColor(143, 188, 187),
            RgbColor(236, 239, 244),
        ],
        preview_dots: [
            RgbColor(46, 52, 64),
            RgbColor(136, 192, 208),
            RgbColor(129, 161, 193),
        ],
    },
    // 4. dracula: Purple dark
    ColorSchemePreset {
        id: "dracula",
        display_name: "Dracula",
        default_fg: RgbColor(248, 248, 242),
        default_bg: RgbColor(40, 42, 54),
        selection_bg: RgbColor(68, 71, 90),
        palette: [
            RgbColor(33, 34, 44),
            RgbColor(255, 85, 85),
            RgbColor(80, 250, 123),
            RgbColor(241, 250, 140),
            RgbColor(189, 147, 249),
            RgbColor(255, 121, 198),
            RgbColor(139, 233, 253),
            RgbColor(248, 248, 242),
            RgbColor(98, 114, 164),
            RgbColor(255, 110, 110),
            RgbColor(105, 255, 148),
            RgbColor(255, 255, 165),
            RgbColor(214, 172, 255),
            RgbColor(255, 146, 223),
            RgbColor(164, 255, 255),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(40, 42, 54),
            RgbColor(189, 147, 249),
            RgbColor(255, 121, 198),
        ],
    },
    // 5. solarized-dark: Cyan-green dark
    ColorSchemePreset {
        id: "solarized-dark",
        display_name: "Solarized Dark",
        default_fg: RgbColor(131, 148, 150),
        default_bg: RgbColor(0, 43, 54),
        selection_bg: RgbColor(7, 54, 66),
        palette: [
            RgbColor(7, 54, 66),
            RgbColor(220, 50, 47),
            RgbColor(133, 153, 0),
            RgbColor(181, 137, 0),
            RgbColor(38, 139, 210),
            RgbColor(211, 54, 130),
            RgbColor(42, 161, 152),
            RgbColor(238, 232, 213),
            RgbColor(0, 43, 54),
            RgbColor(203, 75, 22),
            RgbColor(88, 110, 117),
            RgbColor(101, 123, 131),
            RgbColor(131, 148, 150),
            RgbColor(108, 113, 196),
            RgbColor(147, 161, 161),
            RgbColor(253, 246, 227),
        ],
        preview_dots: [
            RgbColor(0, 43, 54),
            RgbColor(38, 139, 210),
            RgbColor(42, 161, 152),
        ],
    },
    // 6. solarized-light: Warm cream
    ColorSchemePreset {
        id: "solarized-light",
        display_name: "Solarized Light",
        default_fg: RgbColor(101, 123, 131),
        default_bg: RgbColor(253, 246, 227),
        selection_bg: RgbColor(238, 232, 213),
        palette: [
            RgbColor(238, 232, 213),
            RgbColor(220, 50, 47),
            RgbColor(133, 153, 0),
            RgbColor(181, 137, 0),
            RgbColor(38, 139, 210),
            RgbColor(211, 54, 130),
            RgbColor(42, 161, 152),
            RgbColor(7, 54, 66),
            RgbColor(253, 246, 227),
            RgbColor(203, 75, 22),
            RgbColor(147, 161, 161),
            RgbColor(131, 148, 150),
            RgbColor(101, 123, 131),
            RgbColor(108, 113, 196),
            RgbColor(88, 110, 117),
            RgbColor(0, 43, 54),
        ],
        preview_dots: [
            RgbColor(253, 246, 227),
            RgbColor(38, 139, 210),
            RgbColor(181, 137, 0),
        ],
    },
    // 7. monokai: Neon syntax
    ColorSchemePreset {
        id: "monokai",
        display_name: "Monokai",
        default_fg: RgbColor(248, 248, 242),
        default_bg: RgbColor(39, 40, 34),
        selection_bg: RgbColor(73, 72, 62),
        palette: [
            RgbColor(39, 40, 34),
            RgbColor(249, 38, 114),
            RgbColor(166, 226, 46),
            RgbColor(244, 191, 117),
            RgbColor(102, 217, 239),
            RgbColor(174, 129, 255),
            RgbColor(161, 239, 228),
            RgbColor(248, 248, 242),
            RgbColor(117, 113, 94),
            RgbColor(249, 38, 114),
            RgbColor(166, 226, 46),
            RgbColor(230, 219, 116),
            RgbColor(102, 217, 239),
            RgbColor(174, 129, 255),
            RgbColor(161, 239, 228),
            RgbColor(249, 248, 245),
        ],
        preview_dots: [
            RgbColor(39, 40, 34),
            RgbColor(166, 226, 46),
            RgbColor(249, 38, 114),
        ],
    },
];

/// Returns all built-in color scheme presets.
pub fn builtin_color_schemes() -> &'static [ColorSchemePreset] {
    &BUILTIN_SCHEMES
}

/// Find a built-in color scheme preset by id (case-insensitive).
pub fn find_color_scheme(id: &str) -> Option<&'static ColorSchemePreset> {
    builtin_color_schemes()
        .iter()
        .find(|s| s.id.eq_ignore_ascii_case(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_color_schemes_count() {
        let schemes = builtin_color_schemes();
        assert_eq!(schemes.len(), 11);
    }

    #[test]
    fn find_color_scheme_lookup() {
        let expected_ids = [
            "noriba-dark",
            "noriba-light",
            "campbell",
            "campbell-powershell",
            "one-half-dark",
            "one-half-light",
            "nord",
            "dracula",
            "solarized-dark",
            "solarized-light",
            "monokai",
        ];

        for id in expected_ids {
            let found = find_color_scheme(id);
            assert!(found.is_some(), "expected to find scheme for id: {}", id);
            let scheme = found.unwrap();
            assert_eq!(scheme.id, id);

            // Case-insensitive lookup check
            let uppercase_id = id.to_uppercase();
            let found_upper = find_color_scheme(&uppercase_id);
            assert_eq!(
                found_upper,
                Some(scheme),
                "case-insensitive lookup failed for: {}",
                uppercase_id
            );
        }

        assert!(find_color_scheme("nonexistent-scheme").is_none());
    }

    #[test]
    fn color_scheme_preset_validity() {
        for scheme in builtin_color_schemes() {
            assert_eq!(scheme.palette.len(), 16);
            assert_eq!(scheme.preview_dots.len(), 3);

            let theme_cfg = scheme.to_theme_config();
            assert_eq!(theme_cfg.default_fg, scheme.default_fg);
            assert_eq!(theme_cfg.default_bg, scheme.default_bg);
            assert_eq!(theme_cfg.selection_bg, scheme.selection_bg);
            assert_eq!(theme_cfg.palette, scheme.palette);
        }
    }
}
