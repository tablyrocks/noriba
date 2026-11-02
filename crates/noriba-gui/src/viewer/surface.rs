//! What the App declares each frame for the platform WebView (spec §4.3,
//! §4.7). The platform layers only remember the latest declaration in this
//! plan; the WebView is driven from it later.

use std::sync::{Arc, Mutex, PoisonError};

use noriba_config::RgbColor;
use noriba_config::color_scheme::ColorSchemePreset;
use noriba_render::Rect;

use crate::state::ids::TerminalId;
use crate::viewer::state::{DocContent, DocStatus, ViewMode};
use noriba_viewer::resolve::DocumentKind;

/// CSS variables derived from the terminal colour scheme. Switching the
/// scheme swaps these without reloading the document (spec §4.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageTheme {
    pub dark: bool,
    pub vars: Vec<(&'static str, String)>,
}

/// The declared PDF version's bytes (spec §2.2): the resource handler
/// answers `pdf/<version>` from this and nothing else.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfBytes {
    pub version: u64,
    /// The bytes of a PDF or an image (`Pdf` or `Image`); shared with `ViewerState.content`.
    pub content: Arc<DocContent>,
}

impl PdfBytes {
    pub fn bytes(&self) -> &[u8] {
        match &*self.content {
            DocContent::Pdf { bytes, .. } | DocContent::Image { bytes, .. } => bytes,
            DocContent::Markdown { .. } | DocContent::Code { .. } | DocContent::Mermaid { .. } => {
                &[]
            }
        }
    }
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
    /// The shown document's folder (images are served from under it).
    pub doc_dir: Option<std::path::PathBuf>,
    /// v0.5.8: the PDF bytes of `doc_version` when the document is a PDF.
    pub pdf: Option<PdfBytes>,
    /// v0.5.8: where the terminal was reading its PDF (sent on a switch / restore).
    pub pdf_view: Option<crate::viewer::state::PdfView>,
    /// v0.5.26: how the terminal was viewing its image (sent on a switch / restore).
    pub image_view: Option<crate::viewer::state::ImageView>,
    /// v0.5.14: a jump the page is asked to show (pushed once per seq).
    pub jump: Option<crate::viewer::state::Jump>,
    /// v0.5.14: a question for the page (pushed once per req).
    pub page_request: Option<crate::viewer::state::PageRequest>,
    /// The window's DIP to physical pixel scale for `body_rect_dip`.
    pub scale: f32,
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

/// The `DocStatus::Error` text for a WebKit too old for pdf.js; shown as is,
/// without the "Could not display" prefix.
pub const PDF_UNSUPPORTED_TEXT: &str = "Showing PDFs needs a newer WebKit (Safari 17.4 or later)";

/// The status text shown instead of the page for a document that is not
/// (or no longer) readable; shared with the card header.
pub fn status_text(status: &DocStatus) -> Option<String> {
    match status {
        DocStatus::Loading | DocStatus::Ready => None,
        DocStatus::NotFound => Some("Not found".to_string()),
        DocStatus::Deleted => Some("Deleted".to_string()),
        DocStatus::TooLarge(kind) => Some(match kind {
            DocumentKind::Markdown
            | DocumentKind::Code
            | DocumentKind::Image
            | DocumentKind::Mermaid => "Too large (max 10 MB)".to_string(),
            DocumentKind::Pdf => "Too large (PDFs max 50 MB)".to_string(),
        }),
        DocStatus::Binary => Some("Not a text file".to_string()),
        DocStatus::NotImage => Some("Cannot decode this image".to_string()),
        DocStatus::Error(e) if e == PDF_UNSUPPORTED_TEXT => Some(e.clone()),
        DocStatus::Error(e) => Some(format!("Could not display: {e}")),
    }
}

/// The physical pixels a DIP rect touches: floor the top-left, ceil the
/// bottom-right, so the page never leaves a 1 px seam at the card edge.
pub fn body_rect_px(rect: Rect, scale: f32) -> (i32, i32, i32, i32) {
    let l = (rect.x * scale).floor() as i32;
    let t = (rect.y * scale).floor() as i32;
    let r = ((rect.x + rect.width) * scale).ceil() as i32;
    let b = ((rect.y + rect.height) * scale).ceil() as i32;
    (l, t, r.max(l), b.max(t))
}

pub fn css_hex(c: RgbColor) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

/// `#rrggbb` (the shape `css_hex` writes) to RGB; anything else is `None`.
/// The platforms paint the WebView's own background with the page's
/// `--bg` so a resize or an overscroll never flashes another colour.
pub fn parse_hex_rgb(s: &str) -> Option<(u8, u8, u8)> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some((n(0)?, n(2)?, n(4)?))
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

/// WCAG relative luminance.
fn relative_luminance(c: RgbColor) -> f32 {
    let f = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2)
}

