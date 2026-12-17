//! `DWriteFontLoader`: the DirectWrite implementation of the OS-neutral
//! `FontLoader` trait (spec §4.3, D-T4..D-T7).
//!
//! Bundled-font registration reproduces the former `noriba-gallery`
//! font loader (in-memory `IDWriteFactory5` collection); terminal
//! font resolution reproduces the former `TextEngine::new` (removed in
//! Task 15) step for step so cell metrics stay pixel-identical to the
//! pre-migration code path.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_METRICS, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_LINE_METRICS, DWRITE_LINE_SPACING_METHOD_UNIFORM,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, IDWriteFactory,
    IDWriteFactory5, IDWriteFontCollection, IDWriteFontCollection1, IDWriteFontFile,
    IDWriteFontSet, IDWriteFontSetBuilder1, IDWriteInMemoryFontFileLoader, IDWriteLocalizedStrings,
    IDWriteTextFormat, IDWriteTextLayout,
};
use windows::core::{BOOL, HSTRING, Interface, w};

use crate::{
    FontDescriptor, FontError, FontHandle, FontLoader, FontMetrics, FontSource, HAlign, VAlign,
};

/// Everything needed to (a) recreate the exact base `IDWriteTextFormat`
/// for a resolved font (used by `format_for` when it builds a new format
/// with a different alignment/wrap) and (b) answer `metrics()`/`measure()`
/// without re-touching DirectWrite.
struct FontEntry {
    family: String,
    /// `None` = let DirectWrite resolve globally (System sources, and all
    /// terminal fonts); `Some` = the bundled in-memory collection cast to
    /// the base `IDWriteFontCollection` interface (Bundled sources).
    collection: Option<IDWriteFontCollection>,
    weight: DWRITE_FONT_WEIGHT,
    size_dip: f32,
    /// The format built at handle-creation time; `measure()` reuses it
    /// directly. Terminal handles already carry the uniform
    /// `SetLineSpacing` call `terminal_font` applies.
    base_format: IDWriteTextFormat,
    metrics: FontMetrics,
    /// Whether this handle came from `terminal_font` (gates the uniform
    /// line-spacing behavior in both the base format and `format_for`).
    is_terminal: bool,
}

/// `format_for` / `with_format` cache key: font, alignments, wrap.
type FormatKey = (FontHandle, HAlign, VAlign, bool);

/// DirectWrite implementation of `FontLoader` (spec §4.3). Single-threaded
/// (the whole render path runs on the UI thread), so all caches use
/// `RefCell` rather than a lock.
pub struct DWriteFontLoader {
    factory: IDWriteFactory,
    bundled_loader: RefCell<Option<IDWriteInMemoryFontFileLoader>>,
    bundled_collection: RefCell<Option<IDWriteFontCollection1>>,
    system_collection_cache: RefCell<Option<IDWriteFontCollection>>,
    next_handle: Cell<u32>,
    fonts: RefCell<HashMap<FontHandle, FontEntry>>,
    /// `font()` descriptor cache: (family, weight, size bits, bundled?).
    font_cache: RefCell<HashMap<(String, u16, u32, bool), FontHandle>>,
    /// `terminal_font()` cache, kept separate from `font_cache` so a
    /// `System` descriptor and a `terminal_font` call for the same
    /// family/size never collide on `is_terminal`/line-spacing behavior.
    terminal_cache: RefCell<HashMap<(String, u32), FontHandle>>,
    format_cache: RefCell<HashMap<FormatKey, IDWriteTextFormat>>,
    /// The combination `with_format` served last, with its format.
    last_format: RefCell<Option<(FormatKey, IDWriteTextFormat)>>,
}

fn backend_err<E: std::fmt::Display>(msg: &str, e: E) -> FontError {
    FontError::Backend(format!("{msg}: {e}"))
}

