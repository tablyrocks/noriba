use crate::text_api::{FontDescriptor, FontError, FontHandle, FontLoader, FontMetrics, FontSource};
use objc2_core_foundation::{
    CFArray, CFAttributedString, CFData, CFDictionary, CFError, CFNumber, CFRetained, CFString,
};
use objc2_core_graphics::{CGDataProvider, CGFont};
#[allow(deprecated)]
use objc2_core_text::{
    CTFont, CTFontDescriptor, CTFontGetAscent, CTFontGetDescent, CTFontGetLeading,
    CTFontManagerCopyAvailableFontFamilyNames, CTFontManagerError,
    CTFontManagerRegisterGraphicsFont, CTFontSymbolicTraits, CTLine, kCTFontAttributeName,
    kCTFontVariationAttribute,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::NonNull;

/// Weight applied when a caller does not name one (terminal fonts).
const REGULAR_WEIGHT: u16 = 400;

/// Weights at or above this get the bold trait on system (non-variable)
/// fonts, mirroring DirectWrite's nearest-face matching for 2-face families.
const BOLD_WEIGHT: u16 = 600;

/// OpenType `wght` axis tag as the CoreText variation identifier.
const WGHT_AXIS_TAG: i32 = i32::from_be_bytes(*b"wght");

pub struct CoreTextFontLoader {
    pub fonts: RefCell<Vec<CFRetained<CTFont>>>,
    /// Bundled fonts keyed by every lowercased and whitespace-stripped
    /// name variant (family / full / display / PostScript). Lookups are
    /// exact key matches only, so resolution never depends on map
    /// iteration order.
    pub bundled_cg_fonts: RefCell<HashMap<String, CFRetained<CGFont>>>,
}

impl CoreTextFontLoader {
    pub fn new() -> Self {
        Self {
            fonts: RefCell::new(Vec::new()),
            bundled_cg_fonts: RefCell::new(HashMap::new()),
        }
    }

    /// The bundled font whose name matches `name` exactly (ignoring case),
    /// else after stripping whitespace. No substring matching.
    fn bundled_font(&self, name: &str) -> Option<CFRetained<CGFont>> {
        let map = self.bundled_cg_fonts.borrow();
        map.get(&name.to_lowercase())
            .or_else(|| map.get(&normalize_name(name)))
            .cloned()
    }

    fn resolve(&self, family: &str, size_dip: f32, weight: u16) -> CFRetained<CTFont> {
        let req_name = if family.is_empty() { "Menlo" } else { family };
        let size = size_dip as f64;

        if let Some(cg_font) = self.bundled_font(req_name) {
            return variable_font_at_weight(&cg_font, size, weight);
        }

        let cf_name = CFString::from_str(req_name);
        // SAFETY: a null matrix means "identity"; `cf_name` is a valid string.
        let ct_font = unsafe { CTFont::with_name(&cf_name, size, std::ptr::null()) };

        // Fall back to "Menlo" if the requested family could not be resolved.
        // SAFETY: `family_name` only reads the font's name table.
        let resolved_family = unsafe { ct_font.family_name() }.to_string();
        let ct_font = if !req_name.eq_ignore_ascii_case("Menlo")
            && !resolved_family.eq_ignore_ascii_case(req_name)
        {
            let cf_fallback = CFString::from_str("Menlo");
            // SAFETY: as above.
            unsafe { CTFont::with_name(&cf_fallback, size, std::ptr::null()) }
        } else {
            ct_font
        };

        if weight >= BOLD_WEIGHT {
            let bold = CTFontSymbolicTraits::TraitBold;
            // SAFETY: a null matrix keeps the font's own matrix. `None`
            // (no bold face in the family) keeps the regular face.
            if let Some(bold_font) =
                unsafe { ct_font.copy_with_symbolic_traits(size, std::ptr::null(), bold, bold) }
            {
                return bold_font;
            }
        }
        ct_font
    }
}

impl Default for CoreTextFontLoader {
    fn default() -> Self {
        Self::new()
    }
}

fn normalize_name(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}

/// A `CTFont` for `cg_font` with its `wght` axis set to `weight`. Fonts
/// without that axis ignore the variation and use their only instance.
fn variable_font_at_weight(cg_font: &CGFont, size: f64, weight: u16) -> CFRetained<CTFont> {
    let axis = CFNumber::new_i32(WGHT_AXIS_TAG);
    let value = CFNumber::new_f64(weight as f64);
    let variation = CFDictionary::from_slices(&[&*axis], &[&*value]);
    // SAFETY: CoreText's attribute-name constants are immutable statics
    // initialized by the framework before any user code runs.
    let key = unsafe { kCTFontVariationAttribute };
    let attrs = CFDictionary::from_slices(&[key], &[&*variation]);
    // SAFETY: `attrs` maps `kCTFontVariationAttribute` to a dictionary of
    // CFNumber axis identifiers to CFNumber values, as CoreText documents.
    let desc = unsafe { CTFontDescriptor::with_attributes(attrs.as_opaque()) };
    // SAFETY: a null matrix means "identity"; `desc` is a valid descriptor.
    unsafe { CTFont::with_graphics_font(cg_font, size, std::ptr::null(), Some(&desc)) }
}

#[allow(deprecated)]
impl FontLoader for CoreTextFontLoader {
    fn register_bundled(&self, ttf: &[&'static [u8]]) -> Result<(), FontError> {
        let mut map = self.bundled_cg_fonts.borrow_mut();
        for &bytes in ttf {
            // SAFETY: `bytes` is `'static`, so the pointer / length pair
            // stays valid for as long as CoreFoundation copies from it.
            let Some(cf_data) =
                (unsafe { CFData::new(None, bytes.as_ptr(), bytes.len() as isize) })
            else {
                continue;
            };
            let Some(provider) = CGDataProvider::with_cf_data(Some(&cf_data)) else {
                continue;
            };
            let Some(cg_font) = CGFont::with_data_provider(&provider) else {
                continue;
            };

            // Register with system font manager so CTFontCreateWithName can also find it
            let mut err: *mut CFError = std::ptr::null_mut();
            // SAFETY: `err` is a valid out-pointer for the call's duration.
            let registered = unsafe { CTFontManagerRegisterGraphicsFont(&cg_font, &mut err) };
            if !registered && let Some(err) = NonNull::new(err) {
                // SAFETY: on failure CoreText hands back a +1 retained
                // CFError (Create rule); taking ownership releases it.
                let err = unsafe { CFRetained::from_raw(err) };
                // Registering the same font twice in one process (e.g. two
                // loaders) is expected and harmless.
                if err.code() != CTFontManagerError::AlreadyRegistered.0 {
                    tracing::warn!(
                        code = err.code(),
                        "CTFontManagerRegisterGraphicsFont failed"
                    );
                }
            }

            // Create temporary CTFont to extract all name variants
            // SAFETY: a null matrix means "identity"; the name getters only
            // read the font's name table.
            let temp_ct =
                unsafe { CTFont::with_graphics_font(&cg_font, 12.0, std::ptr::null(), None) };
            let names = unsafe {
                [
                    temp_ct.family_name().to_string(),
                    temp_ct.full_name().to_string(),
                    temp_ct.display_name().to_string(),
                    temp_ct.post_script_name().to_string(),
                ]
            };

            tracing::info!(family = %names[0], full = %names[1], ps = %names[3], "registered bundled font in CoreText");

            for name in &names {
                map.insert(name.to_lowercase(), cg_font.clone());
                map.insert(normalize_name(name), cg_font.clone());
            }
        }
        Ok(())
    }

    fn font(&self, desc: &FontDescriptor) -> Result<FontHandle, FontError> {
        let family = match &desc.source {
            FontSource::Bundled(name) => *name,
            FontSource::System(name) => name.as_str(),
        };
        Ok(self.push(self.resolve(family, desc.size_dip, desc.weight)))
    }

    fn terminal_font(&self, family: &str, size_dip: f32) -> Result<FontHandle, FontError> {
        Ok(self.push(self.resolve(family, size_dip, REGULAR_WEIGHT)))
    }

    fn metrics(&self, font: FontHandle) -> FontMetrics {
        let fonts = self.fonts.borrow();
        let ct_font = fonts
            .get(font.0 as usize)
            .unwrap_or_else(|| panic!("unknown font handle: {:?}", font));

        // SAFETY: the getters only read metrics of a valid font.
        let (ascent, descent, line_gap) = unsafe {
            (
                CTFontGetAscent(ct_font) as f32,
                CTFontGetDescent(ct_font) as f32,
                CTFontGetLeading(ct_font) as f32,
            )
        };
        let cell_width = self.measure(font, "M").unwrap_or(0.0);
        let cell_height = (ascent + descent + line_gap).ceil();
        let baseline = ascent;

        FontMetrics {
            ascent,
            descent,
            line_gap,
            baseline,
            cell_width,
            cell_height,
        }
    }

    fn measure(&self, font: FontHandle, text: &str) -> Result<f32, FontError> {
        if text.is_empty() {
            return Ok(0.0);
        }
        let fonts = self.fonts.borrow();
        let ct_font = fonts
            .get(font.0 as usize)
            .ok_or(FontError::UnknownHandle(font))?;

        let cf_str = CFString::from_str(text);
        // SAFETY: CoreText's attribute-name constants are immutable statics.
        let keys = [unsafe { kCTFontAttributeName }];
        let values: [&CTFont; 1] = [ct_font];
        let dict = CFDictionary::from_slices(&keys, &values);
        // SAFETY: `dict` maps `kCTFontAttributeName` to a CTFont, the value
        // type CoreText expects for that key.
        let attr_str =
            unsafe { CFAttributedString::new(None, Some(&cf_str), Some(dict.as_opaque())) }
                .ok_or_else(|| FontError::Backend("failed to create CFAttributedString".into()))?;
        // SAFETY: `attr_str` is a valid attributed string built above.
        let line = unsafe { CTLine::with_attributed_string(&attr_str) };
        // SAFETY: null out-pointers are documented as "not requested".
        let width = unsafe {
            line.typographic_bounds(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } as f32;
        Ok(width)
    }

    fn system_families(&self) -> Result<Vec<String>, FontError> {
        // SAFETY: `CTFontManagerCopyAvailableFontFamilyNames` always returns
        // a +1 retained array (CoreText docs: "Returns: An array of
        // CFStrings", never NULL — an empty system returns an empty array).
        let names = unsafe { CTFontManagerCopyAvailableFontFamilyNames() };
        // SAFETY: the array's element type is CFString per the API's
        // documented return type; CoreFoundation arrays carry no
        // compile-time element type of their own.
        let names = unsafe { CFRetained::cast_unchecked::<CFArray<CFString>>(names) };

        let mut families: Vec<String> = names
            .iter()
            .map(|name| name.to_string())
            // Hidden system families (e.g. ".SF NS Mono") are an
            // implementation detail Apple never surfaces in font pickers.
            .filter(|name| !name.starts_with('.'))
            .collect();

        // Mirror the D2D loader's sort/dedup rule
        // (`d2d/fonts.rs::system_font_families`): sort case-insensitively,
        // then drop only exact-string duplicates.
        families.sort_by_key(|a| a.to_lowercase());
        families.dedup();
        Ok(families)
    }
}

impl CoreTextFontLoader {
    fn push(&self, ct_font: CFRetained<CTFont>) -> FontHandle {
        let mut fonts = self.fonts.borrow_mut();
        let handle = FontHandle(fonts.len() as u32);
        fonts.push(ct_font);
        handle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coretext_font_loader_resolves_menlo_and_computes_metrics() {
        let loader = CoreTextFontLoader::new();
        let handle = loader.terminal_font("Menlo", 16.0).expect("resolve Menlo");
        let metrics = loader.metrics(handle);

        assert!(
            metrics.cell_width > 5.0 && metrics.cell_width < 20.0,
            "cell_width: {}",
            metrics.cell_width
        );
        assert!(
            metrics.cell_height > 10.0 && metrics.cell_height < 40.0,
            "cell_height: {}",
            metrics.cell_height
        );
        assert!(metrics.ascent > 0.0);
        assert!(metrics.descent > 0.0);
    }

    #[test]
    fn coretext_font_loader_measures_string() {
        let loader = CoreTextFontLoader::new();
        let handle = loader.terminal_font("Menlo", 16.0).expect("resolve Menlo");
        let width = loader
            .measure(handle, "Hello World")
            .expect("measure string");
        let metrics = loader.metrics(handle);

        assert!((width - metrics.cell_width * 11.0).abs() < 2.0);
    }

    const PLUS_JAKARTA_SANS: &[u8] =
        include_bytes!("../../../noriba-gallery/assets/PlusJakartaSans-VariableFont_wght.ttf");
    const JETBRAINS_MONO: &[u8] =
        include_bytes!("../../../noriba-gallery/assets/JetBrainsMono-VariableFont_wght.ttf");

    fn bundled(loader: &CoreTextFontLoader, family: &'static str, weight: u16) -> FontHandle {
        loader
            .font(&FontDescriptor {
                source: FontSource::Bundled(family),
                weight,
                size_dip: 16.0,
            })
            .expect("resolve bundled font")
    }

    fn family_of(loader: &CoreTextFontLoader, handle: FontHandle) -> String {
        let fonts = loader.fonts.borrow();
        // SAFETY: `family_name` only reads the font's name table.
        unsafe { fonts[handle.0 as usize].family_name() }.to_string()
    }

    #[test]
    fn font_weight_is_applied_to_bundled_variable_font() {
        let loader = CoreTextFontLoader::new();
        loader.register_bundled(&[PLUS_JAKARTA_SANS]).unwrap();
        let regular = bundled(&loader, "Plus Jakarta Sans", 400);
        let semibold = bundled(&loader, "Plus Jakarta Sans", 600);

        let text = "Hello World";
        let w_regular = loader.measure(regular, text).unwrap();
        let w_semibold = loader.measure(semibold, text).unwrap();
        assert!(
            w_semibold > w_regular + 0.5,
            "semibold must be wider than regular: regular={w_regular} semibold={w_semibold}"
        );
    }

    #[test]
    fn bundled_name_match_is_exact_or_normalized_only() {
        let loader = CoreTextFontLoader::new();
        loader
            .register_bundled(&[PLUS_JAKARTA_SANS, JETBRAINS_MONO])
            .unwrap();

        let exact = bundled(&loader, "JetBrains Mono", 400);
        assert_eq!(family_of(&loader, exact), "JetBrains Mono");
        let normalized = bundled(&loader, "jetbrainsmono", 400);
        assert_eq!(family_of(&loader, normalized), "JetBrains Mono");

        // A mere substring must not pick an arbitrary bundled font; it
        // resolves through the system lookup (and its Menlo fallback).
        let partial = bundled(&loader, "Mono", 400);
        assert_ne!(family_of(&loader, partial), "JetBrains Mono");
        let partial = bundled(&loader, "Jakarta", 400);
        assert_ne!(family_of(&loader, partial), "Plus Jakarta Sans");
    }

    #[test]
    fn system_families_lists_every_installed_font_sorted_deduped_and_visible() {
        let loader = CoreTextFontLoader::new();
        let families = loader.system_families().expect("system_families");

        assert!(
            families.iter().any(|f| f == "Menlo"),
            "expected Menlo in {families:?}"
        );
        assert!(
            families.iter().any(|f| f == "Monaco"),
            "expected Monaco in {families:?}"
        );
        assert!(
            families.iter().any(|f| f == "Helvetica"),
            "expected a non-monospace system family (Helvetica) in {families:?}"
        );
        assert!(
            families.len() > 20,
            "expected more than the 3-entry stub, got {}: {families:?}",
            families.len()
        );
        assert!(
            !families.iter().any(|f| f.starts_with('.')),
            "hidden families must be excluded: {families:?}"
        );

        let mut sorted = families.clone();
        sorted.sort_by_key(|a| a.to_lowercase());
        assert_eq!(families, sorted, "must be sorted case-insensitively");

        let mut deduped = families.clone();
        deduped.dedup();
        assert_eq!(families, deduped, "must contain no duplicates");
    }

    #[test]
    fn registering_the_same_bundle_twice_succeeds() {
        let first = CoreTextFontLoader::new();
        first.register_bundled(&[JETBRAINS_MONO]).unwrap();
        // The second process-wide registration fails with "already
        // registered" inside CoreText; the loader must swallow (and
        // release) that error and still resolve the font.
        let second = CoreTextFontLoader::new();
        second.register_bundled(&[JETBRAINS_MONO]).unwrap();
        let handle = bundled(&second, "JetBrains Mono", 400);
        assert_eq!(family_of(&second, handle), "JetBrains Mono");
    }
}
