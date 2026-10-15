use super::*;
use crate::viewer::state::ViewMode;
use noriba_viewer::quote::CopyFormat;

/// Draw the viewer card and register its hit targets. The body is left
/// empty on purpose: the platform WebView covers it.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_viewer_container(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadows: &PhaseShadows,
    hits: &mut HitTestMap,
    rect: Rect,
    tid: TerminalId,
    view: &ViewerHeaderView,
) {
    let card = ViewerContainer::new(rect, view.file_name.clone())
        .with_mode_raw(view.mode == ViewMode::Raw)
        .with_copy_plain(view.copy_format == CopyFormat::Plain)
        .with_updated_alpha(view.updated_alpha)
        .with_status_text(view.status_text.clone())
        .with_pdf(view.is_pdf, view.pdf_page)
        .with_annotations(view.annotation_count, view.annotations_panel);
    hits.push(card.body_rect(), 0.0, WidgetId::ViewerBody(tid));
    // A control dropped at a narrow width has a zero-width rect: no hit.
    for (i, r) in card
        .mode_segments(fonts)
        .iter()
        .enumerate()
        .filter(|(_, r)| r.width > 0.0)
    {
        hits.push(*r, 0.0, WidgetId::ViewerModeSegment(tid, i as u8));
    }
    for (i, r) in card
        .copy_segments(fonts)
        .iter()
        .enumerate()
        .filter(|(_, r)| r.width > 0.0)
    {
        hits.push(*r, 0.0, WidgetId::ViewerCopySegment(tid, i as u8));
    }
    if let Some(r) = card.annotations_rect(fonts) {
        hits.push(
            r,
            Radius::Full.px(r.height),
            WidgetId::ViewerAnnotationsToggle(tid),
        );
    }
    let close = card.close_button().rect;
    hits.push(
        close,
        Radius::Full.px(close.height),
        WidgetId::ViewerClose(tid),
    );
    card.draw(canvas, fonts, palette, &shadows.terminal_glow);
}
