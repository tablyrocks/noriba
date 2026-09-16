//! Custom in-memory font collection for the Mint & Sky Studio design.
//!
//! Bundled TTFs (Plus Jakarta Sans, JetBrains Mono, Material Symbols
//! Rounded) live in `assets/` and are compiled into the binary via
//! `include_bytes!`. At runtime the `FontLoader` registers them with
//! DirectWrite through `IDWriteFactory5::CreateInMemoryFontFileLoader`
//! (Windows 10 1607+) so gallery renders identically regardless of what
//! the user has installed system-side.
//!
//! Windows-only — the bytes are still bundled everywhere but the
//! loader / factory calls are gated on `target_os = "windows"`.

#![cfg(target_os = "windows")]

use crate::text_layout::TextMeasure;
use crate::tokens::{FontFamily, TextStyle};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_TEXT_METRICS, IDWriteFactory,
    IDWriteFactory5, IDWriteFontCollection1, IDWriteFontFile, IDWriteFontSet,
    IDWriteFontSetBuilder1, IDWriteInMemoryFontFileLoader, IDWriteTextFormat,
};
use windows::core::{HSTRING, Interface};

#[derive(Debug, thiserror::Error)]
pub enum FontError {
    #[error("bundled font missing: {0}")]
    Missing(String),
    #[error("DirectWrite: {0}")]
    Directwrite(String),
    #[error("IDWriteFactory does not support IDWriteFactory5 (needs Win10 1607+)")]
    UnsupportedFactory,
}

/// Bundled font bytes. `include_bytes!` fails at compile time with a
/// clear error if a file is missing — that becomes the "did you drop the
/// fonts in assets/?" prompt for a fresh clone.
const PLUS_JAKARTA_SANS: &[u8] = include_bytes!("../assets/PlusJakartaSans-VariableFont_wght.ttf");
const JETBRAINS_MONO: &[u8] = include_bytes!("../assets/JetBrainsMono-VariableFont_wght.ttf");
const MATERIAL_SYMBOLS: &[u8] = include_bytes!("../assets/MaterialSymbolsRounded-VariableFont.ttf");

/// Owns the custom DirectWrite font collection. Passed to primitives so
/// they can build `IDWriteTextFormat` for any TextStyle without depending
/// on system-installed fonts.
pub struct FontLoader {
    collection: IDWriteFontCollection1,
    /// The IDWriteFactory5 handle; kept alive because format creation
    /// goes through it. Cloned via `.clone()` (COM AddRef) into new
    /// TextFormat creation calls.
    factory: IDWriteFactory5,
    /// The in-memory loader itself. Held so it stays registered with
    /// the factory for the loader's lifetime.
    _loader: IDWriteInMemoryFontFileLoader,
    /// Measured widths, keyed style-then-string.
    ///
    /// Two levels rather than a `(TextStyle, String)` key so a lookup can
    /// borrow the `&str` instead of allocating a `String` every frame.
    ///
    /// `RefCell` because every caller holds `&FontLoader`; the gallery and
    /// P3's WM_PAINT loop are both single-threaded, so there is no `Sync`
    /// requirement to satisfy.
    ///
    /// No eviction: the key space is bounded by the distinct (style, string)
    /// pairs the UI can show, which is the project count plus the terminal
    /// count plus a fixed set of labels.
    measure_cache: RefCell<HashMap<TextStyle, HashMap<String, f32>>>,
}

