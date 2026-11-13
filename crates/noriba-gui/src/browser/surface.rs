//! What the App declares to the platform host each frame (the browser's
//! counterpart of `viewer::surface`).

use noriba_viewer::web::WebUrl;

use crate::state::ids::TerminalId;

#[derive(Debug, Clone, PartialEq)]
pub struct BrowserSurfaceSpec {
    pub terminal: TerminalId,
    pub generation: u64,
    pub url: WebUrl,
    pub body_rect_dip: noriba_render::Rect,
    pub scale: f32,
    pub visible: bool,
    pub focus: bool,
    pub background: (u8, u8, u8),
    /// Platform error / crashed text drawn in the body.
    pub status_text: Option<String>,
}
