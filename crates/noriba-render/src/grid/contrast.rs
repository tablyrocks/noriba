//! WCAG 2 contrast for the colours the grid painter derives from the
//! colour scheme (v0.5.9): the IME target clause and selected text.

use noriba_config::{RgbColor, ThemeConfig};

use crate::Color;

/// Opaque white / black, the scheme-independent text candidates.
pub(crate) const WHITE: Color = Color::rgba(1.0, 1.0, 1.0, 1.0);
pub(crate) const BLACK: Color = Color::rgba(0.0, 0.0, 0.0, 1.0);

/// WCAG AA for body text: the floor for the target clause's text and for
/// selected text.
pub const MIN_TEXT_CONTRAST: f32 = 4.5;

/// How far the target clause's fill must stand off the terminal
/// background before the bright blue is considered instead.
pub(crate) const MIN_TARGET_BG_CONTRAST: f32 = 2.0;

/// WCAG 2 relative luminance of an sRGB colour (alpha ignored).
fn relative_luminance(c: Color) -> f32 {
    fn channel(v: f32) -> f32 {
        if v <= 0.039_28 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
}

/// WCAG 2 contrast ratio, 1.0 ..= 21.0, symmetric in its arguments.
pub fn contrast_ratio(a: Color, b: Color) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// The most readable of `default_fg`, `default_bg`, white and black on
/// `bg`; an exact tie keeps the earlier candidate.
pub(crate) fn text_on(bg: Color, default_fg: Color, default_bg: Color) -> Color {
    let mut best = default_fg;
    let mut best_ratio = contrast_ratio(default_fg, bg);
    for candidate in [default_bg, WHITE, BLACK] {
        let ratio = contrast_ratio(candidate, bg);
        if ratio > best_ratio {
            best = candidate;
            best_ratio = ratio;
        }
    }
    best
}

/// The target clause's fill: the scheme's ANSI blue, or — when that blue
/// all but disappears into the terminal background — whichever of it and
/// the bright blue stands off the background more (spec §1.2).
pub(crate) fn composition_target_bg(blue: Color, bright_blue: Color, default_bg: Color) -> Color {
    let blue_ratio = contrast_ratio(blue, default_bg);
    if blue_ratio >= MIN_TARGET_BG_CONTRAST || contrast_ratio(bright_blue, default_bg) <= blue_ratio
    {
        blue
    } else {
        bright_blue
    }
}

/// A selected glyph's colour: `fg` itself when it is readable on the
/// selection fill, `fallback` otherwise (spec §1.4).
pub fn selection_text(fg: Color, selection_bg: Color, fallback: Color) -> Color {
    if contrast_ratio(fg, selection_bg) >= MIN_TEXT_CONTRAST {
        fg
    } else {
        fallback
    }
}

fn rgb(c: RgbColor) -> Color {
    Color::from_rgb8(c.0, c.1, c.2)
}

/// The IME target clause's `(fill, text)` colours for `theme`.
pub fn composition_target_colors(theme: &ThemeConfig) -> (Color, Color) {
    let default_bg = rgb(theme.default_bg);
    let fill = composition_target_bg(rgb(theme.palette[4]), rgb(theme.palette[12]), default_bg);
    (fill, text_on(fill, rgb(theme.default_fg), default_bg))
}

/// The colour selected text falls back to when its own colour is
/// unreadable on `theme.selection_bg`.
pub fn selection_fallback_text(theme: &ThemeConfig) -> Color {
    text_on(
        rgb(theme.selection_bg),
        rgb(theme.default_fg),
        rgb(theme.default_bg),
    )
}

#[cfg(test)]
mod tests {
    // `super::*` also brings in the module's private `rgb` helper.
    use super::*;

    #[test]
    fn white_on_black_is_21_and_a_colour_on_itself_is_1() {
        assert!((contrast_ratio(WHITE, BLACK) - 21.0).abs() < 1e-3);
        assert!((contrast_ratio(BLACK, WHITE) - 21.0).abs() < 1e-3);
        let grey = Color::from_rgb8(128, 128, 128);
        assert!((contrast_ratio(grey, grey) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn text_on_picks_the_most_contrasting_candidate_and_prefers_the_earlier_on_ties() {
        let fg = Color::from_rgb8(204, 204, 204);
        let bg = Color::from_rgb8(12, 12, 12);
        // Campbell's opaque white selection: black wins.
        assert_eq!(text_on(WHITE, fg, bg), BLACK);
        // Campbell's ANSI blue: white wins.
        assert_eq!(text_on(Color::from_rgb8(0, 55, 218), fg, bg), WHITE);
        // A tie keeps the earlier candidate (default_fg before white).
        assert_eq!(text_on(BLACK, WHITE, BLACK), WHITE);
    }

    #[test]
    fn the_target_fill_is_ansi_blue_unless_it_vanishes_into_the_background() {
        let blue = Color::from_rgb8(0, 55, 218);
        let bright = Color::from_rgb8(59, 120, 255);
        // Campbell: 2.38 : 1 against (12, 12, 12) is enough.
        assert_eq!(
            composition_target_bg(blue, bright, Color::from_rgb8(12, 12, 12)),
            blue
        );
        // noriba Dark: (0, 0, 170) on (24, 24, 24) is about 1.1 : 1.
        let navy = Color::from_rgb8(0, 0, 170);
        let light_blue = Color::from_rgb8(85, 85, 255);
        assert_eq!(
            composition_target_bg(navy, light_blue, Color::from_rgb8(24, 24, 24)),
            light_blue
        );
    }

    #[test]
    fn selection_text_swaps_only_an_unreadable_colour() {
        let red = Color::from_rgb8(197, 15, 31);
        // About 6.1 : 1 on white: kept.
        assert_eq!(selection_text(red, WHITE, BLACK), red);
        // Light grey on white (1.6 : 1): swapped.
        assert_eq!(
            selection_text(Color::from_rgb8(204, 204, 204), WHITE, BLACK),
            BLACK
        );
    }

    #[test]
    fn campbell_gets_a_dark_blue_target_with_white_text() {
        let theme = noriba_config::find_color_scheme("campbell")
            .expect("campbell")
            .to_theme_config();
        assert_eq!(
            composition_target_colors(&theme),
            (Color::from_rgb8(0, 55, 218), WHITE)
        );
        assert_eq!(selection_fallback_text(&theme), BLACK);
    }

    #[test]
    fn noriba_dark_switches_to_the_bright_blue() {
        let theme = noriba_config::find_color_scheme("noriba-dark")
            .expect("noriba-dark")
            .to_theme_config();
        assert_eq!(
            composition_target_colors(&theme),
            (Color::from_rgb8(85, 85, 255), WHITE)
        );
    }

    #[test]
    fn every_builtin_scheme_gets_a_readable_target_clause_and_selection() {
        for scheme in noriba_config::builtin_color_schemes() {
            let theme = scheme.to_theme_config();
            let (fill, text) = composition_target_colors(&theme);
            assert!(
                contrast_ratio(text, fill) >= MIN_TEXT_CONTRAST,
                "{}: target text {:.2}",
                scheme.id,
                contrast_ratio(text, fill)
            );
            assert!(
                contrast_ratio(fill, rgb(theme.default_bg)) >= MIN_TARGET_BG_CONTRAST,
                "{}: target fill vs background {:.2}",
                scheme.id,
                contrast_ratio(fill, rgb(theme.default_bg))
            );
            let sel = rgb(theme.selection_bg);
            let shown = selection_text(rgb(theme.default_fg), sel, selection_fallback_text(&theme));
            assert!(
                contrast_ratio(shown, sel) >= MIN_TEXT_CONTRAST,
                "{}: selected text {:.2}",
                scheme.id,
                contrast_ratio(shown, sel)
            );
        }
    }
}
