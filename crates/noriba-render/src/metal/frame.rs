use super::MetalBackend;
use crate::RenderError;
use crate::backend::RenderFrame;
use crate::canvas::Canvas;

pub struct MetalFrame<'a> {
    pub backend: &'a mut MetalBackend,
}

impl<'a> RenderFrame for MetalFrame<'a> {
    fn canvas(&mut self) -> &mut dyn Canvas {
        todo!("mac.2: canvas")
    }

    fn end_frame(self) -> Result<(), RenderError> {
        todo!("mac.2: end_frame")
    }
}
