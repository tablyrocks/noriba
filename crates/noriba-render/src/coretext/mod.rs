use crate::text_api::{FontDescriptor, FontError, FontHandle, FontLoader, FontMetrics, FontSource};
use objc2_core_foundation::{CFAttributedString, CFDictionary, CFRetained, CFString};
#[allow(deprecated)]
use objc2_core_text::{
    CTFont, CTFontCreateWithName, CTFontGetAscent, CTFontGetDescent, CTFontGetLeading, CTLine,
    kCTFontAttributeName,
};
use std::cell::RefCell;

pub struct CoreTextFontLoader {
    pub fonts: RefCell<Vec<CFRetained<CTFont>>>,
}

impl CoreTextFontLoader {
    pub fn new() -> Self {
        Self {
            fonts: RefCell::new(Vec::new()),
        }
    }
}

impl Default for CoreTextFontLoader {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(deprecated)]
impl FontLoader for CoreTextFontLoader {
    fn register_bundled(&self, _ttf: &[&'static [u8]]) -> Result<(), FontError> {
        Ok(())
    }

    fn font(&self, desc: &FontDescriptor) -> Result<FontHandle, FontError> {
        let family = match &desc.source {
            FontSource::Bundled(name) => *name,
            FontSource::System(name) => name.as_str(),
        };
        self.terminal_font(family, desc.size_dip)
    }

    fn terminal_font(&self, family: &str, size_dip: f32) -> Result<FontHandle, FontError> {
        let req_name = if family.is_empty() { "Menlo" } else { family };
        let cf_name = CFString::from_str(req_name);
        let ct_font = unsafe { CTFontCreateWithName(&cf_name, size_dip as f64, std::ptr::null()) };

        // Fall back to "Menlo" if the requested family could not be resolved.
        let resolved_family = unsafe { ct_font.family_name() }.to_string();
        let ct_font = if !req_name.eq_ignore_ascii_case("Menlo")
            && !resolved_family.eq_ignore_ascii_case(req_name)
        {
            let cf_fallback = CFString::from_str("Menlo");
            unsafe { CTFontCreateWithName(&cf_fallback, size_dip as f64, std::ptr::null()) }
        } else {
            ct_font
        };

        let mut fonts = self.fonts.borrow_mut();
        let handle = FontHandle(fonts.len() as u32);
        fonts.push(ct_font);
        Ok(handle)
    }

    fn metrics(&self, font: FontHandle) -> FontMetrics {
        let fonts = self.fonts.borrow();
        let ct_font = fonts
            .get(font.0 as usize)
            .unwrap_or_else(|| panic!("unknown font handle: {:?}", font));

        let ascent = unsafe { CTFontGetAscent(ct_font) } as f32;
        let descent = unsafe { CTFontGetDescent(ct_font) } as f32;
        let line_gap = unsafe { CTFontGetLeading(ct_font) } as f32;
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
        let keys = [unsafe { kCTFontAttributeName }];
        let values: [&CTFont; 1] = [ct_font];
        let dict = CFDictionary::from_slices(&keys, &values);
        let attr_str =
            unsafe { CFAttributedString::new(None, Some(&cf_str), Some(dict.as_opaque())) }
                .ok_or_else(|| FontError::Backend("failed to create CFAttributedString".into()))?;
        let line = unsafe { CTLine::with_attributed_string(&attr_str) };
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
        Ok(vec!["Menlo".into(), "Monaco".into(), "SF Mono".into()])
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
}
