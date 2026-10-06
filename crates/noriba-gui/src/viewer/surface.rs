//! What the App declares each frame for the platform WebView (spec §4.3,
//! §4.7). The platform layers only remember the latest declaration in this
//! plan; the WebView is driven from it later.

use std::sync::{Arc, Mutex, PoisonError};

use noriba_config::RgbColor;
use noriba_config::color_scheme::ColorSchemePreset;
use noriba_render::Rect;

use crate::state::ids::TerminalId;
use crate::viewer::state::{DocContent, DocStatus, ViewMode};

/// CSS variables derived from the terminal colour scheme. Switching the
/// scheme swaps these without reloading the document (spec §4.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageTheme {
    pub dark: bool,
    pub vars: Vec<(&'static str, String)>,
}

/// One frame's declaration of the viewer page.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewerSurfaceSpec {
    pub body_rect_dip: Rect,
    pub terminal: TerminalId,
    pub doc_version: u64,
    pub content: Option<Arc<DocContent>>,
    pub mode: ViewMode,
    pub theme: PageTheme,
    pub scroll: f32,
    pub status_text: Option<String>,
    pub copy_request: u64,
    pub visible: bool,
    pub focus: bool,
}

/// The last declared surface and what was last pushed to the page; the
/// stub both platforms keep until the WebView exists.
#[derive(Debug, Default)]
pub struct ViewerSlot {
    inner: Mutex<SlotInner>,
}

#[derive(Debug, Default)]
struct SlotInner {
    last: Option<ViewerSurfaceSpec>,
    pushed: Option<(TerminalId, u64)>,
}

impl ViewerSlot {
    pub fn set(&self, spec: Option<ViewerSurfaceSpec>) {
        let mut g = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        g.pushed = spec.as_ref().map(|s| (s.terminal, s.doc_version));
        g.last = spec;
    }

    /// Forget the last pushed document so the next declaration resends it
    /// (the page reported it is ready).
    pub fn reset_pushed(&self) {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pushed = None;
    }

    pub fn last(&self) -> Option<ViewerSurfaceSpec> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last
            .clone()
    }

    pub fn pushed(&self) -> Option<(TerminalId, u64)> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pushed
    }
}

/// The status text shown instead of the page for a document that is not
/// (or no longer) readable; shared with the card header.
pub fn status_text(status: &DocStatus) -> Option<String> {
    match status {
        DocStatus::Loading | DocStatus::Ready => None,
        DocStatus::NotFound => Some("見つかりません".to_string()),
        DocStatus::Deleted => Some("削除されました".to_string()),
        DocStatus::TooLarge => Some("大きすぎます (10 MB まで)".to_string()),
        DocStatus::Error(e) => Some(format!("表示できませんでした: {e}")),
    }
}

pub fn css_hex(c: RgbColor) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

fn css_rgba(c: RgbColor, alpha: f32) -> String {
    format!("rgba({}, {}, {}, {alpha})", c.0, c.1, c.2)
}

fn luminance(c: RgbColor) -> f32 {
    (0.2126 * f32::from(c.0) + 0.7152 * f32::from(c.1) + 0.0722 * f32::from(c.2)) / 255.0
}

/// Move `c` by 4% towards `target`.
fn shift(c: RgbColor, target: u8) -> RgbColor {
    let f = |v: u8| {
        let v = f32::from(v);
        (v + (f32::from(target) - v) * 0.04).round() as u8
    };
    RgbColor(f(c.0), f(c.1), f(c.2))
}

pub fn page_theme(scheme: &ColorSchemePreset) -> PageTheme {
    let bg = scheme.default_bg;
    let fg = scheme.default_fg;
    let p = &scheme.palette;
    let dark = luminance(bg) < 0.5;
    let (accent, code_bg) = if dark {
        (p[6], shift(bg, 255))
    } else {
        (p[4], shift(bg, 0))
    };
    PageTheme {
        dark,
        vars: vec![
            ("--bg", css_hex(bg)),
            ("--fg", css_hex(fg)),
            ("--muted", css_hex(p[8])),
            ("--accent", css_hex(accent)),
            ("--code-bg", css_hex(code_bg)),
            ("--border", css_rgba(fg, 0.3)),
            ("--selection", css_rgba(p[6], 0.35)),
            ("--hl-keyword", css_hex(p[5])),
            ("--hl-string", css_hex(p[2])),
            ("--hl-comment", css_hex(p[8])),
            ("--hl-number", css_hex(p[3])),
            ("--hl-title", css_hex(p[4])),
            ("--hl-type", css_hex(p[13])),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_config::color_scheme::find_color_scheme;

    fn var<'a>(t: &'a PageTheme, k: &str) -> &'a str {
        &t.vars.iter().find(|(n, _)| *n == k).unwrap().1
    }

    #[test]
    fn dark_schemes_give_a_dark_page_and_light_ones_a_light_page() {
        for (name, dark) in [
            ("campbell", true),
            ("one-half-light", false),
            ("solarized-light", false),
            ("noriba-dark", true),
            ("noriba-light", false),
        ] {
            let scheme = find_color_scheme(name).unwrap_or_else(|| panic!("{name}"));
            let t = page_theme(scheme);
            assert_eq!(t.dark, dark, "{name}");
            assert_eq!(var(&t, "--bg"), css_hex(scheme.default_bg), "{name}");
            assert_eq!(var(&t, "--fg"), css_hex(scheme.default_fg), "{name}");
        }
    }

    #[test]
    fn every_builtin_scheme_defines_the_same_variables() {
        let names: Vec<_> = page_theme(&noriba_config::color_scheme::BUILTIN_SCHEMES[0])
            .vars
            .iter()
            .map(|(k, _)| *k)
            .collect();
        for s in noriba_config::color_scheme::builtin_color_schemes() {
            let t = page_theme(s);
            let got: Vec<_> = t.vars.iter().map(|(k, _)| *k).collect();
            assert_eq!(got, names, "{}", s.id);
        }
    }

    #[test]
    fn derived_colors_follow_the_spec() {
        let s = find_color_scheme("noriba-dark").unwrap();
        let t = page_theme(s);
        assert_eq!(var(&t, "--accent"), css_hex(s.palette[6]));
        assert_eq!(var(&t, "--selection"), "rgba(0, 170, 170, 0.35)");
        assert_eq!(var(&t, "--border"), "rgba(220, 220, 220, 0.3)");
        assert_eq!(var(&t, "--code-bg"), "#212121"); // 24 + (255-24)*0.04 = 33.2
        let l = page_theme(find_color_scheme("noriba-light").unwrap());
        assert_eq!(
            var(&l, "--accent"),
            css_hex(find_color_scheme("noriba-light").unwrap().palette[4])
        );
    }
}
