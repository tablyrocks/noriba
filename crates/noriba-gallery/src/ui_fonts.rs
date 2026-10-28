//! `UiFonts`: the gallery's UI font set on top of the OS-neutral
//! `noriba_render::FontLoader` trait (spec §4.4).
//!
//! Owns the `TextStyle -> FontHandle` mapping (lazy), the Material
//! Symbols `size -> FontHandle` mapping, and the text-measurement cache
//! the former DirectWrite-typed gallery font loader kept (removed in
//! Task 15). Compiles on every target.

use crate::text_layout::TextMeasure;
use crate::tokens::{FontFamily, TextStyle};
use noriba_render::{FontDescriptor, FontError, FontHandle, FontLoader, FontSource};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Bundled font bytes. `include_bytes!` fails at compile time with a
/// clear error if a file is missing — that becomes the "did you drop the
/// fonts in assets/?" prompt for a fresh clone.
const PLUS_JAKARTA_SANS: &[u8] = include_bytes!("../assets/PlusJakartaSans-VariableFont_wght.ttf");
const JETBRAINS_MONO: &[u8] = include_bytes!("../assets/JetBrainsMono-VariableFont_wght.ttf");
const MATERIAL_SYMBOLS: &[u8] = include_bytes!("../assets/MaterialSymbolsRounded-VariableFont.ttf");
/// Two glyphs subset from Font Awesome Free 6.7.2 Brands and renamed per
/// the OFL Reserved Font Name clause (`assets/NOTICES.md`).
const BRAND_GLYPHS: &[u8] = include_bytes!("../assets/NoribaBrandGlyphs.ttf");

/// Every bundled TTF, in the order they are registered with the backend.
pub(crate) const BUNDLED: [&[u8]; 4] = [
    PLUS_JAKARTA_SANS,
    JETBRAINS_MONO,
    MATERIAL_SYMBOLS,
    BRAND_GLYPHS,
];

/// Family name embedded in each bundled TTF's `name` table. These are
/// what the backend reports for the bundled collection. If a TTF is
/// replaced with a different revision that renames the family, update
/// the string here to match — otherwise the collection lookup fails.
pub fn family_name(family: FontFamily) -> &'static str {
    match family {
        FontFamily::PlusJakartaSans => "Plus Jakarta Sans",
        FontFamily::JetBrainsMono => "JetBrains Mono",
        FontFamily::MaterialSymbols => "Material Symbols Rounded",
        FontFamily::Brands => "Noriba Brand Glyphs",
    }
}

/// Family used when a bundled font handle cannot be created.
const FALLBACK_FAMILY: &str = "Segoe UI";

/// Handle returned when even the fallback font cannot be resolved. No
/// backend issues it, so drawing with it records an `UnknownHandle`
/// error on the canvas and measuring it degrades to `fallback_width`.
const INVALID_HANDLE: FontHandle = FontHandle(u32::MAX);

/// The UI font set passed to gallery widgets (spec §4.4).
pub struct UiFonts {
    loader: Rc<dyn FontLoader>,
    /// Resolved handle per text style (lazy).
    text_fonts: RefCell<HashMap<TextStyle, FontHandle>>,
    /// Resolved handle per text style at an explicit weight (lazy).
    weighted_text_fonts: RefCell<HashMap<(TextStyle, u16), FontHandle>>,
    /// Resolved Material Symbols handle per size, keyed by `f32::to_bits`
    /// of the requested (unclamped) size.
    symbol_fonts: RefCell<HashMap<u32, FontHandle>>,
    /// Resolved brand-glyph handle per size, keyed like `symbol_fonts`.
    brand_fonts: RefCell<HashMap<u32, FontHandle>>,
    /// Measured widths, keyed style-then-string.
    ///
    /// Two levels rather than a `(TextStyle, String)` key so a lookup can
    /// borrow the `&str` instead of allocating a `String` every frame.
    ///
    /// `RefCell` because every caller holds `&UiFonts`; the gallery and
    /// the gui's WM_PAINT loop are both single-threaded, so there is no
    /// `Sync` requirement to satisfy.
    ///
    /// No eviction: it holds every (style, string) pair ever measured, which
    /// includes each cwd path, each wait-age string and the truncation
    /// candidates tried per width, so it grows slowly over a long session.
    measure_cache: RefCell<HashMap<TextStyle, HashMap<String, f32>>>,
}

impl UiFonts {
    /// Wraps `loader` and registers the bundled fonts with it. A loader
    /// that already has them registered (e.g. a second `UiFonts` over the
    /// same backend) is accepted as-is.
    pub fn new(loader: Rc<dyn FontLoader>) -> Result<Self, FontError> {
        match loader.register_bundled(&BUNDLED) {
            Ok(()) | Err(FontError::AlreadyRegistered) => {}
            Err(e) => return Err(e),
        }
        Ok(Self {
            loader,
            text_fonts: RefCell::new(HashMap::new()),
            weighted_text_fonts: RefCell::new(HashMap::new()),
            symbol_fonts: RefCell::new(HashMap::new()),
            brand_fonts: RefCell::new(HashMap::new()),
            measure_cache: RefCell::new(HashMap::new()),
        })
    }

