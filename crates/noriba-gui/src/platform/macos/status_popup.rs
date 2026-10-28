//! #144: the status popup panel on macOS (spec §4.3, §5.2, §8-4).
//!
//! A borderless, non-activating `NSPanel` at the pop-up menu level, placed under the menu bar
//! item and kept inside the screen's visible frame. It can become key (keys reach it without
//! activating noriba) and closes when it resigns key. Its content view is layer-hosting like
//! `ModalView` (`setLayer:` before `setWantsLayer:`) and draws through its own redraw scheduler
//! into a `MetalBackend` sharing App's font loader; App draws it (`App::render_status_popup`)
//! whether or not the main window is hidden. Pointer, wheel and key events reach App as
//! `PendingInput::StatusItem` (`status_popup_view.rs`). Built, resized and closed only on the
//! status item's main-queue turn (`status_item.rs`), never while App is borrowed.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSEvent, NSPopUpMenuWindowLevel, NSScreen, NSStatusItem, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect};

use noriba_gallery::widgets::status_popup::POPUP_WIDTH_DIP;
use noriba_render::coretext::CoreTextFontLoader;
use noriba_render::metal::MetalBackend;
use noriba_render::{Canvas, RenderBackend, RenderFrame};

use super::event_loop::TerminalView;
use super::geometry::{cocoa_frame, ns_rect, physical_size, resolve_backing_scale};
use super::redraw::RedrawScheduler;
use super::status_popup_view::{StatusPopupPanel, StatusPopupView};
use super::window::Window;
use crate::cocoa_geometry::CocoaFrame;
use crate::status_item::menu_bar::{is_dismiss_echo, panel_height, panel_origin};

/// The content height of a test panel created before App opened the popup.
const TEST_DEFAULT_HEIGHT_DIP: f32 = 300.0;

