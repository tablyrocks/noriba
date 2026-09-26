//! macOS CoreText font loader stub.

use std::cell::RefCell;
use objc2_core_text::CTFont;
use objc2_core_foundation::CFRetained;
use crate::text_api::{FontLoader, FontDescriptor, FontHandle, FontMetrics, FontError};

pub struct CoreTextFontLoader {
    pub fonts: RefCell<Vec<CFRetained<CTFont>>>,
}

impl FontLoader for CoreTextFontLoader {
    fn register_bundled(&self, _ttf: &[&'static [u8]]) -> Result<(), FontError> {
        todo!("mac.2: register_bundled")
    }

    fn font(&self, _desc: &FontDescriptor) -> Result<FontHandle, FontError> {
        todo!("mac.2: font")
    }

    fn terminal_font(&self, _family: &str, _size_dip: f32) -> Result<FontHandle, FontError> {
        todo!("mac.2: terminal_font")
    }

    fn metrics(&self, _font: FontHandle) -> FontMetrics {
        todo!("mac.2: metrics")
    }

    fn measure(&self, _font: FontHandle, _text: &str) -> Result<f32, FontError> {
        todo!("mac.2: measure")
    }

    fn system_families(&self) -> Result<Vec<String>, FontError> {
        todo!("mac.2: system_families")
    }
}