impl DWriteFontLoader {
    pub fn new(factory: &IDWriteFactory) -> Result<Self, FontError> {
        Ok(Self {
            factory: factory.clone(),
            bundled_loader: RefCell::new(None),
            bundled_collection: RefCell::new(None),
            system_collection_cache: RefCell::new(None),
            next_handle: Cell::new(0),
            fonts: RefCell::new(HashMap::new()),
            font_cache: RefCell::new(HashMap::new()),
            terminal_cache: RefCell::new(HashMap::new()),
            format_cache: RefCell::new(HashMap::new()),
            last_format: RefCell::new(None),
        })
    }

    fn alloc_handle(&self) -> FontHandle {
        let id = self.next_handle.get();
        self.next_handle.set(id + 1);
        FontHandle(id)
    }

    /// Lazily fetches and caches the system font collection. Used both by
    /// `terminal_font`/`font(System(..))` metrics resolution and by
    /// `system_font_families`.
    fn system_collection(&self) -> Result<IDWriteFontCollection, FontError> {
        if let Some(c) = self.system_collection_cache.borrow().as_ref() {
            return Ok(c.clone());
        }
        let mut collection = None;
        // SAFETY: `collection` is a valid out-pointer for the duration of
        // the call; DirectWrite fills it or leaves it `None` on error.
        unsafe {
            self.factory
                .GetSystemFontCollection(&mut collection, false)
                .map_err(|e| backend_err("GetSystemFontCollection", e))?;
        }
        let collection =
            collection.ok_or_else(|| FontError::Backend("system collection is None".into()))?;
        *self.system_collection_cache.borrow_mut() = Some(collection.clone());
        Ok(collection)
    }

    /// Measures "M" in `format` (spec D-T5/D-T6): `cell_width` /
    /// `cell_height` from `GetMetrics`, `baseline` from the first line's
    /// `GetLineMetrics` entry (falls back to `cell_height` if DirectWrite
    /// reports zero lines, which does not happen in practice but keeps
    /// this total rather than panicking).
    fn measure_m_layout(&self, format: &IDWriteTextFormat) -> Result<(f32, f32, f32), FontError> {
        // SAFETY: `format` outlives this call (borrowed for its duration);
        // all out-parameters are valid stack locations.
        unsafe {
            let layout = self
                .factory
                .CreateTextLayout(&HSTRING::from("M"), format, 1000.0, 1000.0)
                .map_err(|e| backend_err("CreateTextLayout", e))?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout
                .GetMetrics(&mut metrics)
                .map_err(|e| backend_err("GetMetrics", e))?;
            let cell_width = metrics.widthIncludingTrailingWhitespace.max(1.0);
            let cell_height = metrics.height.max(1.0);

            let mut line_count: u32 = 0;
            let _ = layout.GetLineMetrics(None, &mut line_count);
            let mut baseline = cell_height;
            if line_count > 0 {
                let mut line_metrics = vec![DWRITE_LINE_METRICS::default(); line_count as usize];
                if layout
                    .GetLineMetrics(Some(&mut line_metrics), &mut line_count)
                    .is_ok()
                {
                    baseline = line_metrics[0].baseline.max(1.0);
                }
            }
            Ok((cell_width, cell_height, baseline))
        }
    }

