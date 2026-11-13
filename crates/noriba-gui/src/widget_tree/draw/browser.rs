use super::*;
use crate::browser::pane::PaneFront;
use noriba_gallery::widgets::{BrowserHeader, PaneFace};

use super::super::node::BrowserHeaderView;

/// The gallery's face of a pane front (the two enums are the same two
/// panes; the gallery crate cannot name `PaneFront`).
pub(super) fn pane_face(front: PaneFront) -> PaneFace {
    match front {
        PaneFront::File => PaneFace::File,
        PaneFront::Web => PaneFace::Web,
    }
}

/// The browser card the view describes.
fn card_of(rect: Rect, view: &BrowserHeaderView) -> BrowserHeader {
    BrowserHeader::new(rect, view.url.clone())
        .with_nav(view.can_back, view.can_forward)
        .with_loading(view.loading)
        .with_security(view.security)
        .with_pane_switch(view.pane_switch.map(pane_face))
        .with_status(
            view.notice.as_ref().map(|n| n.text.clone()),
            view.notice.as_ref().and_then(|n| n.action.clone()),
        )
        .with_status_tone(
            view.notice
                .as_ref()
                .map_or(noriba_gallery::widgets::StatusTone::Neutral, |n| n.tone),
        )
        .with_url_highlight(view.url_highlight)
        .with_body_text(view.body_text.clone())
        .with_body_action(view.body_action.clone())
}

/// The page area of the card `rect` shows `view` in: below the header and
/// the notice strip. The web view is laid over exactly this rect.
pub fn browser_body_rect(rect: Rect, view: &BrowserHeaderView) -> Rect {
    card_of(rect, view).body_rect()
}

pub use crate::widget_tree::build::browser::PAGE_CRASHED;

/// Draw the browser card and register its hit targets. The body is left
/// empty on purpose: the platform web view covers it (a body text such as
/// `Page crashed` is drawn by the card itself).
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_browser_container(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadows: &PhaseShadows,
    hits: &mut HitTestMap,
    rect: Rect,
    tid: TerminalId,
    view: &BrowserHeaderView,
) {
    let card = card_of(rect, view);
    // One layout pass for every target (the page body goes first so the
    // controls, pushed later, win where they overlap it).
    let t = card.targets(fonts);
    hits.push(card.body_rect(), 0.0, WidgetId::BrowserBody(tid));
    let mut button = |r: Rect, id: WidgetId| {
        if r.width > 0.0 {
            hits.push(r, Radius::Full.px(r.height), id);
        }
    };
    button(t.back, WidgetId::BrowserBack(tid));
    button(t.forward, WidgetId::BrowserForward(tid));
    button(t.reload, WidgetId::BrowserReloadStop(tid));
    button(t.open, WidgetId::BrowserOpenExternal(tid));
    button(t.close, WidgetId::BrowserClose(tid));
    if t.url.width > 0.0 {
        hits.push(t.url, 0.0, WidgetId::BrowserUrl(tid));
    }
    if let Some(segments) = t.pane {
        for (rect, front) in segments.iter().zip([PaneFront::File, PaneFront::Web]) {
            if rect.width > 0.0 {
                hits.push(*rect, 0.0, WidgetId::PaneSwitch(tid, front));
            }
        }
    }
    if let Some(r) = t.notice_close {
        hits.push(
            r,
            Radius::Full.px(r.height),
            WidgetId::BrowserNoticeClose(tid),
        );
    }
    if let Some(r) = t.notice_action {
        hits.push(r, 0.0, WidgetId::BrowserNoticeAction(tid));
    }
    if let Some(r) = t.body_action {
        hits.push(r, 0.0, WidgetId::BrowserBodyAction(tid));
    }
    card.draw(canvas, fonts, palette, &shadows.terminal_glow);
}
