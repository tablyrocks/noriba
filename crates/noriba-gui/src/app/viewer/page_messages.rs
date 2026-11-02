//! PDF and image page message handlers on `App`.

use noriba_viewer::protocol::PdfErrorKind;

use crate::app::App;
use crate::state::ids::TerminalId;
use crate::viewer::state::DocStatus;
use crate::viewer::surface::PDF_UNSUPPORTED_TEXT;

impl App {
    pub(super) fn on_viewer_pdf_position(
        &mut self,
        tid: TerminalId,
        version: u64,
        page: u32,
        pages: u32,
        y_ratio: f32,
        zoom: Option<f32>,
    ) {
        if let Some(s) = self.state.viewer.get_mut(tid)
            && version == s.version
        {
            s.pdf_view = Some(
                crate::viewer::state::PdfView {
                    page,
                    pages,
                    y_ratio,
                    zoom,
                }
                .sanitized(),
            );
            self.mark_dirty();
            self.invalidate(); // the header's page indicator
        }
    }

    pub(super) fn on_viewer_pdf_info(&mut self, tid: TerminalId, version: u64, pages: u32) {
        if let Some(s) = self.state.viewer.get_mut(tid)
            && version == s.version
        {
            if let Some(v) = s.pdf_view.as_mut() {
                v.pages = pages;
            } else {
                s.pdf_view = Some(crate::viewer::state::PdfView {
                    page: 1,
                    pages,
                    y_ratio: 0.0,
                    zoom: None,
                });
            }
            self.invalidate();
        }
    }

    pub(super) fn on_viewer_image_info(
        &mut self,
        tid: TerminalId,
        version: u64,
        width: u32,
        height: u32,
    ) {
        if let Some(s) = self.state.viewer.get_mut(tid)
            && version == s.version
        {
            let zoom = s.image_view.and_then(|v| v.zoom);
            s.image_view = Some(crate::viewer::state::ImageView {
                width,
                height,
                zoom,
                x_ratio: s.image_view.map_or(0.0, |v| v.x_ratio),
                y_ratio: s.image_view.map_or(0.0, |v| v.y_ratio),
            });
            self.invalidate(); // the header's zoom
        }
    }

    pub(super) fn on_viewer_image_view(
        &mut self,
        tid: TerminalId,
        version: u64,
        zoom: Option<f32>,
        x_ratio: f32,
        y_ratio: f32,
    ) {
        if let Some(s) = self.state.viewer.get_mut(tid)
            && version == s.version
        {
            let (width, height) = s.image_view.map_or((0, 0), |v| (v.width, v.height));
            s.image_view = Some(
                crate::viewer::state::ImageView {
                    width,
                    height,
                    zoom,
                    x_ratio,
                    y_ratio,
                }
                .sanitized(),
            );
            self.invalidate();
        }
    }

    pub(super) fn on_viewer_image_error(&mut self, tid: TerminalId, version: u64) {
        if let Some(s) = self.state.viewer.get_mut(tid)
            && version == s.version
        {
            s.status = DocStatus::NotImage;
            self.invalidate();
        }
    }

    pub(super) fn on_viewer_pdf_error(
        &mut self,
        tid: TerminalId,
        version: Option<u64>,
        error: PdfErrorKind,
        message: String,
    ) {
        if let Some(s) = self.state.viewer.get_mut(tid)
            && version.is_none_or(|v| v == s.version)
        {
            s.status = DocStatus::Error(match error {
                PdfErrorKind::Unsupported => PDF_UNSUPPORTED_TEXT.to_string(),
                PdfErrorKind::Open => message,
            });
            // Spec §3.7: warned once, not on every report.
            if error == PdfErrorKind::Unsupported && !self.state.viewer.unsupported_warned {
                self.state.viewer.unsupported_warned = true;
                tracing::warn!("viewer: the WebKit is too old for pdf.js");
            }
            self.invalidate();
        }
    }
}