    /// Resolves ascent/descent/line-gap for `family` in `collection` at
    /// `weight`/`size_dip`, converting design units to DIPs. Falls back to
    /// cell-derived values (spec §4.3 D-T6 fallback) when the family is
    /// not found in `collection` — this is the "family not installed"
    /// path a settings.toml copied from another machine can hit.
    fn resolve_family_metrics(
        &self,
        collection: &IDWriteFontCollection,
        family: &str,
        weight: DWRITE_FONT_WEIGHT,
        size_dip: f32,
        cell_height: f32,
        baseline: f32,
    ) -> (f32, f32, f32) {
        // SAFETY: all out-parameters are valid stack locations; `collection`
        // and any object it returns are held only for this call's duration.
        let resolved = unsafe {
            let mut index = 0u32;
            let mut exists = BOOL::default();
            let name = HSTRING::from(family);
            let found = collection
                .FindFamilyName(&name, &mut index, &mut exists)
                .is_ok()
                && exists.as_bool();
            if !found {
                None
            } else {
                collection.GetFontFamily(index).ok().and_then(|fam| {
                    fam.GetFirstMatchingFont(
                        weight,
                        DWRITE_FONT_STRETCH_NORMAL,
                        DWRITE_FONT_STYLE_NORMAL,
                    )
                    .ok()
                    .map(|font| {
                        let mut m = DWRITE_FONT_METRICS::default();
                        font.GetMetrics(&mut m);
                        m
                    })
                })
            }
        };

        match resolved.filter(|m| m.designUnitsPerEm > 0) {
            Some(m) => {
                let scale = size_dip / m.designUnitsPerEm as f32;
                (
                    m.ascent as f32 * scale,
                    m.descent as f32 * scale,
                    m.lineGap as f32 * scale,
                )
            }
            None => {
                tracing::debug!(
                    "font metrics unavailable for family {family:?}, falling back to cell-derived ascent/descent"
                );
                (baseline, (cell_height - baseline).max(0.0), 0.0)
            }
        }
    }

    /// Runs `f` with the text format for `font` / alignment / wrap. The
    /// per-glyph hot path of `D2dCanvas::draw_text`: when the combination
    /// equals the previous call's (every cell of a terminal row, every
    /// label of one style), `f` gets the remembered format directly — no
    /// map lookup and no COM AddRef / Release. Formats are immutable once
    /// built and `format_cache` is never pruned, so the remembered one can
    /// never go stale.
    pub(crate) fn with_format<R>(
        &self,
        font: FontHandle,
        h: HAlign,
        v: VAlign,
        wrap: bool,
        f: impl FnOnce(&IDWriteTextFormat) -> R,
    ) -> Result<R, FontError> {
        let key = (font, h, v, wrap);
        {
            let last = self.last_format.borrow();
            if let Some((last_key, format)) = last.as_ref()
                && *last_key == key
            {
                return Ok(f(format));
            }
        }
        let format = self.format_for(font, h, v, wrap)?;
        let out = f(&format);
        *self.last_format.borrow_mut() = Some((key, format));
        Ok(out)
    }