thread_local! {
    /// When the panel last closed because it resigned key.
    static DISMISSED_AT: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Whether a menu bar item click is the echo of the dismissal that just closed the panel;
/// consumes the record either way.
pub(super) fn take_dismiss_echo() -> bool {
    DISMISSED_AT
        .take()
        .is_some_and(|at| is_dismiss_echo(at, Instant::now()))
}

/// The panel resigned key while open: an item click right after it is its echo.
pub(super) fn note_dismissed() {
    DISMISSED_AT.set(Some(Instant::now()));
}

/// An open popup panel. The backend is dropped before the view that hosts its layer.
pub(crate) struct Popup {
    backend: MetalBackend,
    view: Retained<StatusPopupView>,
    panel: Retained<StatusPopupPanel>,
    /// The content height App asked for.
    pub(super) content_dip: f32,
    size_dip: (f32, f32),
    scale: f32,
    /// What it was placed by; a resize keeps them.
    anchor: CocoaFrame,
    visible: CocoaFrame,
    /// Made by `Window::test_create_status_popup_hidden`: never ordered in.
    pub(super) test: bool,
}

/// The panel's frame for `content_dip` by `anchor` inside `visible`, and its size in DIPs.
fn placement(anchor: CocoaFrame, visible: CocoaFrame, content_dip: f32) -> (NSRect, (f32, f32)) {
    let width = f64::from(POPUP_WIDTH_DIP);
    let height = panel_height(f64::from(content_dip), visible);
    let (x, y) = panel_origin(anchor, visible, (width, height));
    (
        ns_rect(CocoaFrame::new(x, y, width, height)),
        (POPUP_WIDTH_DIP, height as f32),
    )
}

/// The menu bar item's frame and its screen, or the pointer and the screen under it when there
/// is no item (a test panel).
fn anchor_and_screen(
    mtm: MainThreadMarker,
    item: Option<&NSStatusItem>,
) -> (CocoaFrame, Option<Retained<NSScreen>>) {
    if let Some(window) = item.and_then(|i| i.button(mtm)).and_then(|b| b.window()) {
        return (cocoa_frame(window.frame()), window.screen());
    }
    let p = NSEvent::mouseLocation();
    let anchor = CocoaFrame::new(p.x, p.y, 1.0, 1.0);
    let screen = NSScreen::screens(mtm)
        .to_vec()
        .into_iter()
        .find(|s| {
            let f = cocoa_frame(s.frame());
            p.x >= f.x && p.x < f.x + f.width && p.y >= f.y && p.y < f.y + f.height
        })
        .or_else(|| NSScreen::mainScreen(mtm));
    (anchor, screen)
}

/// Build the panel, its view and Metal backend for `content_dip`, placed under `item`; not
/// ordered in. `test` keeps it off screen for good.
fn build(
    mtm: MainThreadMarker,
    main: &TerminalView,
    item: Option<&NSStatusItem>,
    content_dip: f32,
    fonts: Rc<CoreTextFontLoader>,
    test: bool,
) -> Result<Popup, String> {
    let (anchor, screen) = anchor_and_screen(mtm, item);
    let visible = screen
        .as_ref()
        .map(|s| cocoa_frame(s.visibleFrame()))
        .unwrap_or(CocoaFrame::new(
            anchor.x - 1000.0,
            anchor.y - 1000.0,
            2000.0,
            2000.0,
        ));
    let scale = resolve_backing_scale(None, screen.as_ref().map(|s| s.backingScaleFactor()));
    let (frame, size_dip) = placement(anchor, visible, content_dip);
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    // SAFETY: a freshly allocated panel subclass and a valid style mask.
    let panel = unsafe { StatusPopupPanel::new_with(mtm, frame, style) };
    // SAFETY: the panel's lifetime is managed by `Popup`, not by release-on-close.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setLevel(NSPopUpMenuWindowLevel);
    panel.setHidesOnDeactivate(false);
    panel.setHasShadow(true);
    // Shown on the Space the user is on, also over a full-screen app.
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    if test {
        // A never-shown window must not animate (see `build_main_window`).
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
    }
    let bounds = NSRect::new(NSPoint::new(0.0, 0.0), frame.size);
    let view = StatusPopupView::new(mtm, bounds, main, RedrawScheduler::new());
    panel.setContentView(Some(&view));
    panel.setDelegate(Some(ProtocolObject::from_ref(&*view)));
    let layer = view.metal_layer();
    layer.setContentsScale(scale);
    let mut backend = MetalBackend::new_with_fonts(layer, fonts)
        .map_err(|e| format!("status popup MetalBackend: {e:?}"))?;
    let (w, h) = physical_size(frame.size.width, frame.size.height, scale);
    backend
        .resize(w, h)
        .map_err(|e| format!("status popup resize: {e:?}"))?;
    backend
        .set_dpi(scale as f32)
        .map_err(|e| format!("status popup dpi: {e:?}"))?;
    view.install_render_callback(mtm);
    Ok(Popup {
        backend,
        view,
        panel,
        content_dip,
        size_dip,
        scale: scale as f32,
        anchor,
        visible,
        test,
    })
}

/// The status item turn's `OpenPopup`: build the panel, keep it in the host and show it as the
/// key window. `false` when it could not be built.
pub(super) fn open_for(
    window: &Window,
    mtm: MainThreadMarker,
    item: Option<&NSStatusItem>,
    content_dip: f32,
) -> bool {
    let Some(main) = window.terminal_view() else {
        return false;
    };
    let Some(fonts) = window.with_status_item_host(|h| h.fonts.clone()).flatten() else {
        tracing::error!("status popup: App's fonts were never shared");
        return false;
    };
    let popup = match build(mtm, &main, item, content_dip, fonts, false) {
        Ok(popup) => popup,
        Err(err) => {
            tracing::error!(%err, "status popup panel failed");
            return false;
        }
    };
    let (panel, view) = (popup.panel.clone(), popup.view.clone());
    let stored = window.with_status_item_host(|h| h.popup = Some(popup));
    if stored.is_none() {
        return false;
    }
    // A non-activating panel takes the keys without activating noriba (spec §5.2).
    panel.makeKeyAndOrderFront(None);
    panel.makeFirstResponder(Some(&view));
    view.request_redraw();
    true
}

/// App's content height changed while open: resize the panel and its drawable, keeping it under
/// the item.
pub(super) fn resize(window: &Window, content_dip: f32) {
    let changed = window
        .with_status_item_host(|h| {
            let p = h.popup.as_mut()?;
            p.content_dip = content_dip;
            let (frame, size_dip) = placement(p.anchor, p.visible, content_dip);
            if std::mem::replace(&mut p.size_dip, size_dip) == size_dip {
                return None;
            }
            let (w, h) = physical_size(frame.size.width, frame.size.height, f64::from(p.scale));
            if let Err(err) = p.backend.resize(w, h) {
                tracing::warn!(?err, "status popup resize failed");
            }
            Some((p.panel.clone(), p.view.clone(), frame))
        })
        .flatten();
    if let Some((panel, view, frame)) = changed {
        panel.setFrame_display(frame, true);
        view.request_redraw();
    }
}

/// Close `popup`: its resign-key is not a dismissal, and queued frames become no-ops.
pub(super) fn close(mtm: MainThreadMarker, popup: Popup) {
    popup.view.mark_closing();
    popup.view.clear_render_callback(mtm);
    if !popup.test {
        popup.panel.orderOut(None);
    }
}

/// Draw one frame into the open panel; `f` gets the canvas and the size in DIPs. The host stays
/// borrowed while drawing: Metal never re-enters AppKit.
pub(super) fn draw(window: &Window, f: impl FnOnce(&mut dyn Canvas, (f32, f32))) -> bool {
    window
        .with_status_item_host(|h| {
            let Some(p) = h.popup.as_mut() else {
                return false;
            };
            let (size_dip, scale) = (p.size_dip, p.scale);
            let mut frame = match p.backend.begin_frame(scale) {
                Ok(frame) => frame,
                Err(err) => {
                    tracing::warn!(?err, "status popup begin_frame failed");
                    return false;
                }
            };
            f(frame.canvas(), size_dip);
            match frame.end_frame() {
                Ok(()) => true,
                Err(err) => {
                    tracing::warn!(?err, "status popup end_frame failed");
                    false
                }
            }
        })
        .unwrap_or(false)
}

/// The panel moved to a screen of another backing scale: follow it and repaint.
pub(super) fn backing_changed(window: &Window, scale: f64) {
    let layer = window
        .with_status_item_host(|h| {
            let p = h.popup.as_mut()?;
            p.scale = scale as f32;
            let (w, h) = physical_size(f64::from(p.size_dip.0), f64::from(p.size_dip.1), scale);
            if let Err(err) = p.backend.set_dpi(scale as f32).and(p.backend.resize(w, h)) {
                tracing::warn!(?err, "status popup scale change failed");
            }
            Some((p.view.metal_layer(), p.view.clone()))
        })
        .flatten();
    if let Some((layer, view)) = layer {
        layer.setContentsScale(scale);
        view.request_redraw();
    }
}

impl Window {
    /// Test-only: build this window's popup panel, never ordered in, for the content App last
    /// asked for; App then draws into it. `false` when it could not be built.
    #[doc(hidden)]
    pub fn test_create_status_popup_hidden(&self) -> bool {
        let Some(mtm) = MainThreadMarker::new() else {
            return false;
        };
        let Some(main) = self.terminal_view() else {
            return false;
        };
        let Some((content, Some(fonts))) = self.with_status_item_host(|h| {
            (
                h.recorder_popup_height().unwrap_or(TEST_DEFAULT_HEIGHT_DIP),
                h.fonts.clone(),
            )
        }) else {
            return false;
        };
        let Ok(popup) = build(mtm, &main, None, content, fonts, true) else {
            return false;
        };
        let view = popup.view.clone();
        let old = self
            .with_status_item_host(|h| h.popup.replace(popup))
            .flatten();
        if let Some(old) = old {
            close(mtm, old);
        }
        view.request_redraw();
        true
    }

    /// Test-only: drop the panel `test_create_status_popup_hidden` built.
    #[doc(hidden)]
    pub fn test_destroy_status_popup(&self) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if let Some(popup) = self.with_status_item_host(|h| h.popup.take()).flatten() {
            close(mtm, popup);
        }
    }

    /// Test-only: whether this window has a popup panel.
    #[doc(hidden)]
    pub fn test_status_popup_panel_exists(&self) -> bool {
        self.with_status_item_host(|h| h.popup.is_some())
            .unwrap_or(false)
    }

    /// Test-only: whether the panel is on screen (`None` without one).
    #[doc(hidden)]
    pub fn test_status_popup_panel_visible(&self) -> Option<bool> {
        let panel = self
            .with_status_item_host(|h| h.popup.as_ref().map(|p| p.panel.clone()))
            .flatten()?;
        Some(panel.isVisible())
    }

    /// Test-only: how many frames the panel presented (`None` without one).
    #[doc(hidden)]
    pub fn test_status_popup_present_count(&self) -> Option<u64> {
        self.with_status_item_host(|h| h.popup.as_ref().map(|p| p.backend.present_count()))
            .flatten()
    }
}