/// WCAG contrast ratio between two colours.
pub fn contrast_ratio(a: RgbColor, b: RgbColor) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Minimum contrast of body text against the background.
const TEXT_MIN_CONTRAST: f32 = 4.5;

/// The scheme's foreground, pushed towards black / white in 5% steps only
/// when it is too faint for a document (Solarized Light is 4.1:1).
fn readable_fg(scheme: &ColorSchemePreset, dark: bool) -> RgbColor {
    let (bg, fg) = (scheme.default_bg, scheme.default_fg);
    let target = if dark { 255.0 } else { 0.0 };
    (0..=20)
        .map(|i| {
            let w = i as f32 * 0.05;
            let m = |v: u8| (f32::from(v) * (1.0 - w) + target * w).round() as u8;
            RgbColor(m(fg.0), m(fg.1), m(fg.2))
        })
        .find(|c| contrast_ratio(*c, bg) >= TEXT_MIN_CONTRAST)
        .unwrap_or(fg)
}

/// Minimum contrast of muted text and comments against the background.
const MUTED_MIN_CONTRAST: f32 = 3.0;

/// Bright black when it stands out from the background, else `fg` mixed
/// towards `bg` (several schemes use the background as bright black): 60%
/// fg, raised in 5% steps until the contrast is enough (low-contrast
/// schemes such as Solarized need more fg).
fn muted_color(scheme: &ColorSchemePreset, fg: RgbColor) -> RgbColor {
    let (bg, bb) = (scheme.default_bg, scheme.palette[8]);
    if contrast_ratio(bb, bg) >= MUTED_MIN_CONTRAST {
        return bb;
    }
    let mix = |w: f32| {
        let m = |f: u8, b: u8| (f32::from(f) * w + f32::from(b) * (1.0 - w)).round() as u8;
        RgbColor(m(fg.0, bg.0), m(fg.1, bg.1), m(fg.2, bg.2))
    };
    (12..=20)
        .map(|i| mix(i as f32 * 0.05))
        .find(|c| contrast_ratio(*c, bg) >= MUTED_MIN_CONTRAST)
        .unwrap_or(fg)
}

pub fn page_theme(scheme: &ColorSchemePreset) -> PageTheme {
    let bg = scheme.default_bg;
    let p = &scheme.palette;
    let dark = luminance(bg) < 0.5;
    let fg = readable_fg(scheme, dark);
    let muted = muted_color(scheme, fg);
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
            ("--muted", css_hex(muted)),
            ("--accent", css_hex(accent)),
            ("--code-bg", css_hex(code_bg)),
            ("--border", css_rgba(fg, 0.3)),
            ("--selection", css_rgba(p[6], 0.35)),
            ("--hl-keyword", css_hex(p[5])),
            ("--hl-string", css_hex(p[2])),
            ("--hl-comment", css_hex(muted)),
            ("--hl-number", css_hex(p[3])),
            ("--hl-title", css_hex(p[4])),
            ("--hl-type", css_hex(p[13])),
        ],
    }
}

/// Generic monospace fallbacks after the terminal's own family (the page
/// may lack it, e.g. a family only the terminal's font loader resolves).
const MONO_FALLBACKS: &str = "\"Cascadia Mono\", Menlo, Consolas, monospace";

/// `page_theme` plus the terminal font: the page is read side by side with
/// the terminal, so its body size is the terminal's (both in DIP = CSS px)
/// and its monospaced parts (code, Raw) use the terminal's family. Prose
/// stays proportional on purpose (long text reads better).
pub fn page_theme_with_font(
    scheme: &ColorSchemePreset,
    font: &noriba_config::settings::FontSettings,
) -> PageTheme {
    let mut theme = page_theme(scheme);
    theme.vars.push(("--font-size", format!("{}px", font.size)));
    theme.vars.push((
        "--mono-font",
        format!("{}, {MONO_FALLBACKS}", css_string(&font.family)),
    ));
    theme
}