    /// The backend font loader this set resolves through.
    pub fn loader(&self) -> &Rc<dyn FontLoader> {
        &self.loader
    }

    /// Font handle for `style` (bundled family, style weight, size
    /// clamped to at least 1 DIP). Stable per style.
    pub fn text_font(&self, style: TextStyle) -> FontHandle {
        if let Some(h) = self.text_fonts.borrow().get(&style) {
            return *h;
        }
        let size = style.size_px().max(1.0);
        let desc = FontDescriptor {
            source: FontSource::Bundled(family_name(style.family())),
            weight: style.weight(),
            size_dip: size,
        };
        match self.loader.font(&desc) {
            Ok(handle) => {
                self.text_fonts.borrow_mut().insert(style, handle);
                handle
            }
            Err(e) => {
                tracing::warn!(
                    "font {:?} unavailable, falling back to {FALLBACK_FAMILY}: {e}",
                    desc.source
                );
                self.loader
                    .terminal_font(FALLBACK_FAMILY, size)
                    .unwrap_or_else(|e| {
                        tracing::warn!("fallback font {FALLBACK_FAMILY} unavailable: {e}");
                        INVALID_HANDLE
                    })
            }
        }
    }

    /// Font handle for `style` at `weight` instead of the style's own weight (size clamped to
    /// at least 1 DIP). Stable per (style, weight); falls back to `text_font(style)`.
    pub fn weighted_text_font(&self, style: TextStyle, weight: u16) -> FontHandle {
        if let Some(h) = self.weighted_text_fonts.borrow().get(&(style, weight)) {
            return *h;
        }
        let desc = FontDescriptor {
            source: FontSource::Bundled(family_name(style.family())),
            weight,
            size_dip: style.size_px().max(1.0),
        };
        match self.loader.font(&desc) {
            Ok(handle) => {
                self.weighted_text_fonts
                    .borrow_mut()
                    .insert((style, weight), handle);
                handle
            }
            Err(e) => {
                tracing::warn!(
                    "font {:?} at weight {weight} unavailable, using the style weight: {e}",
                    desc.source
                );
                self.text_font(style)
            }
        }
    }

    /// Material Symbols handle at `size_px` (weight 400, size clamped to
    /// at least 1 DIP). Stable per size.
    pub fn symbols_font(&self, size_px: f32) -> FontHandle {
        self.icon_font(&self.symbol_fonts, FontFamily::MaterialSymbols, size_px)
    }

    /// Brand-glyph handle at `size_px` (weight 400, size clamped to
    /// at least 1 DIP). Stable per size.
    pub fn brands_font(&self, size_px: f32) -> FontHandle {
        self.icon_font(&self.brand_fonts, FontFamily::Brands, size_px)
    }

    fn icon_font(
        &self,
        cache: &RefCell<HashMap<u32, FontHandle>>,
        family: FontFamily,
        size_px: f32,
    ) -> FontHandle {
        let key = size_px.to_bits();
        if let Some(h) = cache.borrow().get(&key) {
            return *h;
        }
        let size = size_px.max(1.0);
        let desc = FontDescriptor {
            source: FontSource::Bundled(family_name(family)),
            weight: 400,
            size_dip: size,
        };
        match self.loader.font(&desc) {
            Ok(handle) => {
                cache.borrow_mut().insert(key, handle);
                handle
            }
            Err(e) => {
                tracing::warn!(
                    "font {:?} unavailable, falling back to {FALLBACK_FAMILY}: {e}",
                    desc.source
                );
                self.loader
                    .terminal_font(FALLBACK_FAMILY, size)
                    .unwrap_or_else(|e| {
                        tracing::warn!("fallback font {FALLBACK_FAMILY} unavailable: {e}");
                        INVALID_HANDLE
                    })
            }
        }
    }
}

/// Width estimate used only when measurement fails.
///
/// Counts Unicode scalars, not graphemes, and charges one full em per
/// scalar. That is a safe upper bound: no single scalar ever renders
/// wider than one em (a fullwidth CJK scalar is exactly one em), while
/// ligatures and combining sequences only ever render a run *narrower*
/// than the sum of its scalars. Counting graphemes instead would
/// under-estimate a ZWJ sequence — one grapheme that can render as
/// several separate glyphs when the font cannot compose it (e.g. a family
/// emoji), which is exactly the kind of content an OSC 0/2 session title
/// can carry. On the failure path an over-wide button is acceptable; a
/// widget eliding its own label is not.
pub(crate) fn fallback_width(style: TextStyle, text: &str) -> f32 {
    style.size_px() * text.chars().count() as f32
}

