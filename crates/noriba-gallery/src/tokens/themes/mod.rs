//! v0.5.3 / v0.5.20: the 24 app themes (12 concepts × Light / Dark). Each
//! concept file holds a Light and a Dark `ThemeCore`; `ThemeCore::finish`
//! fills the fields that follow fixed rules.

mod amber_crt;
mod cool;
mod cute;
mod eightbit;
mod green_crt;
mod meadow;
mod mono_crt;
mod mountain;
mod ocean;
mod pop;
mod pro;
mod sky;

use noriba_config::{AppTheme, ThemeConcept, ThemeMode};

use crate::tokens::palette::{Palette, Rgb};

/// The 24 per-theme colors of spec §3.3.
pub(super) struct ThemeCore {
    pub canvas: Rgb,
    pub surface: Rgb,
    pub surface_subtle: Rgb,
    pub surface_secondary_subtle: Rgb,
    pub primary: Rgb,
    pub primary_soft: Rgb,
    pub on_primary: Rgb,
    pub on_primary_soft: Rgb,
    pub secondary: Rgb,
    pub secondary_soft: Rgb,
    pub tertiary: Rgb,
    pub on_surface: Rgb,
    pub on_surface_variant: Rgb,
    pub outline: Rgb,
    pub outline_variant: Rgb,
    pub terminal_bg: Rgb,
    pub terminal_header: Rgb,
    pub terminal_border: Rgb,
    pub terminal_fg: Rgb,
    pub terminal_accent_1: Rgb,
    pub terminal_accent_2: Rgb,
    pub attention: Rgb,
    pub attention_soft: Rgb,
    pub danger: Rgb,
    /// Dot colors of the unified status marks (#158), tuned per theme to
    /// read at 3:1 on every dot surface.
    pub status_running: Rgb,
    pub status_success: Rgb,
    pub status_failed: Rgb,
    /// Overrides for the same four colors on the dark `terminal_header`
    /// (`None` = the base value already reads there).
    pub status_running_on_header: Option<Rgb>,
    pub status_success_on_header: Option<Rgb>,
    pub status_failed_on_header: Option<Rgb>,
    pub attention_on_header: Option<Rgb>,
}

impl ThemeCore {
    /// The full palette: the remaining fields follow spec §3.2.
    const fn finish(self, mode: ThemeMode) -> Palette {
        let on_danger = if self.danger.r == 0xFF && self.danger.g == 0x00 && self.danger.b == 0x00 {
            Rgb::new(0x00, 0x00, 0x00)
        } else {
            match mode {
                ThemeMode::Light => Rgb::new(0xFF, 0xFF, 0xFF),
                ThemeMode::Dark => Rgb::new(0x1F, 0x0A, 0x0A),
            }
        };
        Palette {
            canvas: self.canvas,
            surface: self.surface,
            surface_subtle: self.surface_subtle,
            surface_secondary_subtle: self.surface_secondary_subtle,
            primary: self.primary,
            primary_soft: self.primary_soft,
            on_primary_soft: self.on_primary_soft,
            secondary: self.secondary,
            secondary_soft: self.secondary_soft,
            tertiary: self.tertiary,
            on_surface: self.on_surface,
            on_surface_variant: self.on_surface_variant,
            outline: self.outline,
            outline_variant: self.outline_variant,
            terminal_bg: self.terminal_bg,
            terminal_header: self.terminal_header,
            terminal_border: self.terminal_border,
            terminal_fg: self.terminal_fg,
            terminal_accent_1: self.terminal_accent_1,
            terminal_accent_2: self.terminal_accent_2,
            error: self.danger,
            danger: self.danger,
            attention: self.attention,
            attention_soft: self.attention_soft,
            on_primary: self.on_primary,
            on_danger,
            scrim: Rgb::new(0x00, 0x00, 0x00),
            bell_flash: Rgb::new(0xFF, 0xFF, 0xFF),
            status_running: self.status_running,
            status_success: self.status_success,
            status_failed: self.status_failed,
            status_running_on_header: match self.status_running_on_header {
                Some(c) => c,
                None => self.status_running,
            },
            status_success_on_header: match self.status_success_on_header {
                Some(c) => c,
                None => self.status_success,
            },
            status_failed_on_header: match self.status_failed_on_header {
                Some(c) => c,
                None => self.status_failed,
            },
            attention_on_header: match self.attention_on_header {
                Some(c) => c,
                None => self.attention,
            },
            shadow_primary: self.primary,
            shadow_secondary: self.secondary,
        }
    }
}

