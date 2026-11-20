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

pub static BUILTIN_SCHEMES: [ColorSchemePreset; 29] = [
    // 1. noriba-dark: default dark theme
    ColorSchemePreset {
        id: "noriba-dark",
        display_name: "noriba Dark",
        default_fg: RgbColor(220, 220, 220),
        default_bg: RgbColor(24, 24, 24),
        selection_bg: RgbColor(58, 91, 143),
        palette: [
            RgbColor(78, 78, 78),
            RgbColor(170, 0, 0),
            RgbColor(0, 170, 0),
            RgbColor(170, 85, 0),
            RgbColor(59, 142, 234),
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
            RgbColor(156, 124, 0),
            RgbColor(4, 81, 165),
            RgbColor(188, 5, 188),
            RgbColor(5, 152, 188),
            RgbColor(85, 90, 96),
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
            RgbColor(74, 74, 74),
            RgbColor(197, 15, 31),
            RgbColor(19, 161, 14),
            RgbColor(193, 156, 0),
            RgbColor(40, 96, 230),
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
            RgbColor(58, 92, 142),
            RgbColor(197, 15, 31),
            RgbColor(19, 161, 14),
            RgbColor(193, 156, 0),
            RgbColor(56, 159, 255),
            RgbColor(198, 72, 216),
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
            RgbColor(92, 99, 112),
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
            RgbColor(106, 108, 118),
            RgbColor(79, 82, 93),
            RgbColor(223, 108, 117),
            RgbColor(64, 138, 63),
            RgbColor(168, 113, 0),
            RgbColor(97, 175, 239),
            RgbColor(198, 120, 221),
            RgbColor(9, 151, 179),
            RgbColor(56, 58, 66),
        ],
        preview_dots: [
            RgbColor(250, 250, 250),
            RgbColor(56, 58, 66),
            RgbColor(1, 132, 188),
        ],
    },
    // 7. nord: Arctic ice
    ColorSchemePreset {
        id: "nord",
        display_name: "Nord",
        default_fg: RgbColor(216, 222, 233),
        default_bg: RgbColor(46, 52, 64),
        selection_bg: RgbColor(67, 76, 94),
        palette: [
            RgbColor(86, 99, 126),
            RgbColor(191, 97, 106),
            RgbColor(163, 190, 140),
            RgbColor(235, 203, 139),
            RgbColor(129, 161, 193),
            RgbColor(180, 142, 173),
            RgbColor(136, 192, 208),
            RgbColor(229, 233, 240),
            RgbColor(102, 117, 148),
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
    // 8. dracula: Purple dark
    ColorSchemePreset {
        id: "dracula",
        display_name: "Dracula",
        default_fg: RgbColor(248, 248, 242),
        default_bg: RgbColor(40, 42, 54),
        selection_bg: RgbColor(68, 71, 90),
        palette: [
            RgbColor(98, 114, 164),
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
    // 9. solarized-dark: Cyan-green dark
    ColorSchemePreset {
        id: "solarized-dark",
        display_name: "Solarized Dark",
        default_fg: RgbColor(131, 148, 150),
        default_bg: RgbColor(0, 43, 54),
        selection_bg: RgbColor(7, 54, 66),
        palette: [
            RgbColor(44, 100, 117),
            RgbColor(220, 50, 47),
            RgbColor(133, 153, 0),
            RgbColor(181, 137, 0),
            RgbColor(38, 139, 210),
            RgbColor(211, 54, 130),
            RgbColor(42, 161, 152),
            RgbColor(238, 232, 213),
            RgbColor(88, 110, 117),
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
    // 10. solarized-light: Warm cream
    ColorSchemePreset {
        id: "solarized-light",
        display_name: "Solarized Light",
        default_fg: RgbColor(101, 123, 131),
        default_bg: RgbColor(253, 246, 227),
        selection_bg: RgbColor(238, 232, 213),
        palette: [
            RgbColor(101, 123, 131),
            RgbColor(220, 50, 47),
            RgbColor(133, 153, 0),
            RgbColor(181, 137, 0),
            RgbColor(38, 139, 210),
            RgbColor(211, 54, 130),
            RgbColor(42, 161, 152),
            RgbColor(7, 54, 66),
            RgbColor(131, 148, 150),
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
    // 11. monokai: Neon syntax
    ColorSchemePreset {
        id: "monokai",
        display_name: "Monokai",
        default_fg: RgbColor(248, 248, 242),
        default_bg: RgbColor(39, 40, 34),
        selection_bg: RgbColor(73, 72, 62),
        palette: [
            RgbColor(117, 113, 94),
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
    // 12. retro-8bit: pure 3-bit Digital RGB (each channel is 0 or 255)
    ColorSchemePreset {
        id: "retro-8bit",
        display_name: "Retro 8-Bit RGB",
        default_fg: RgbColor(255, 255, 255),
        default_bg: RgbColor(0, 0, 0),
        selection_bg: RgbColor(0, 0, 255),
        palette: [
            RgbColor(0, 255, 255),
            RgbColor(255, 0, 0),
            RgbColor(0, 255, 0),
            RgbColor(255, 255, 0),
            RgbColor(0, 0, 255),
            RgbColor(255, 0, 255),
            RgbColor(0, 255, 255),
            RgbColor(255, 255, 255),
            RgbColor(0, 255, 255),
            RgbColor(255, 0, 0),
            RgbColor(0, 255, 0),
            RgbColor(255, 255, 0),
            RgbColor(0, 0, 255),
            RgbColor(255, 0, 255),
            RgbColor(0, 255, 255),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(0, 0, 0),
            RgbColor(0, 255, 255),
            RgbColor(255, 255, 0),
        ],
    },
    // 13. green-crt: P1/P39 green phosphor monochrome CRT
    ColorSchemePreset {
        id: "green-crt",
        display_name: "Green CRT (P1)",
        default_fg: RgbColor(51, 255, 51),
        default_bg: RgbColor(3, 10, 4),
        selection_bg: RgbColor(20, 69, 24),
        palette: [
            RgbColor(38, 107, 45),
            RgbColor(40, 204, 40),
            RgbColor(51, 255, 51),
            RgbColor(136, 255, 51),
            RgbColor(36, 184, 62),
            RgbColor(68, 230, 92),
            RgbColor(85, 255, 136),
            RgbColor(102, 255, 102),
            RgbColor(34, 153, 46),
            RgbColor(85, 255, 85),
            RgbColor(102, 255, 102),
            RgbColor(178, 255, 89),
            RgbColor(56, 217, 88),
            RgbColor(119, 255, 136),
            RgbColor(136, 255, 170),
            RgbColor(184, 255, 184),
        ],
        preview_dots: [
            RgbColor(3, 10, 4),
            RgbColor(51, 255, 51),
            RgbColor(136, 255, 170),
        ],
    },
    // 14. amber-crt: P3 amber phosphor monochrome CRT
    ColorSchemePreset {
        id: "amber-crt",
        display_name: "Amber CRT (P3)",
        default_fg: RgbColor(255, 176, 0),
        default_bg: RgbColor(13, 7, 2),
        selection_bg: RgbColor(74, 40, 4),
        palette: [
            RgbColor(110, 61, 13),
            RgbColor(255, 119, 0),
            RgbColor(255, 176, 0),
            RgbColor(255, 204, 0),
            RgbColor(224, 136, 0),
            RgbColor(255, 149, 26),
            RgbColor(255, 194, 51),
            RgbColor(255, 208, 96),
            RgbColor(179, 107, 0),
            RgbColor(255, 140, 26),
            RgbColor(255, 192, 38),
            RgbColor(255, 223, 77),
            RgbColor(242, 155, 24),
            RgbColor(255, 173, 66),
            RgbColor(255, 212, 112),
            RgbColor(255, 230, 163),
        ],
        preview_dots: [
            RgbColor(13, 7, 2),
            RgbColor(255, 176, 0),
            RgbColor(255, 208, 96),
        ],
    },
    // 15. mono-crt: P4 white phosphor monochrome CRT
    ColorSchemePreset {
        id: "mono-crt",
        display_name: "Mono CRT (P4)",
        default_fg: RgbColor(226, 232, 240),
        default_bg: RgbColor(8, 9, 11),
        selection_bg: RgbColor(45, 53, 66),
        palette: [
            RgbColor(72, 84, 102),
            RgbColor(168, 179, 194),
            RgbColor(208, 216, 228),
            RgbColor(226, 232, 240),
            RgbColor(148, 160, 178),
            RgbColor(184, 194, 208),
            RgbColor(203, 212, 224),
            RgbColor(232, 238, 245),
            RgbColor(120, 131, 148),
            RgbColor(192, 202, 216),
            RgbColor(226, 232, 240),
            RgbColor(241, 245, 249),
            RgbColor(176, 188, 203),
            RgbColor(212, 220, 232),
            RgbColor(232, 238, 245),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(8, 9, 11),
            RgbColor(226, 232, 240),
            RgbColor(148, 160, 178),
        ],
    },
    // 16. sweet-sakura: Sweet Sakura
    ColorSchemePreset {
        id: "sweet-sakura",
        display_name: "Sweet Sakura",
        default_fg: RgbColor(255, 194, 226),
        default_bg: RgbColor(43, 20, 36),
        selection_bg: RgbColor(102, 38, 80),
        palette: [
            RgbColor(104, 66, 91),
            RgbColor(255, 77, 141),
            RgbColor(255, 158, 198),
            RgbColor(255, 209, 220),
            RgbColor(224, 86, 253),
            RgbColor(255, 107, 157),
            RgbColor(248, 165, 194),
            RgbColor(255, 240, 246),
            RgbColor(123, 73, 111),
            RgbColor(255, 45, 117),
            RgbColor(255, 174, 207),
            RgbColor(255, 224, 235),
            RgbColor(235, 104, 255),
            RgbColor(255, 117, 166),
            RgbColor(255, 184, 209),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(43, 20, 36),
            RgbColor(255, 77, 141),
            RgbColor(255, 158, 198),
        ],
    },
    // 17. clear-sky: Clear Sky
    ColorSchemePreset {
        id: "clear-sky",
        display_name: "Clear Sky",
        default_fg: RgbColor(189, 232, 255),
        default_bg: RgbColor(12, 34, 56),
        selection_bg: RgbColor(29, 77, 125),
        palette: [
            RgbColor(50, 85, 116),
            RgbColor(244, 114, 182),
            RgbColor(125, 211, 252),
            RgbColor(253, 224, 71),
            RgbColor(56, 189, 248),
            RgbColor(129, 140, 248),
            RgbColor(14, 165, 233),
            RgbColor(240, 249, 255),
            RgbColor(51, 97, 140),
            RgbColor(251, 113, 133),
            RgbColor(165, 243, 252),
            RgbColor(254, 240, 138),
            RgbColor(96, 165, 250),
            RgbColor(165, 180, 252),
            RgbColor(56, 189, 248),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(12, 34, 56),
            RgbColor(56, 189, 248),
            RgbColor(253, 224, 71),
        ],
    },
    // 18. deep-ocean: Deep Ocean
    ColorSchemePreset {
        id: "deep-ocean",
        display_name: "Deep Ocean",
        default_fg: RgbColor(157, 242, 234),
        default_bg: RgbColor(4, 24, 36),
        selection_bg: RgbColor(12, 63, 94),
        palette: [
            RgbColor(39, 80, 95),
            RgbColor(255, 107, 107),
            RgbColor(32, 227, 178),
            RgbColor(255, 209, 102),
            RgbColor(0, 180, 216),
            RgbColor(114, 239, 221),
            RgbColor(72, 202, 228),
            RgbColor(224, 251, 252),
            RgbColor(32, 92, 126),
            RgbColor(255, 135, 135),
            RgbColor(72, 229, 194),
            RgbColor(255, 224, 130),
            RgbColor(0, 150, 199),
            RgbColor(144, 224, 239),
            RgbColor(86, 207, 225),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(4, 24, 36),
            RgbColor(32, 227, 178),
            RgbColor(0, 180, 216),
        ],
    },
    // 19. deep-forest: Deep Forest
    ColorSchemePreset {
        id: "deep-forest",
        display_name: "Deep Forest",
        default_fg: RgbColor(212, 238, 216),
        default_bg: RgbColor(15, 32, 22),
        selection_bg: RgbColor(35, 71, 49),
        palette: [
            RgbColor(58, 85, 68),
            RgbColor(224, 108, 117),
            RgbColor(126, 198, 141),
            RgbColor(216, 178, 110),
            RgbColor(93, 183, 155),
            RgbColor(179, 146, 211),
            RgbColor(136, 212, 158),
            RgbColor(232, 245, 233),
            RgbColor(61, 99, 74),
            RgbColor(229, 115, 115),
            RgbColor(155, 226, 170),
            RgbColor(230, 200, 139),
            RgbColor(110, 202, 176),
            RgbColor(196, 165, 230),
            RgbColor(163, 231, 183),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(15, 32, 22),
            RgbColor(126, 198, 141),
            RgbColor(216, 178, 110),
        ],
    },
    // 20. cosmic-nebula: Cosmic Nebula
    ColorSchemePreset {
        id: "cosmic-nebula",
        display_name: "Cosmic Nebula",
        default_fg: RgbColor(232, 224, 255),
        default_bg: RgbColor(10, 8, 23),
        selection_bg: RgbColor(53, 38, 92),
        palette: [
            RgbColor(71, 65, 94),
            RgbColor(255, 51, 102),
            RgbColor(0, 245, 212),
            RgbColor(255, 190, 11),
            RgbColor(123, 44, 191),
            RgbColor(247, 37, 133),
            RgbColor(76, 201, 240),
            RgbColor(248, 247, 255),
            RgbColor(84, 74, 118),
            RgbColor(255, 84, 128),
            RgbColor(56, 248, 223),
            RgbColor(255, 208, 67),
            RgbColor(157, 78, 221),
            RgbColor(249, 74, 154),
            RgbColor(112, 214, 255),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(10, 8, 23),
            RgbColor(247, 37, 133),
            RgbColor(0, 245, 212),
        ],
    },
    // 21. uji-matcha: Uji Matcha
    ColorSchemePreset {
        id: "uji-matcha",
        display_name: "Uji Matcha",
        default_fg: RgbColor(226, 223, 206),
        default_bg: RgbColor(27, 33, 23),
        selection_bg: RgbColor(59, 74, 50),
        palette: [
            RgbColor(76, 83, 68),
            RgbColor(192, 92, 90),
            RgbColor(135, 169, 107),
            RgbColor(212, 180, 122),
            RgbColor(111, 143, 114),
            RgbColor(163, 122, 154),
            RgbColor(138, 154, 106),
            RgbColor(238, 232, 213),
            RgbColor(83, 97, 73),
            RgbColor(210, 115, 113),
            RgbColor(158, 188, 130),
            RgbColor(224, 197, 148),
            RgbColor(132, 164, 135),
            RgbColor(181, 143, 171),
            RgbColor(158, 175, 126),
            RgbColor(250, 248, 242),
        ],
        preview_dots: [
            RgbColor(27, 33, 23),
            RgbColor(135, 169, 107),
            RgbColor(212, 180, 122),
        ],
    },
    // 22. catppuccin-mocha: Catppuccin Mocha
    ColorSchemePreset {
        id: "catppuccin-mocha",
        display_name: "Catppuccin Mocha",
        default_fg: RgbColor(205, 214, 244),
        default_bg: RgbColor(30, 30, 46),
        selection_bg: RgbColor(88, 91, 112),
        palette: [
            RgbColor(77, 80, 99),
            RgbColor(243, 139, 168),
            RgbColor(166, 227, 161),
            RgbColor(249, 226, 175),
            RgbColor(137, 180, 250),
            RgbColor(245, 194, 231),
            RgbColor(148, 226, 213),
            RgbColor(186, 194, 222),
            RgbColor(89, 92, 113),
            RgbColor(243, 139, 168),
            RgbColor(166, 227, 161),
            RgbColor(249, 226, 175),
            RgbColor(137, 180, 250),
            RgbColor(203, 166, 247),
            RgbColor(137, 220, 235),
            RgbColor(166, 173, 200),
        ],
        preview_dots: [
            RgbColor(30, 30, 46),
            RgbColor(137, 180, 250),
            RgbColor(245, 194, 231),
        ],
    },
    // 23. catppuccin-latte: Catppuccin Latte
    ColorSchemePreset {
        id: "catppuccin-latte",
        display_name: "Catppuccin Latte",
        default_fg: RgbColor(76, 79, 105),
        default_bg: RgbColor(239, 241, 245),
        selection_bg: RgbColor(188, 192, 204),
        palette: [
            RgbColor(92, 95, 119),
            RgbColor(210, 15, 57),
            RgbColor(64, 160, 43),
            RgbColor(223, 142, 29),
            RgbColor(30, 102, 245),
            RgbColor(234, 118, 203),
            RgbColor(23, 146, 153),
            RgbColor(150, 154, 171),
            RgbColor(108, 111, 133),
            RgbColor(210, 15, 57),
            RgbColor(64, 160, 43),
            RgbColor(223, 142, 29),
            RgbColor(30, 102, 245),
            RgbColor(136, 57, 239),
            RgbColor(4, 165, 229),
            RgbColor(166, 169, 184),
        ],
        preview_dots: [
            RgbColor(239, 241, 245),
            RgbColor(30, 102, 245),
            RgbColor(234, 118, 203),
        ],
    },
    // 24. rose-pine: Rosé Pine
    ColorSchemePreset {
        id: "rose-pine",
        display_name: "Rosé Pine",
        default_fg: RgbColor(224, 222, 244),
        default_bg: RgbColor(25, 23, 36),
        selection_bg: RgbColor(64, 61, 82),
        palette: [
            RgbColor(77, 74, 97),
            RgbColor(235, 111, 146),
            RgbColor(49, 116, 143),
            RgbColor(246, 193, 119),
            RgbColor(156, 207, 216),
            RgbColor(196, 167, 231),
            RgbColor(235, 188, 186),
            RgbColor(224, 222, 244),
            RgbColor(110, 106, 134),
            RgbColor(235, 111, 146),
            RgbColor(49, 116, 143),
            RgbColor(246, 193, 119),
            RgbColor(156, 207, 216),
            RgbColor(196, 167, 231),
            RgbColor(235, 188, 186),
            RgbColor(224, 222, 244),
        ],
        preview_dots: [
            RgbColor(25, 23, 36),
            RgbColor(235, 111, 146),
            RgbColor(156, 207, 216),
        ],
    },
    // 25. tokyo-night: Tokyo Night
    ColorSchemePreset {
        id: "tokyo-night",
        display_name: "Tokyo Night",
        default_fg: RgbColor(169, 177, 214),
        default_bg: RgbColor(26, 27, 38),
        selection_bg: RgbColor(51, 70, 124),
        palette: [
            RgbColor(74, 78, 96),
            RgbColor(247, 118, 142),
            RgbColor(158, 206, 106),
            RgbColor(224, 175, 104),
            RgbColor(122, 162, 247),
            RgbColor(187, 154, 247),
            RgbColor(125, 207, 255),
            RgbColor(169, 177, 214),
            RgbColor(82, 89, 122),
            RgbColor(247, 118, 142),
            RgbColor(158, 206, 106),
            RgbColor(224, 175, 104),
            RgbColor(122, 162, 247),
            RgbColor(187, 154, 247),
            RgbColor(125, 207, 255),
            RgbColor(192, 202, 245),
        ],
        preview_dots: [
            RgbColor(26, 27, 38),
            RgbColor(122, 162, 247),
            RgbColor(187, 154, 247),
        ],
    },
    // 26. kanagawa-wave: Kanagawa Wave
    ColorSchemePreset {
        id: "kanagawa-wave",
        display_name: "Kanagawa Wave",
        default_fg: RgbColor(220, 215, 186),
        default_bg: RgbColor(31, 31, 40),
        selection_bg: RgbColor(45, 79, 103),
        palette: [
            RgbColor(84, 80, 82),
            RgbColor(195, 64, 67),
            RgbColor(118, 148, 106),
            RgbColor(192, 163, 110),
            RgbColor(126, 156, 216),
            RgbColor(149, 127, 184),
            RgbColor(106, 149, 137),
            RgbColor(200, 192, 147),
            RgbColor(114, 113, 105),
            RgbColor(232, 36, 36),
            RgbColor(152, 187, 108),
            RgbColor(230, 195, 132),
            RgbColor(127, 180, 202),
            RgbColor(147, 138, 169),
            RgbColor(122, 168, 159),
            RgbColor(220, 215, 186),
        ],
        preview_dots: [
            RgbColor(31, 31, 40),
            RgbColor(126, 156, 216),
            RgbColor(149, 127, 184),
        ],
    },
    // 27. synthwave-84: Synthwave '84
    ColorSchemePreset {
        id: "synthwave-84",
        display_name: "Synthwave '84",
        default_fg: RgbColor(255, 255, 255),
        default_bg: RgbColor(38, 35, 53),
        selection_bg: RgbColor(97, 77, 133),
        palette: [
            RgbColor(87, 85, 98),
            RgbColor(254, 68, 80),
            RgbColor(114, 241, 184),
            RgbColor(254, 222, 93),
            RgbColor(3, 237, 249),
            RgbColor(255, 126, 219),
            RgbColor(54, 249, 246),
            RgbColor(255, 255, 255),
            RgbColor(107, 89, 141),
            RgbColor(254, 68, 80),
            RgbColor(114, 241, 184),
            RgbColor(254, 222, 93),
            RgbColor(3, 237, 249),
            RgbColor(255, 126, 219),
            RgbColor(54, 249, 246),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(38, 35, 53),
            RgbColor(255, 126, 219),
            RgbColor(3, 237, 249),
        ],
    },
    // 28. christmas-dark: cozy evergreen & holly red dark theme
    ColorSchemePreset {
        id: "christmas-dark",
        display_name: "Christmas Dark",
        default_fg: RgbColor(234, 230, 223),
        default_bg: RgbColor(15, 26, 20),
        selection_bg: RgbColor(99, 34, 41),
        palette: [
            RgbColor(67, 87, 75),
            RgbColor(235, 91, 99),
            RgbColor(74, 194, 125),
            RgbColor(232, 185, 72),
            RgbColor(92, 156, 230),
            RgbColor(201, 109, 216),
            RgbColor(72, 191, 194),
            RgbColor(212, 207, 199),
            RgbColor(106, 127, 114),
            RgbColor(255, 125, 133),
            RgbColor(114, 224, 158),
            RgbColor(255, 214, 110),
            RgbColor(130, 183, 255),
            RgbColor(224, 142, 235),
            RgbColor(115, 220, 224),
            RgbColor(255, 255, 255),
        ],
        preview_dots: [
            RgbColor(15, 26, 20),
            RgbColor(235, 91, 99),
            RgbColor(74, 194, 125),
        ],
    },
    // 29. christmas-light: soft sage snow & holly red light theme
    ColorSchemePreset {
        id: "christmas-light",
        display_name: "Christmas Light",
        default_fg: RgbColor(23, 33, 26),
        default_bg: RgbColor(228, 235, 226),
        selection_bg: RgbColor(229, 198, 201),
        palette: [
            RgbColor(38, 48, 41),
            RgbColor(179, 30, 40),
            RgbColor(18, 105, 57),
            RgbColor(138, 91, 0),
            RgbColor(24, 84, 153),
            RgbColor(128, 40, 143),
            RgbColor(12, 107, 110),
            RgbColor(77, 87, 79),
            RgbColor(78, 92, 82),
            RgbColor(207, 45, 56),
            RgbColor(26, 133, 74),
            RgbColor(166, 110, 0),
            RgbColor(36, 107, 184),
            RgbColor(156, 53, 173),
            RgbColor(18, 133, 136),
            RgbColor(108, 120, 111),
        ],
        preview_dots: [
            RgbColor(228, 235, 226),
            RgbColor(179, 30, 40),
            RgbColor(18, 105, 57),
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
        assert_eq!(schemes.len(), 29);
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
            "retro-8bit",
            "green-crt",
            "amber-crt",
            "mono-crt",
            "sweet-sakura",
            "clear-sky",
            "deep-ocean",
            "deep-forest",
            "cosmic-nebula",
            "uji-matcha",
            "catppuccin-mocha",
            "catppuccin-latte",
            "rose-pine",
            "tokyo-night",
            "kanagawa-wave",
            "synthwave-84",
            "christmas-dark",
            "christmas-light",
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
    fn new_12_schemes_registered_and_valid() {
        let new_ids = [
            "sweet-sakura",
            "clear-sky",
            "deep-ocean",
            "deep-forest",
            "cosmic-nebula",
            "uji-matcha",
            "catppuccin-mocha",
            "catppuccin-latte",
            "rose-pine",
            "tokyo-night",
            "kanagawa-wave",
            "synthwave-84",
            "christmas-dark",
            "christmas-light",
        ];

        for id in new_ids {
            let scheme = find_color_scheme(id).unwrap_or_else(|| panic!("missing new scheme {id}"));
            assert_eq!(scheme.id, id);
            assert!(!scheme.display_name.is_empty());
            assert_eq!(scheme.palette.len(), 16);
            assert_eq!(scheme.preview_dots.len(), 3);
        }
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

    #[test]
    fn retro_8bit_scheme_uses_only_pure_digital_8_colors() {
        let scheme = find_color_scheme("retro-8bit").expect("retro-8bit preset must exist");
        let is_pure_8bit = |c: RgbColor| {
            (c.0 == 0x00 || c.0 == 0xFF)
                && (c.1 == 0x00 || c.1 == 0xFF)
                && (c.2 == 0x00 || c.2 == 0xFF)
        };
        assert!(is_pure_8bit(scheme.default_fg), "default_fg not pure 8-bit");
        assert!(is_pure_8bit(scheme.default_bg), "default_bg not pure 8-bit");
        assert!(
            is_pure_8bit(scheme.selection_bg),
            "selection_bg not pure 8-bit"
        );
        for (i, c) in scheme.palette.iter().copied().enumerate() {
            assert!(is_pure_8bit(c), "ANSI slot {i} not pure 8-bit: {c:?}");
        }
        for (i, c) in scheme.preview_dots.iter().copied().enumerate() {
            assert!(is_pure_8bit(c), "preview_dot {i} not pure 8-bit: {c:?}");
        }
    }

    #[test]
    fn repaired_schemes_contrast_properties() {
        let find = |id: &str| find_color_scheme(id).unwrap_or_else(|| panic!("missing {id}"));

        // 1. noriba-dark
        let s = find("noriba-dark");
        assert_eq!(s.default_bg, RgbColor(24, 24, 24));
        assert_eq!(s.default_fg, RgbColor(220, 220, 220));
        assert_eq!(s.palette[0], RgbColor(78, 78, 78));
        assert_eq!(s.palette[4], RgbColor(59, 142, 234));

        // 2. noriba-light
        let s = find("noriba-light");
        assert_eq!(s.default_bg, RgbColor(248, 249, 250));
        assert_eq!(s.default_fg, RgbColor(33, 37, 41));
        assert_eq!(s.palette[11], RgbColor(156, 124, 0));
        assert_eq!(s.palette[15], RgbColor(85, 90, 96));

        // 3. campbell
        let s = find("campbell");
        assert_eq!(s.default_bg, RgbColor(12, 12, 12));
        assert_eq!(s.default_fg, RgbColor(204, 204, 204));
        assert_eq!(s.palette[0], RgbColor(74, 74, 74));
        assert_eq!(s.palette[4], RgbColor(40, 96, 230));

        // 4. campbell-powershell
        let s = find("campbell-powershell");
        assert_eq!(s.default_bg, RgbColor(1, 36, 86));
        assert_eq!(s.default_fg, RgbColor(204, 204, 204));
        assert_eq!(s.palette[0], RgbColor(58, 92, 142));
        assert_eq!(s.palette[4], RgbColor(56, 159, 255));
        assert_eq!(s.palette[5], RgbColor(198, 72, 216));

        // 5. one-half-dark
        let s = find("one-half-dark");
        assert_eq!(s.default_bg, RgbColor(40, 44, 52));
        assert_eq!(s.default_fg, RgbColor(220, 223, 228));
        assert_eq!(s.palette[0], RgbColor(92, 99, 112));

        // 6. one-half-light
        let s = find("one-half-light");
        assert_eq!(s.default_bg, RgbColor(250, 250, 250));
        assert_eq!(s.default_fg, RgbColor(56, 58, 66));
        assert_eq!(s.palette[7], RgbColor(106, 108, 118));
        assert_eq!(s.palette[10], RgbColor(64, 138, 63));
        assert_eq!(s.palette[11], RgbColor(168, 113, 0));
        assert_eq!(s.palette[14], RgbColor(9, 151, 179));
        assert_eq!(s.palette[15], RgbColor(56, 58, 66));

        // 7. nord
        let s = find("nord");
        assert_eq!(s.default_bg, RgbColor(46, 52, 64));
        assert_eq!(s.default_fg, RgbColor(216, 222, 233));
        assert_eq!(s.palette[0], RgbColor(86, 99, 126));
        assert_eq!(s.palette[8], RgbColor(102, 117, 148));

        // 8. dracula
        let s = find("dracula");
        assert_eq!(s.default_bg, RgbColor(40, 42, 54));
        assert_eq!(s.default_fg, RgbColor(248, 248, 242));
        assert_eq!(s.palette[0], RgbColor(98, 114, 164));

        // 9. solarized-dark
        let s = find("solarized-dark");
        assert_eq!(s.default_bg, RgbColor(0, 43, 54));
        assert_eq!(s.default_fg, RgbColor(131, 148, 150));
        assert_eq!(s.palette[0], RgbColor(44, 100, 117));
        assert_eq!(s.palette[8], RgbColor(88, 110, 117));

        // 10. solarized-light
        let s = find("solarized-light");
        assert_eq!(s.default_bg, RgbColor(253, 246, 227));
        assert_eq!(s.default_fg, RgbColor(101, 123, 131));
        assert_eq!(s.palette[0], RgbColor(101, 123, 131));
        assert_eq!(s.palette[8], RgbColor(131, 148, 150));

        // 11. monokai
        let s = find("monokai");
        assert_eq!(s.default_bg, RgbColor(39, 40, 34));
        assert_eq!(s.default_fg, RgbColor(248, 248, 242));
        assert_eq!(s.palette[0], RgbColor(117, 113, 94));

        // 12. retro-8bit
        let s = find("retro-8bit");
        assert_eq!(s.default_bg, RgbColor(0, 0, 0));
        assert_eq!(s.default_fg, RgbColor(255, 255, 255));
        assert_eq!(s.palette[0], RgbColor(0, 255, 255));

        // 13. green-crt
        let s = find("green-crt");
        assert_eq!(s.palette[0], RgbColor(38, 107, 45));

        // 14. amber-crt
        let s = find("amber-crt");
        assert_eq!(s.palette[0], RgbColor(110, 61, 13));

        // 15. mono-crt
        let s = find("mono-crt");
        assert_eq!(s.palette[0], RgbColor(72, 84, 102));
    }
}