/// `s` as one double-quoted CSS string: quotes and backslashes escaped,
/// control characters dropped.
fn css_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars().filter(|c| !c.is_control()) {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn body_rects_cover_every_physical_pixel_they_touch() {
        let r = noriba_render::Rect::new(10.3, 20.6, 100.0, 50.2);
        assert_eq!(body_rect_px(r, 1.0), (10, 20, 111, 71));
        assert_eq!(body_rect_px(r, 1.5), (15, 30, 166, 107));
        assert_eq!(
            body_rect_px(noriba_render::Rect::new(0.0, 0.0, 0.0, 0.0), 2.0),
            (0, 0, 0, 0)
        );
    }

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
    fn parse_hex_rgb_reads_what_css_hex_writes() {
        assert_eq!(parse_hex_rgb("#1e1f29"), Some((0x1e, 0x1f, 0x29)));
        let c = RgbColor(0xab, 0x01, 0xff);
        assert_eq!(parse_hex_rgb(&css_hex(c)), Some((0xab, 0x01, 0xff)));
        for bad in [
            "red",
            "#fff",
            "1e1f29",
            "#1e1f2",
            "#1e1f29aa",
            "#gg0000",
            "#+1e1f2",
        ] {
            assert_eq!(parse_hex_rgb(bad), None, "{bad}");
        }
    }

    #[test]
    fn every_builtin_page_background_parses() {
        for s in noriba_config::color_scheme::builtin_color_schemes() {
            let t = page_theme(s);
            assert!(parse_hex_rgb(var(&t, "--bg")).is_some(), "{}", s.id);
        }
    }

    fn parse(hex: &str) -> RgbColor {
        let n = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
        RgbColor(n(1), n(3), n(5))
    }

    #[test]
    fn text_colors_stay_readable_on_every_builtin_scheme() {
        for s in noriba_config::color_scheme::builtin_color_schemes() {
            let t = page_theme(s);
            let bg = parse(var(&t, "--bg"));
            let ratio = |k: &str| contrast_ratio(parse(var(&t, k)), bg);
            println!(
                "{:<22} fg {:.2} muted {:.2} comment {:.2}",
                s.id,
                ratio("--fg"),
                ratio("--muted"),
                ratio("--hl-comment")
            );
            assert!(ratio("--fg") >= 4.5, "{} fg", s.id);
            assert!(ratio("--muted") >= 3.0, "{} muted", s.id);
            assert!(ratio("--hl-comment") >= 3.0, "{} comment", s.id);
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

    /// Read side by side with the terminal: the page's body size is the
    /// terminal's (both DIP = CSS px) and its monospaced parts use the
    /// terminal's family, with generic fallbacks after it.
    #[test]
    fn the_page_font_follows_the_terminal_font() {
        let s = find_color_scheme("noriba-dark").unwrap();
        let font = noriba_config::settings::FontSettings {
            family: "Cascadia Code".into(),
            size: 18.5,
        };
        let t = page_theme_with_font(s, &font);
        assert_eq!(var(&t, "--font-size"), "18.5px");
        let mono = var(&t, "--mono-font");
        assert!(mono.starts_with("\"Cascadia Code\", "), "{mono}");
        assert!(mono.ends_with("monospace"), "{mono}");
    }

    /// A family name is user text: quotes and backslashes are escaped so it
    /// stays one CSS string, and control characters are dropped.
    #[test]
    fn a_font_name_cannot_break_out_of_the_css_string() {
        let s = find_color_scheme("noriba-dark").unwrap();
        let font = noriba_config::settings::FontSettings {
            family: "Evil\"; } body { display:none \\ \n".into(),
            size: 14.0,
        };
        let mono = page_theme_with_font(s, &font)
            .vars
            .iter()
            .find(|(k, _)| *k == "--mono-font")
            .unwrap()
            .1
            .clone();
        assert!(
            mono.starts_with("\"Evil\\\"; } body { display:none \\\\ \", "),
            "{mono}"
        );
        assert!(!mono.contains('\n'), "{mono}");
    }
}

#[cfg(test)]
mod status_tests {
    use super::*;
    use noriba_viewer::resolve::DocumentKind;

    #[test]
    fn too_large_names_the_limit_of_the_kind() {
        assert_eq!(
            status_text(&DocStatus::TooLarge(DocumentKind::Markdown)).as_deref(),
            Some("Too large (max 10 MB)")
        );
        assert_eq!(
            status_text(&DocStatus::TooLarge(DocumentKind::Pdf)).as_deref(),
            Some("Too large (PDFs max 50 MB)")
        );
        assert_eq!(
            status_text(&DocStatus::TooLarge(DocumentKind::Code)).as_deref(),
            Some("Too large (max 10 MB)")
        );
        assert_eq!(
            status_text(&DocStatus::TooLarge(DocumentKind::Image)).as_deref(),
            Some("Too large (max 10 MB)")
        );
        assert_eq!(
            status_text(&DocStatus::Binary).as_deref(),
            Some("Not a text file")
        );
        assert_eq!(status_text(&DocStatus::Loading), None);
        assert_eq!(
            status_text(&DocStatus::Error(
                "Showing PDFs needs a newer WebKit (Safari 17.4 or later)".into()
            ))
            .as_deref(),
            Some("Showing PDFs needs a newer WebKit (Safari 17.4 or later)")
        );
        assert_eq!(
            status_text(&DocStatus::Error("x".into())).as_deref(),
            Some("Could not display: x")
        );
    }
}