impl Palette {
    /// The palette of one of the 24 app themes (spec §3.4).
    pub fn for_theme(theme: AppTheme) -> Palette {
        use ThemeConcept as C;
        use ThemeMode as M;
        let core = match (theme.concept, theme.mode) {
            (C::Sky, M::Light) => sky::LIGHT,
            (C::Sky, M::Dark) => sky::DARK,
            (C::Ocean, M::Light) => ocean::LIGHT,
            (C::Ocean, M::Dark) => ocean::DARK,
            (C::Mountain, M::Light) => mountain::LIGHT,
            (C::Mountain, M::Dark) => mountain::DARK,
            (C::Meadow, M::Light) => meadow::LIGHT,
            (C::Meadow, M::Dark) => meadow::DARK,
            (C::Cute, M::Light) => cute::LIGHT,
            (C::Cute, M::Dark) => cute::DARK,
            (C::Cool, M::Light) => cool::LIGHT,
            (C::Cool, M::Dark) => cool::DARK,
            (C::Pro, M::Light) => pro::LIGHT,
            (C::Pro, M::Dark) => pro::DARK,
            (C::Pop, M::Light) => pop::LIGHT,
            (C::Pop, M::Dark) => pop::DARK,
            (C::EightBit, M::Light) => eightbit::LIGHT,
            (C::EightBit, M::Dark) => eightbit::DARK,
            (C::GreenCrt, M::Light) => green_crt::LIGHT,
            (C::GreenCrt, M::Dark) => green_crt::DARK,
            (C::AmberCrt, M::Light) => amber_crt::LIGHT,
            (C::AmberCrt, M::Dark) => amber_crt::DARK,
            (C::MonoCrt, M::Light) => mono_crt::LIGHT,
            (C::MonoCrt, M::Dark) => mono_crt::DARK,
        };
        core.finish(theme.mode)
    }