impl TextMeasure for UiFonts {
    fn measure(&self, style: TextStyle, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        // Scoped so the shared borrow is released before the miss path can
        // take a mutable one.
        {
            let cache = self.measure_cache.borrow();
            if let Some(hit) = cache.get(&style).and_then(|by_text| by_text.get(text)) {
                return *hit;
            }
        }
        let width = self
            .loader
            .measure(self.text_font(style), text)
            .unwrap_or_else(|e| {
                tracing::warn!("text measurement failed, using a fallback estimate: {e}");
                fallback_width(style, text)
            });
        self.measure_cache
            .borrow_mut()
            .entry(style)
            .or_default()
            .insert(text.to_string(), width);
        width
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_render::FakeFontLoader;
    use std::rc::Rc;

    fn fonts() -> UiFonts {
        UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts")
    }

    #[test]
    fn text_font_is_stable_per_style() {
        let f = fonts();
        assert_eq!(
            f.text_font(TextStyle::BodyMd),
            f.text_font(TextStyle::BodyMd)
        );
        assert_ne!(
            f.text_font(TextStyle::BodyMd),
            f.text_font(TextStyle::HeadlineSm)
        );
    }

    #[test]
    fn weighted_text_font_is_stable_per_style_and_weight() {
        let f = fonts();
        let bold = f.weighted_text_font(TextStyle::BodyMd, 700);
        assert_eq!(bold, f.weighted_text_font(TextStyle::BodyMd, 700));
        assert_ne!(bold, f.weighted_text_font(TextStyle::BodyMd, 600));
        assert_ne!(bold, f.text_font(TextStyle::BodyMd));
    }

    #[test]
    fn measure_is_cached_and_empty_is_zero() {
        let f = fonts();
        assert_eq!(f.measure(TextStyle::BodyMd, ""), 0.0);
        let a = f.measure(TextStyle::BodyMd, "abc");
        assert_eq!(a, f.measure(TextStyle::BodyMd, "abc"));
        assert!(a > 0.0);
    }

    #[test]
    fn family_names_are_stable() {
        assert_eq!(
            family_name(FontFamily::PlusJakartaSans),
            "Plus Jakarta Sans"
        );
        assert_eq!(family_name(FontFamily::JetBrainsMono), "JetBrains Mono");
        assert_eq!(
            family_name(FontFamily::MaterialSymbols),
            "Material Symbols Rounded"
        );
    }

    #[test]
    fn bundled_fonts_are_nonempty() {
        // Cheap sentinel — if `include_bytes!` grabbed an empty file,
        // downstream would fail with a puzzling backend error.
        assert!(PLUS_JAKARTA_SANS.len() > 10_000);
        assert!(JETBRAINS_MONO.len() > 10_000);
        assert!(MATERIAL_SYMBOLS.len() > 10_000);
    }

    #[test]
    fn the_fallback_never_under_estimates_a_fullwidth_scalar() {
        // A fullwidth CJK scalar occupies exactly one em, so the fallback may
        // never estimate less than one em per scalar.
        for style in [TextStyle::BodyMd, TextStyle::LabelMd, TextStyle::CodeBody] {
            assert!(fallback_width(style, "字") >= style.size_px());
        }
    }

    #[test]
    fn the_fallback_counts_scalars_so_a_composed_grapheme_estimates_wider() {
        // A ZWJ sequence is one grapheme but several scalars, and an
        // uncomposed one renders as several emoji. Counting scalars is what
        // keeps the estimate on the safe side of that.
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F466}";
        assert!(fallback_width(TextStyle::BodyMd, family) > fallback_width(TextStyle::BodyMd, "a"));
    }

    #[test]
    fn a_second_ui_fonts_over_the_same_loader_is_accepted() {
        let loader: Rc<dyn FontLoader> = Rc::new(FakeFontLoader::new());
        let _first = UiFonts::new(loader.clone()).expect("first");
        assert!(UiFonts::new(loader).is_ok());
    }

    #[test]
    fn brands_font_is_stable_per_size_and_apart_from_symbols() {
        let f = fonts();
        assert_eq!(f.brands_font(14.0), f.brands_font(14.0));
        assert_ne!(f.brands_font(14.0), f.brands_font(16.0));
        assert_ne!(f.brands_font(14.0), f.symbols_font(14.0));
        assert_eq!(family_name(FontFamily::Brands), "Noriba Brand Glyphs");
        assert!(BRAND_GLYPHS.len() > 500);
    }

    #[test]
    fn symbols_font_is_stable_per_size() {
        let f = fonts();
        assert_eq!(f.symbols_font(16.0), f.symbols_font(16.0));
        assert_ne!(f.symbols_font(16.0), f.symbols_font(20.0));
    }
}