impl FontLoader {
    /// Family name embedded in each bundled TTF's `name` table. These
    /// are what DirectWrite reports via `IDWriteFont::GetFamilyNames`
    /// when we ask the collection for a font. If a TTF is replaced with
    /// a different revision that renames the family, update the string
    /// here to match — otherwise the collection lookup returns null.
    pub fn family_name(family: FontFamily) -> &'static str {
        match family {
            FontFamily::PlusJakartaSans => "Plus Jakarta Sans",
            FontFamily::JetBrainsMono => "JetBrains Mono",
            FontFamily::MaterialSymbols => "Material Symbols Rounded",
        }
    }

    pub fn new(dwrite_factory: &IDWriteFactory) -> Result<Self, FontError> {
        unsafe {
            // Cast base IDWriteFactory to IDWriteFactory5 for the in-memory
            // loader API. Existing noriba-render code holds an
            // IDWriteFactory; QueryInterface via .cast() lifts it.
            let factory: IDWriteFactory5 = dwrite_factory
                .cast()
                .map_err(|_| FontError::UnsupportedFactory)?;

            let loader: IDWriteInMemoryFontFileLoader =
                factory.CreateInMemoryFontFileLoader().map_err(|e| {
                    FontError::Directwrite(format!("CreateInMemoryFontFileLoader: {e}"))
                })?;
            factory
                .RegisterFontFileLoader(&loader)
                .map_err(|e| FontError::Directwrite(format!("RegisterFontFileLoader: {e}")))?;

            let set_builder: IDWriteFontSetBuilder1 = factory
                .CreateFontSetBuilder()
                .map_err(|e| FontError::Directwrite(format!("CreateFontSetBuilder: {e}")))?;

            for bytes in [PLUS_JAKARTA_SANS, JETBRAINS_MONO, MATERIAL_SYMBOLS] {
                let file: IDWriteFontFile = loader
                    .CreateInMemoryFontFileReference(
                        &factory,
                        bytes.as_ptr() as *const _,
                        bytes.len() as u32,
                        None,
                    )
                    .map_err(|e| {
                        FontError::Directwrite(format!("CreateInMemoryFontFileReference: {e}"))
                    })?;
                set_builder
                    .AddFontFile(&file)
                    .map_err(|e| FontError::Directwrite(format!("AddFontFile: {e}")))?;
            }

            let font_set: IDWriteFontSet = set_builder
                .CreateFontSet()
                .map_err(|e| FontError::Directwrite(format!("CreateFontSet: {e}")))?;
            let collection: IDWriteFontCollection1 = factory
                .CreateFontCollectionFromFontSet(&font_set)
                .map_err(|e| {
                    FontError::Directwrite(format!("CreateFontCollectionFromFontSet: {e}"))
                })?;

            Ok(Self {
                collection,
                factory,
                _loader: loader,
                measure_cache: RefCell::new(HashMap::new()),
            })
        }
    }

    /// Build an `IDWriteTextFormat` for the given TextStyle.
    ///
    /// Sizes are DIPs. Since P2.5 the device context carries the DPI, so
    /// no scale is applied here and a WM_DPICHANGED needs no re-request.
    pub fn text_format(&self, style: TextStyle) -> Result<IDWriteTextFormat, FontError> {
        let family = Self::family_name(style.family());
        let size = style.size_px().max(1.0);
        let weight =
            windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT(style.weight() as i32);
        unsafe {
            // IDWriteFactory5 inherits from IDWriteFactory in COM, so
            // CreateTextFormat is available directly on self.factory
            // via windows-rs's inherited-method binding (windows 0.62).
            // The 2nd argument (collection) is Some(&...) so DirectWrite
            // resolves the family name inside our custom collection.
            let collection: windows::Win32::Graphics::DirectWrite::IDWriteFontCollection = self
                .collection
                .cast()
                .map_err(|e| FontError::Directwrite(format!("cast IDWriteFontCollection: {e}")))?;
            self.factory
                .CreateTextFormat(
                    &HSTRING::from(family),
                    Some(&collection),
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    &HSTRING::from("en-us"),
                )
                .map_err(|e| FontError::Directwrite(format!("CreateTextFormat: {e}")))
        }
    }

    /// Create a text format for Material Symbols at a given effective
    /// size (px). Kept separate from `text_format(style)` because icons
    /// aren't a TextStyle — they have per-instance sizing.
    pub fn create_material_symbols_format(
        &self,
        family: &str,
        size_effective: f32,
    ) -> Result<IDWriteTextFormat, FontError> {
        unsafe {
            let collection: windows::Win32::Graphics::DirectWrite::IDWriteFontCollection = self
                .collection
                .cast()
                .map_err(|e| FontError::Directwrite(format!("cast IDWriteFontCollection: {e}")))?;
            self.factory
                .CreateTextFormat(
                    &HSTRING::from(family),
                    Some(&collection),
                    windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size_effective,
                    &HSTRING::from("en-us"),
                )
                .map_err(|e| FontError::Directwrite(format!("CreateTextFormat symbols: {e}")))
        }
    }
}

/// Width estimate used only when DirectWrite measurement fails.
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
fn fallback_width(style: TextStyle, text: &str) -> f32 {
    style.size_px() * text.chars().count() as f32
}

impl FontLoader {
    /// Uncached measurement. Sizes are DIPs; the context's DPI does the
    /// physical scaling.
    fn measure_uncached(&self, style: TextStyle, text: &str) -> Result<f32, FontError> {
        let format = self.text_format(style)?;
        let wide = HSTRING::from(text);
        // `&wide` derefs to `&[u16]`; `HSTRING::as_wide()` does not exist
        // in windows 0.62.2.
        let layout = unsafe {
            self.factory
                .CreateTextLayout(&wide, &format, f32::MAX, f32::MAX)
                .map_err(|e| FontError::Directwrite(format!("CreateTextLayout: {e}")))?
        };
        // GetMetrics fills an out-parameter and returns Result<()>.
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            layout
                .GetMetrics(&mut metrics)
                .map_err(|e| FontError::Directwrite(format!("GetMetrics: {e}")))?;
        }
        // `width` excludes trailing whitespace (DirectWrite measures the
        // formatted glyph run, not the layout box), so a lone space
        // measures as 0 and collapses to no advance at all. Use
        // `widthIncludingTrailingWhitespace` so space (and any string
        // ending in whitespace) gets its real advance.
        Ok(metrics.widthIncludingTrailingWhitespace)
    }
}

impl TextMeasure for FontLoader {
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
        let width = self.measure_uncached(style, text).unwrap_or_else(|e| {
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

    #[test]
    fn family_name_returns_stable_strings() {
        assert_eq!(
            FontLoader::family_name(FontFamily::PlusJakartaSans),
            "Plus Jakarta Sans"
        );
        assert_eq!(
            FontLoader::family_name(FontFamily::JetBrainsMono),
            "JetBrains Mono"
        );
        assert_eq!(
            FontLoader::family_name(FontFamily::MaterialSymbols),
            "Material Symbols Rounded"
        );
    }

    #[test]
    fn bundled_fonts_are_nonempty() {
        // Cheap sentinel — if `include_bytes!` grabbed an empty file,
        // downstream would fail with a puzzling DirectWrite error.
        assert!(super::PLUS_JAKARTA_SANS.len() > 10_000);
        assert!(super::JETBRAINS_MONO.len() > 10_000);
        assert!(super::MATERIAL_SYMBOLS.len() > 10_000);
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
}