    /// A text layout of `text` (UTF-16) in the same format `with_format`
    /// serves, `max_w` x `max_h` DIPs: what `DrawText` lays out for that
    /// rect. The glyph cache bakes it and reads its overhang metrics.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text_layout(
        &self,
        font: FontHandle,
        h: HAlign,
        v: VAlign,
        wrap: bool,
        text: &[u16],
        max_w: f32,
        max_h: f32,
    ) -> Result<IDWriteTextLayout, FontError> {
        self.with_format(font, h, v, wrap, |format| {
            // SAFETY: `text` and `format` outlive this plain COM factory call.
            unsafe { self.factory.CreateTextLayout(text, format, max_w, max_h) }
        })?
        .map_err(|e| backend_err("CreateTextLayout", e))
    }

    /// Text format for `font` with the given alignment / wrap, cached per
    /// combination. Backs `with_format`.
    pub(crate) fn format_for(
        &self,
        font: FontHandle,
        h: HAlign,
        v: VAlign,
        wrap: bool,
    ) -> Result<IDWriteTextFormat, FontError> {
        let key = (font, h, v, wrap);
        if let Some(f) = self.format_cache.borrow().get(&key) {
            return Ok(f.clone());
        }

        let (family, collection, weight, size_dip, is_terminal, cell_height, baseline) = {
            let fonts = self.fonts.borrow();
            let entry = fonts.get(&font).ok_or(FontError::UnknownHandle(font))?;
            (
                entry.family.clone(),
                entry.collection.clone(),
                entry.weight,
                entry.size_dip,
                entry.is_terminal,
                entry.metrics.cell_height,
                entry.metrics.baseline,
            )
        };

        // SAFETY: all string/format arguments are valid `HSTRING`/interface
        // handles held for the duration of this call.
        let format = unsafe {
            let format = self
                .factory
                .CreateTextFormat(
                    &HSTRING::from(family.as_str()),
                    collection.as_ref(),
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size_dip,
                    &HSTRING::from("en-us"),
                )
                .map_err(|e| backend_err("CreateTextFormat", e))?;

            let text_alignment = match h {
                HAlign::Leading => DWRITE_TEXT_ALIGNMENT_LEADING,
                HAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                HAlign::Trailing => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            format
                .SetTextAlignment(text_alignment)
                .map_err(|e| backend_err("SetTextAlignment", e))?;

            let paragraph_alignment = match v {
                VAlign::Top => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                VAlign::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            };
            format
                .SetParagraphAlignment(paragraph_alignment)
                .map_err(|e| backend_err("SetParagraphAlignment", e))?;

            let word_wrapping = if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            };
            format
                .SetWordWrapping(word_wrapping)
                .map_err(|e| backend_err("SetWordWrapping", e))?;

            if is_terminal {
                format
                    .SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, cell_height, baseline)
                    .map_err(|e| backend_err("SetLineSpacing", e))?;
            }

            format
        };

        self.format_cache.borrow_mut().insert(key, format.clone());
        Ok(format)
    }
}

