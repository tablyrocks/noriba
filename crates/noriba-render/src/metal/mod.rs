//! macOS Metal render backend stubs.
//!
//! PoC contracts from spec §8:
//! - setLayer: pre-install
//! - drawableSize = bounds × scale
//! - partial redraw = framebufferOnly = false + MTLLoadAction::Load + previous-drawable blit
//! - text color via kCTForegroundColorAttributeName
//! - glyph atlas behind draw_text
//! - SF Mono via NSFont::monospacedSystemFontOfSize:weight:, metrics() from the resolved CTFont
//! 
//! trait adjustments in mac.2 are expected (spec §1)

use crate::backend::{RenderBackend, ShadowFactory, ShadowId, ShadowSpec};
use crate::text_api::FontLoader;
use crate::{Rect, RenderError};
use objc2::rc::Retained;
use objc2_metal::MTLDevice;
use objc2_quartz_core::CAMetalLayer;
use std::rc::Rc;

pub mod canvas;
pub mod frame;

pub use canvas::MetalCanvas;
pub use frame::MetalFrame;

pub struct MetalBackend {
    pub device: Retained<objc2::runtime::ProtocolObject<dyn MTLDevice>>,
    pub layer: Retained<CAMetalLayer>,
}

impl MetalBackend {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        todo!("mac.2: take the NSView / CAMetalLayer")
    }
}

impl ShadowFactory for MetalBackend {
    fn create_shadow(&mut self, _spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
        todo!("mac.2: create_shadow")
    }
}

impl RenderBackend for MetalBackend {
    type Frame<'a> = MetalFrame<'a>;

    fn begin_frame(&mut self, _scale: f32) -> Result<Self::Frame<'_>, RenderError> {
        todo!("mac.2: begin_frame")
    }

    fn begin_partial_frame(
        &mut self,
        _scale: f32,
        _dirty: Rect,
    ) -> Result<Self::Frame<'_>, RenderError> {
        todo!("mac.2: begin_partial_frame")
    }

    fn resize(&mut self, _width_px: u32, _height_px: u32) -> Result<(), RenderError> {
        todo!("mac.2: resize")
    }

    fn font_loader(&self) -> Rc<dyn FontLoader> {
        todo!("mac.2: font_loader")
    }
}