    /// Convenience helper: the `cool-dark` palette.
    pub fn cool_dark() -> Palette {
        Self::for_theme(noriba_config::AppTheme {
            concept: noriba_config::ThemeConcept::Cool,
            mode: noriba_config::ThemeMode::Dark,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_config::{AppTheme, ThemeConcept, ThemeMode};

    fn all() -> Vec<(AppTheme, Palette)> {
        ThemeConcept::ALL
            .into_iter()
            .flat_map(|concept| {
                [ThemeMode::Light, ThemeMode::Dark].map(|mode| {
                    let t = AppTheme { concept, mode };
                    (t, Palette::for_theme(t))
                })
            })
            .collect()
    }

    /// WCAG 2.x relative luminance.
    fn luminance(c: Rgb) -> f64 {
        let ch = |v: u8| {
            let s = v as f64 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b)
    }

    fn contrast(a: Rgb, b: Rgb) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn status_colors_and_attention_read_on_every_dot_surface() {
        for (theme, p) in all() {
            for (name, c, tint) in [
                (
                    "status_running",
                    p.status_running,
                    p.status_running.over(p.surface, 0.15),
                ),
                (
                    "status_success",
                    p.status_success,
                    p.status_success.over(p.surface, 0.15),
                ),
                (
                    "status_failed",
                    p.status_failed,
                    p.status_failed.over(p.surface, 0.15),
                ),
                ("attention", p.attention, p.attention_soft),
            ] {
                for (bg_name, bg) in [
                    ("surface", p.surface),
                    ("surface_subtle", p.surface_subtle),
                    ("surface_secondary_subtle", p.surface_secondary_subtle),
                    ("own tint", tint),
                ] {
                    assert!(
                        contrast(c, bg) >= 3.0,
                        "{theme:?} {name}/{bg_name} = {:.2}",
                        contrast(c, bg)
                    );
                }
            }
            for (name, c) in [
                ("status_running_on_header", p.status_running_on_header),
                ("status_success_on_header", p.status_success_on_header),
                ("status_failed_on_header", p.status_failed_on_header),
                ("attention_on_header", p.attention_on_header),
            ] {
                assert!(
                    contrast(c, p.terminal_header) >= 3.0,
                    "{theme:?} {name}/terminal_header = {:.2}",
                    contrast(c, p.terminal_header)
                );
            }
        }
    }

    #[test]
    fn status_colors_differ_per_theme() {
        use std::collections::HashSet;
        let themes = all();
        assert_eq!(themes.len(), 24);
        type Token = (&'static str, fn(&Palette) -> Rgb);
        let tokens: [Token; 3] = [
            ("status_running", |p| p.status_running),
            ("status_success", |p| p.status_success),
            ("status_failed", |p| p.status_failed),
        ];
        // No status token is one value shared by every theme.
        for (name, token) in tokens {
            let distinct: HashSet<Rgb> = themes.iter().map(|(_, p)| token(p)).collect();
            assert!(distinct.len() > 1, "{name}: every theme shares one value");
        }
        // The Light and Dark themes of a concept differ in their status colors.
        for concept in ThemeConcept::ALL {
            let [light, dark] = [ThemeMode::Light, ThemeMode::Dark]
                .map(|mode| Palette::for_theme(AppTheme { concept, mode }));
            assert!(
                tokens
                    .iter()
                    .any(|(_, token)| token(&light) != token(&dark)),
                "{concept:?}: Light and Dark share all three status colors"
            );
        }
    }

    #[test]
    fn every_theme_meets_the_contrast_rules() {
        let mut failures = Vec::new();
        for (t, p) in all() {
            let pairs: [(&str, Rgb, Rgb, f64); 22] = [
                ("on_surface/canvas", p.on_surface, p.canvas, 4.5),
                ("on_surface/surface", p.on_surface, p.surface, 4.5),
                (
                    "on_surface/surface_subtle",
                    p.on_surface,
                    p.surface_subtle,
                    4.5,
                ),
                (
                    "on_surface_variant/canvas",
                    p.on_surface_variant,
                    p.canvas,
                    4.5,
                ),
                (
                    "on_surface_variant/surface",
                    p.on_surface_variant,
                    p.surface,
                    4.5,
                ),
                ("on_primary/primary", p.on_primary, p.primary, 4.5),
                (
                    "on_primary_soft/primary_soft",
                    p.on_primary_soft,
                    p.primary_soft,
                    4.5,
                ),
                (
                    "on_primary_soft/surface_secondary_subtle",
                    p.on_primary_soft,
                    p.surface_secondary_subtle,
                    4.5,
                ),
                (
                    "on_surface_variant/surface_secondary_subtle",
                    p.on_surface_variant,
                    p.surface_secondary_subtle,
                    3.0,
                ),
                ("secondary_soft/surface", p.secondary_soft, p.surface, 3.0),
                (
                    "secondary_soft/surface_secondary_subtle",
                    p.secondary_soft,
                    p.surface_secondary_subtle,
                    2.5,
                ),
                (
                    "terminal_fg/terminal_header",
                    p.terminal_fg,
                    p.terminal_header,
                    4.5,
                ),
                ("terminal_fg/terminal_bg", p.terminal_fg, p.terminal_bg, 4.5),
                (
                    "terminal_accent_1/terminal_header",
                    p.terminal_accent_1,
                    p.terminal_header,
                    4.5,
                ),
                (
                    "attention/attention_soft",
                    p.attention,
                    p.attention_soft,
                    3.0,
                ),
                ("attention/surface", p.attention, p.surface, 3.0),
                ("outline/surface", p.outline, p.surface, 3.0),
                ("primary/surface", p.primary, p.surface, 3.0),
                ("danger/surface", p.danger, p.surface, 3.0),
                ("on_danger/danger", p.on_danger, p.danger, 4.5),
                (
                    "status_running_on_header/terminal_header",
                    p.status_running_on_header,
                    p.terminal_header,
                    3.0,
                ),
                (
                    "status_success_on_header/terminal_header",
                    p.status_success_on_header,
                    p.terminal_header,
                    3.0,
                ),
            ];
            for (name, fg, bg, min) in pairs {
                let r = contrast(fg, bg);
                if r < min {
                    failures.push(format!(
                        "{}-{} {name}: {r:.2} < {min}",
                        t.concept.id(),
                        t.mode.id()
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "contrast failures:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn the_16_palettes_are_all_different() {
        let all = all();
        for (i, (ta, pa)) in all.iter().enumerate() {
            for (tb, pb) in &all[i + 1..] {
                assert_ne!(pa, pb, "{ta:?} and {tb:?} share a palette");
            }
        }
    }

    #[test]
    fn danger_is_red_family() {
        for (theme, p) in all() {
            let (r, g, b) = (p.danger.r, p.danger.g, p.danger.b);
            assert!(
                r > 0x80 && r > g && r > b,
                "{theme:?} danger {r:02X}{g:02X}{b:02X} is not red"
            );
        }
    }

    #[test]
    fn finish_follows_the_fixed_rules() {
        let light = Palette::for_theme(AppTheme {
            concept: ThemeConcept::Sky,
            mode: ThemeMode::Light,
        });
        let dark = Palette::for_theme(AppTheme {
            concept: ThemeConcept::Sky,
            mode: ThemeMode::Dark,
        });
        assert_eq!(light.on_danger, Rgb::new(0xFF, 0xFF, 0xFF));
        assert_eq!(dark.on_danger, Rgb::new(0x1F, 0x0A, 0x0A));
        assert_eq!(light.error, light.danger);
        assert_eq!(light.shadow_primary, light.primary);
        assert_eq!(dark.shadow_secondary, dark.secondary);
        assert_eq!(dark.scrim, Rgb::new(0, 0, 0));
        assert_eq!(dark.bell_flash, Rgb::new(0xFF, 0xFF, 0xFF));
    }

    #[test]
    fn eightbit_themes_use_only_pure_digital_8_colors() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let p = Palette::for_theme(AppTheme {
                concept: ThemeConcept::EightBit,
                mode,
            });
            let core_colors = [
                ("canvas", p.canvas),
                ("surface", p.surface),
                ("surface_subtle", p.surface_subtle),
                ("surface_secondary_subtle", p.surface_secondary_subtle),
                ("primary", p.primary),
                ("primary_soft", p.primary_soft),
                ("on_primary", p.on_primary),
                ("on_primary_soft", p.on_primary_soft),
                ("secondary", p.secondary),
                ("secondary_soft", p.secondary_soft),
                ("tertiary", p.tertiary),
                ("on_surface", p.on_surface),
                ("on_surface_variant", p.on_surface_variant),
                ("outline", p.outline),
                ("outline_variant", p.outline_variant),
                ("terminal_bg", p.terminal_bg),
                ("terminal_header", p.terminal_header),
                ("terminal_border", p.terminal_border),
                ("terminal_fg", p.terminal_fg),
                ("terminal_accent_1", p.terminal_accent_1),
                ("terminal_accent_2", p.terminal_accent_2),
                ("attention", p.attention),
                ("attention_soft", p.attention_soft),
                ("danger", p.danger),
                ("on_danger", p.on_danger),
            ];
            for (name, c) in core_colors {
                for ch in [c.r, c.g, c.b] {
                    assert!(
                        ch == 0x00 || ch == 0xFF,
                        "eightbit-{:?} {name} has non-digital channel {ch:02X}",
                        mode
                    );
                }
            }
        }
    }
}