impl FontLoader for DWriteFontLoader {
    fn register_bundled(&self, ttf: &[&'static [u8]]) -> Result<(), FontError> {
        if self.bundled_collection.borrow().is_some() {
            return Err(FontError::AlreadyRegistered);
        }

        // SAFETY: `bytes` outlives the call (`'static`); all COM out
        // params are valid stack locations for the call's duration.
        unsafe {
            let factory5: IDWriteFactory5 = self
                .factory
                .cast()
                .map_err(|_| FontError::UnsupportedFactory)?;

            let loader: IDWriteInMemoryFontFileLoader = factory5
                .CreateInMemoryFontFileLoader()
                .map_err(|e| backend_err("CreateInMemoryFontFileLoader", e))?;
            factory5
                .RegisterFontFileLoader(&loader)
                .map_err(|e| backend_err("RegisterFontFileLoader", e))?;

            let set_builder: IDWriteFontSetBuilder1 = factory5
                .CreateFontSetBuilder()
                .map_err(|e| backend_err("CreateFontSetBuilder", e))?;

            for bytes in ttf {
                let file: IDWriteFontFile = loader
                    .CreateInMemoryFontFileReference(
                        &factory5,
                        bytes.as_ptr() as *const _,
                        bytes.len() as u32,
                        None,
                    )
                    .map_err(|e| backend_err("CreateInMemoryFontFileReference", e))?;
                set_builder
                    .AddFontFile(&file)
                    .map_err(|e| backend_err("AddFontFile", e))?;
            }

            let font_set: IDWriteFontSet = set_builder
                .CreateFontSet()
                .map_err(|e| backend_err("CreateFontSet", e))?;
            let collection: IDWriteFontCollection1 = factory5
                .CreateFontCollectionFromFontSet(&font_set)
                .map_err(|e| backend_err("CreateFontCollectionFromFontSet", e))?;

            *self.bundled_loader.borrow_mut() = Some(loader);
            *self.bundled_collection.borrow_mut() = Some(collection);
        }

        Ok(())
    }

    fn font(&self, desc: &FontDescriptor) -> Result<FontHandle, FontError> {
        let (family, bundled) = match &desc.source {
            FontSource::Bundled(name) => ((*name).to_string(), true),
            FontSource::System(name) => (name.clone(), false),
        };
        let key = (
            family.clone(),
            desc.weight,
            desc.size_dip.to_bits(),
            bundled,
        );
        if let Some(h) = self.font_cache.borrow().get(&key) {
            return Ok(*h);
        }

        let collection: Option<IDWriteFontCollection> = if bundled {
            let guard = self.bundled_collection.borrow();
            let bundled_collection = guard
                .as_ref()
                .ok_or_else(|| FontError::Missing(family.clone()))?;
            let cast: IDWriteFontCollection = bundled_collection
                .cast()
                .map_err(|e| backend_err("cast IDWriteFontCollection", e))?;
            Some(cast)
        } else {
            None
        };

        let weight = DWRITE_FONT_WEIGHT(desc.weight as i32);
        // SAFETY: all string/format arguments are valid `HSTRING`/interface
        // handles held for the duration of this call.
        let base_format = unsafe {
            self.factory
                .CreateTextFormat(
                    &HSTRING::from(family.as_str()),
                    collection.as_ref(),
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    desc.size_dip,
                    &HSTRING::from("en-us"),
                )
                .map_err(|e| backend_err("CreateTextFormat", e))?
        };

        let (cell_width, cell_height, baseline) = self.measure_m_layout(&base_format)?;

        let (ascent, descent, line_gap) = if let Some(collection) = collection.as_ref() {
            self.resolve_family_metrics(
                collection,
                &family,
                weight,
                desc.size_dip,
                cell_height,
                baseline,
            )
        } else {
            let sys = self.system_collection()?;
            self.resolve_family_metrics(&sys, &family, weight, desc.size_dip, cell_height, baseline)
        };

        let metrics = FontMetrics {
            ascent,
            descent,
            line_gap,
            baseline,
            cell_width,
            cell_height,
        };
        let handle = self.alloc_handle();
        self.fonts.borrow_mut().insert(
            handle,
            FontEntry {
                family,
                collection,
                weight,
                size_dip: desc.size_dip,
                base_format,
                metrics,
                is_terminal: false,
            },
        );
        self.font_cache.borrow_mut().insert(key, handle);
        Ok(handle)
    }

    fn terminal_font(&self, family: &str, size_dip: f32) -> Result<FontHandle, FontError> {
        let key = (family.to_string(), size_dip.to_bits());
        if let Some(h) = self.terminal_cache.borrow().get(&key) {
            return Ok(*h);
        }

        let weight = DWRITE_FONT_WEIGHT_NORMAL;
        // SAFETY: all string/format arguments are valid `HSTRING`/interface
        // handles held for the duration of this call.
        let base_format = unsafe {
            self.factory
                .CreateTextFormat(
                    &HSTRING::from(family),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size_dip,
                    &HSTRING::from("en-us"),
                )
                .map_err(|e| backend_err("CreateTextFormat", e))?
        };

        let (cell_width, cell_height, baseline) = self.measure_m_layout(&base_format)?;

        // Pin every glyph — primary text AND emoji / CJK / symbol
        // fallbacks — to the primary font's baseline. Without this,
        // DrawText positions each font run at its own baseline computed
        // from that font's metrics, so a mismatched fallback (e.g. Segoe
        // UI Emoji drawn alongside a composite mono font like Bizin Gothic
        // whose ascent/descent don't align with MS's emoji font) drops
        // emoji noticeably below the surrounding text — a shift that grows
        // with font size and is very visible from ~18pt up.
        // `SetLineSpacing(UNIFORM, height, baseline)` tells DirectWrite
        // "always place the baseline `baseline` pixels below the layout
        // rect's top, regardless of the run's own metrics", which forces
        // fallback glyphs onto the primary font's baseline. The baseline
        // comes from the primary font's "M" layout above, which already
        // reflects the requested size.
        // SAFETY: `base_format` is a live interface held by this scope.
        unsafe {
            let _ = base_format.SetLineSpacing(
                DWRITE_LINE_SPACING_METHOD_UNIFORM,
                cell_height,
                baseline,
            );
        }

        let sys = self.system_collection()?;
        let (ascent, descent, line_gap) =
            self.resolve_family_metrics(&sys, family, weight, size_dip, cell_height, baseline);

        let metrics = FontMetrics {
            ascent,
            descent,
            line_gap,
            baseline,
            cell_width,
            cell_height,
        };
        let handle = self.alloc_handle();
        self.fonts.borrow_mut().insert(
            handle,
            FontEntry {
                family: family.to_string(),
                collection: None,
                weight,
                size_dip,
                base_format,
                metrics,
                is_terminal: true,
            },
        );
        self.terminal_cache.borrow_mut().insert(key, handle);
        Ok(handle)
    }

    fn metrics(&self, font: FontHandle) -> FontMetrics {
        let fonts = self.fonts.borrow();
        if let Some(entry) = fonts.get(&font) {
            return entry.metrics;
        }
        tracing::warn!("metrics() called with unknown font handle {font:?}");
        if let Some(entry) = fonts.values().next() {
            return entry.metrics;
        }
        FontMetrics {
            ascent: 0.0,
            descent: 0.0,
            line_gap: 0.0,
            baseline: 0.0,
            cell_width: 1.0,
            cell_height: 1.0,
        }
    }

    fn measure(&self, font: FontHandle, text: &str) -> Result<f32, FontError> {
        let fonts = self.fonts.borrow();
        let entry = fonts.get(&font).ok_or(FontError::UnknownHandle(font))?;
        // SAFETY: `entry.base_format` is a live interface held by `fonts`
        // for at least the duration of this call.
        unsafe {
            let layout = self
                .factory
                .CreateTextLayout(&HSTRING::from(text), &entry.base_format, f32::MAX, f32::MAX)
                .map_err(|e| backend_err("CreateTextLayout", e))?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout
                .GetMetrics(&mut metrics)
                .map_err(|e| backend_err("GetMetrics", e))?;
            Ok(metrics.widthIncludingTrailingWhitespace)
        }
    }

    fn system_families(&self) -> Result<Vec<String>, FontError> {
        system_font_families(&self.factory)
    }
}

/// Body of `FontLoader::system_families`: every system family name,
/// sorted case-insensitively and deduplicated.
fn system_font_families(factory: &IDWriteFactory) -> Result<Vec<String>, FontError> {
    // SAFETY: `collection` is a valid out-pointer; every object obtained
    // from it is held only for the duration of this call.
    unsafe {
        let mut collection = None;
        factory
            .GetSystemFontCollection(&mut collection, false)
            .map_err(|e| backend_err("GetSystemFontCollection", e))?;
        let collection =
            collection.ok_or_else(|| FontError::Backend("system collection is None".into()))?;

        let count = collection.GetFontFamilyCount();
        let mut families = Vec::with_capacity(count as usize);

        for i in 0..count {
            let family = collection
                .GetFontFamily(i)
                .map_err(|e| backend_err("GetFontFamily", e))?;
            let names = family
                .GetFamilyNames()
                .map_err(|e| backend_err("GetFamilyNames", e))?;
            if let Some(name) = extract_localized_string(&names) {
                families.push(name);
            }
        }

        families.sort_by_key(|a| a.to_lowercase());
        families.dedup();
        Ok(families)
    }
}

unsafe fn extract_localized_string(strings: &IDWriteLocalizedStrings) -> Option<String> {
    // SAFETY: `strings` is a live interface for the duration of this call;
    // `buf` is sized from `GetStringLength` immediately before it is filled.
    unsafe {
        let mut index = 0u32;
        let mut exists = BOOL::default();
        let hr_find = strings.FindLocaleName(w!("en-us"), &mut index, &mut exists);
        if hr_find.is_err() || !exists.as_bool() {
            index = 0;
        }

        let len = strings.GetStringLength(index).unwrap_or(0);
        if len == 0 {
            return None;
        }

        let mut buf = vec![0u16; (len + 1) as usize];
        if strings.GetString(index, &mut buf).is_err() {
            return None;
        }

        if buf.last() == Some(&0) {
            buf.pop();
        }

        String::from_utf16(&buf).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::DeviceFactories;
    use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_SPACING_METHOD;

    #[test]
    fn format_for_applies_alignment_wrap_and_terminal_line_spacing() {
        let factories = DeviceFactories::new().expect("factories");
        let loader = DWriteFontLoader::new(factories.dwrite_factory()).expect("loader");

        let term = loader
            .terminal_font("Cascadia Mono", 14.0)
            .expect("terminal font");
        let term_metrics = loader.metrics(term);
        let term_format = loader
            .format_for(term, HAlign::Leading, VAlign::Top, true)
            .expect("format_for terminal");
        // SAFETY: `term_format` is a live interface owned by this scope.
        unsafe {
            assert_eq!(
                term_format.GetTextAlignment(),
                DWRITE_TEXT_ALIGNMENT_LEADING
            );
            assert_eq!(
                term_format.GetParagraphAlignment(),
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            );
            assert_eq!(term_format.GetWordWrapping(), DWRITE_WORD_WRAPPING_WRAP);

            let mut method = DWRITE_LINE_SPACING_METHOD::default();
            let mut spacing = 0.0f32;
            let mut baseline = 0.0f32;
            term_format
                .GetLineSpacing(&mut method, &mut spacing, &mut baseline)
                .expect("GetLineSpacing");
            assert_eq!(method, DWRITE_LINE_SPACING_METHOD_UNIFORM);
            assert!((spacing - term_metrics.cell_height).abs() < 0.01);
            assert!((baseline - term_metrics.baseline).abs() < 0.01);
        }

        let desc = FontDescriptor {
            source: FontSource::System("Segoe UI".to_string()),
            weight: 400,
            size_dip: 14.0,
        };
        let h = loader.font(&desc).expect("system font");
        let format = loader
            .format_for(h, HAlign::Center, VAlign::Center, false)
            .expect("format_for system");
        // SAFETY: `format` is a live interface owned by this scope.
        unsafe {
            assert_eq!(format.GetTextAlignment(), DWRITE_TEXT_ALIGNMENT_CENTER);
            assert_eq!(
                format.GetParagraphAlignment(),
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            );
            assert_eq!(format.GetWordWrapping(), DWRITE_WORD_WRAPPING_NO_WRAP);
        }
    }

    #[test]
    fn with_format_serves_the_same_format_as_format_for() {
        let factories = DeviceFactories::new().expect("factories");
        let loader = DWriteFontLoader::new(factories.dwrite_factory()).expect("loader");
        let term = loader
            .terminal_font("Cascadia Mono", 14.0)
            .expect("terminal font");
        let raw = |f: &IDWriteTextFormat| f.as_raw();
        let cached = loader
            .format_for(term, HAlign::Leading, VAlign::Top, true)
            .expect("format_for");
        // First call fills the last-used slot, second is served from it,
        // third (different combination) must not reuse it.
        let first = loader
            .with_format(term, HAlign::Leading, VAlign::Top, true, raw)
            .expect("with_format");
        let second = loader
            .with_format(term, HAlign::Leading, VAlign::Top, true, raw)
            .expect("with_format");
        let other = loader
            .with_format(term, HAlign::Center, VAlign::Top, true, raw)
            .expect("with_format");
        assert_eq!(first, cached.as_raw());
        assert_eq!(second, cached.as_raw());
        assert_ne!(other, cached.as_raw());
        assert!(matches!(
            loader.with_format(FontHandle(9999), HAlign::Leading, VAlign::Top, true, raw),
            Err(FontError::UnknownHandle(_))
        ));
    }
}
