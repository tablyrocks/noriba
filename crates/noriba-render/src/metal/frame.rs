use objc2_metal::{MTLCommandBuffer, MTLCommandEncoder, MTLTexture};
use objc2_quartz_core::CAMetalDrawable;

use super::MetalBackend;
use super::canvas::MetalCanvas;
use crate::RenderError;
use crate::backend::RenderFrame;
use crate::canvas::Canvas;

pub struct MetalFrame<'a> {
    pub backend: &'a mut MetalBackend,
    pub canvas: MetalCanvas,
    pub ended: bool,
    /// Opened through the partial path (counts toward `partial_frame_count`).
    pub partial: bool,
    /// The scale this frame was drawn at, stored with the retained texture.
    pub scale: f32,
}

impl<'a> RenderFrame for MetalFrame<'a> {
    fn canvas(&mut self) -> &mut dyn Canvas {
        &mut self.canvas
    }

    fn end_frame(mut self) -> Result<(), RenderError> {
        self.ended = true;
        self.canvas.encoder.endEncoding();
        if let Some(err) = self.canvas.error.take() {
            // D18: a deferred op error means the frame is not presented,
            // so the screen may no longer match what was retained last —
            // force the next frame to be full.
            self.backend.current_drawable = None;
            self.backend.current_command_buffer = None;
            self.backend.last_presented = None;
            return Err(err);
        }
        if let (Some(drawable), Some(cmd_buf)) = (
            self.backend.current_drawable.take(),
            self.backend.current_command_buffer.take(),
        ) {
            let texture = drawable.texture();
            cmd_buf.presentDrawable(objc2::runtime::ProtocolObject::from_ref(&*drawable));
            cmd_buf.commit();
            self.backend.present_count += 1;
            if self.partial {
                self.backend.partial_frame_count += 1;
            }
            // The texture's own dims, not the layer's `drawableSize`: the
            // layer may have been resized while this drawable was in flight.
            let size_px = (texture.width() as u32, texture.height() as u32);
            self.backend.last_presented = Some(super::RetainedFrame {
                texture,
                size_px,
                scale: self.scale,
            });
        }
        Ok(())
    }
}

impl<'a> Drop for MetalFrame<'a> {
    fn drop(&mut self) {
        if self.ended {
            return;
        }
        self.canvas.encoder.endEncoding();
        // Not presented: be conservative, the next frame is full.
        self.backend.last_presented = None;
    }
}
