use objc2_metal::{MTLCommandBuffer, MTLCommandEncoder};

use super::MetalBackend;
use super::canvas::MetalCanvas;
use crate::RenderError;
use crate::backend::RenderFrame;
use crate::canvas::Canvas;

pub struct MetalFrame<'a> {
    pub backend: &'a mut MetalBackend,
    pub canvas: MetalCanvas,
    pub ended: bool,
}

impl<'a> RenderFrame for MetalFrame<'a> {
    fn canvas(&mut self) -> &mut dyn Canvas {
        &mut self.canvas
    }

    fn end_frame(mut self) -> Result<(), RenderError> {
        self.ended = true;
        self.canvas.encoder.endEncoding();
        if let Some(err) = self.canvas.error.take() {
            // D18: a deferred op error means the frame is not presented.
            self.backend.current_drawable = None;
            self.backend.current_command_buffer = None;
            return Err(err);
        }
        if let (Some(drawable), Some(cmd_buf)) = (
            self.backend.current_drawable.take(),
            self.backend.current_command_buffer.take(),
        ) {
            cmd_buf.presentDrawable(objc2::runtime::ProtocolObject::from_ref(&*drawable));
            cmd_buf.commit();
            self.backend.present_count += 1;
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
    }
}
