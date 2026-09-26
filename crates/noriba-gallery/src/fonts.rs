//! Legacy DirectWrite-typed font collection for the Mint & Sky Studio
//! design (temporary escape hatch, Task 10 -> Task 15).
//!
//! The bundled TTFs (Plus Jakarta Sans, JetBrains Mono, Material Symbols
//! Rounded) live in `ui_fonts::BUNDLED`. `LegacyFontLoader` registers
//! them with DirectWrite through `IDWriteFactory5::CreateInMemoryFontFileLoader`
//! (Windows 10 1607+) and hands out `IDWriteTextFormat`s to the primitives
//! that have not moved onto `Canvas` yet. Migrated code uses
//! `ui_fonts::UiFonts` instead, which reaches it through `UiFonts::legacy`.
//!
//! Windows-only — the loader / factory calls are gated on
//! `target_os = "windows"`.

#![cfg(target_os = "windows")]

use crate::text_layout::TextMeasure;
use crate::tokens::TextStyle;
use crate::ui_fonts::{BUNDLED, fallback_width, family_name};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_TEXT_METRICS, IDWriteFactory,
    IDWriteFactory5, IDWriteFontCollection1, IDWriteFontFile, IDWriteFontSet,
    IDWriteFontSetBuilder1, IDWriteInMemoryFontFileLoader, IDWriteTextFormat,
};
use windows::core::{HSTRING, Interface};

pub use noriba_render::FontError;

/// Owns the custom DirectWrite font collection. Passed (via
/// `UiFonts::legacy`) to primitives so they can build `IDWriteTextFormat`
/// for any TextStyle without depending on system-installed fonts.
pub struct LegacyFontLoader {
    collection: IDWriteFontCollection1,
    /// The IDWriteFactory5 handle; kept alive because format creation
    /// goes through it. Cloned via `.clone()` (COM AddRef) into new
    /// TextFormat creation calls.
    factory: IDWriteFactory5,
    /// The in-memory loader itself. Held so it stays registered with
    /// the factory for the loader's lifetime.
    _loader: IDWriteInMemoryFontFileLoader,
    /// Measured widths, keyed style-then-string (same shape as
    /// `UiFonts`' cache; see there).
    measure_cache: RefCell<HashMap<TextStyle, HashMap<String, f32>>>,
}

impl LegacyFontLoader {
    pub fn new(dwrite_factory: &IDWriteFactory) -> Result<Self, FontError> {
        unsafe {
            // Cast base IDWriteFactory to IDWriteFactory5 for the in-memory
            // loader API. Existing noriba-render code holds an
            // IDWriteFactory; QueryInterface via .cast() lifts it.
            let factory: IDWriteFactory5 = dwrite_factory
                .cast()
                .map_err(|_| FontError::UnsupportedFactory)?;

            let loader: IDWriteInMemoryFontFileLoader = factory
                .CreateInMemoryFontFileLoader()
                .map_err(|e| FontError::Backend(format!("CreateInMemoryFontFileLoader: {e}")))?;
            factory
                .RegisterFontFileLoader(&loader)
                .map_err(|e| FontError::Backend(format!("RegisterFontFileLoader: {e}")))?;

            let set_builder: IDWriteFontSetBuilder1 = factory
                .CreateFontSetBuilder()
                .map_err(|e| FontError::Backend(format!("CreateFontSetBuilder: {e}")))?;

            for bytes in BUNDLED {
                let file: IDWriteFontFile = loader
                    .CreateInMemoryFontFileReference(
                        &factory,
                        bytes.as_ptr() as *const _,
                        bytes.len() as u32,
                        None,
                    )
                    .map_err(|e| {
                        FontError::Backend(format!("CreateInMemoryFontFileReference: {e}"))
                    })?;
                set_builder
                    .AddFontFile(&file)
                    .map_err(|e| FontError::Backend(format!("AddFontFile: {e}")))?;
            }

            let font_set: IDWriteFontSet = set_builder
                .CreateFontSet()
                .map_err(|e| FontError::Backend(format!("CreateFontSet: {e}")))?;
            let collection: IDWriteFontCollection1 = factory
                .CreateFontCollectionFromFontSet(&font_set)
                .map_err(|e| FontError::Backend(format!("CreateFontCollectionFromFontSet: {e}")))?;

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
        let family = family_name(style.family());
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
                .map_err(|e| FontError::Backend(format!("cast IDWriteFontCollection: {e}")))?;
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
                .map_err(|e| FontError::Backend(format!("CreateTextFormat: {e}")))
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
                .map_err(|e| FontError::Backend(format!("cast IDWriteFontCollection: {e}")))?;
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
                .map_err(|e| FontError::Backend(format!("CreateTextFormat symbols: {e}")))
        }
    }
}

impl LegacyFontLoader {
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
                .map_err(|e| FontError::Backend(format!("CreateTextLayout: {e}")))?
        };
        // GetMetrics fills an out-parameter and returns Result<()>.
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            layout
                .GetMetrics(&mut metrics)
                .map_err(|e| FontError::Backend(format!("GetMetrics: {e}")))?;
        }
        // `width` excludes trailing whitespace (DirectWrite measures the
        // formatted glyph run, not the layout box), so a lone space
        // measures as 0 and collapses to no advance at all. Use
        // `widthIncludingTrailingWhitespace` so space (and any string
        // ending in whitespace) gets its real advance.
        Ok(metrics.widthIncludingTrailingWhitespace)
    }
}

/// Still needed by the not-yet-migrated primitives (`Text`'s middle
/// elision, `TextField`'s caret metrics) that only hold a
/// `&LegacyFontLoader`. Same algorithm and cache shape as `UiFonts`.
impl TextMeasure for LegacyFontLoader {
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
