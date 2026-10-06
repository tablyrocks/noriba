//! v0.5.0 plan 3: the viewer WKWebView behind `Window::set_viewer_surface`.
//! Created on the first visible declaration, then hidden and reused
//! (spike M8: destroying it gives no memory back). Everything here runs on
//! `apply_viewer`'s own main-queue turn or in WebKit callbacks, never while
//! the App is borrowed; results for the App go through
//! `TerminalView::dispatch(PendingInput::..)`. No `ViewerHost` borrow is
//! ever held across an AppKit / WebKit call.

mod delegates;
mod page_view;

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, MainThreadOnly};
use objc2_app_kit::{NSView, NSWindowOrderingMode};
use objc2_foundation::{
    MainThreadMarker, NSNumber, NSObjectNSKeyValueCoding, NSPoint, NSRect, NSSize, NSString,
};
use objc2_quartz_core::CACornerMask;
use objc2_web_kit::{WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};

use noriba_gallery::widgets::ViewerContainer;

use crate::platform::macos::event_loop::{ContainerView, PendingInput, TerminalView};
use crate::platform::macos::window::Window;
use crate::viewer::surface::ViewerSurfaceSpec;

/// What the body shows when the WKWebView cannot be created (spec §4.7).
pub(crate) const UNAVAILABLE_TEXT: &str = "ビューアを表示できません (WebView を作れませんでした)";

/// The live page: the web view and what was last applied to it.
pub(crate) struct Page {
    pub(crate) web: Retained<page_view::NoribaPageView>,
    /// Kept alive here: WebKit holds its navigation delegate weakly.
    _delegate: Retained<delegates::NoribaPageDelegate>,
    /// The frame last set on `web` (container points).
    frame: Option<NSRect>,
    /// The `hidden` state last set on `web`.
    hidden: Option<bool>,
}

impl Page {
    /// The page as a plain `WKWebView`.
    pub(crate) fn web_view(&self) -> Retained<WKWebView> {
        Retained::into_super(self.web.clone())
    }
}

/// The viewer page of one main window (`Window`'s AppKit backing).
#[derive(Default)]
pub(crate) struct ViewerHost {
    /// The App asked for a WKWebView (`Window::enable_viewer`).
    pub(crate) enabled: bool,
    /// The latest declaration.
    pub(crate) declared: Option<ViewerSurfaceSpec>,
    pub(crate) page: Option<Page>,
    /// Why the page could not be created; never retried.
    pub(crate) failed: Option<String>,
    /// An `apply_viewer` turn is already queued.
    pub(crate) queued: bool,
}

/// One main-queue turn: create the page on the first visible declaration,
/// then place and show / hide it. Never called with the App borrowed.
pub(crate) fn apply_viewer(
    host: &RefCell<ViewerHost>,
    container: &ContainerView,
    terminal: &TerminalView,
) {
    // Take what is needed out of the RefCell before any AppKit / WebKit call.
    let (spec, needs_page) = {
        let mut h = host.borrow_mut();
        h.queued = false;
        let want = h.declared.as_ref().is_some_and(|s| s.visible);
        let needs = h.enabled && want && h.page.is_none() && h.failed.is_none();
        (h.declared.clone(), needs)
    };
    if needs_page {
        match create_page(container, terminal) {
            Ok(page) => {
                host.borrow_mut().page = Some(page);
                terminal.dispatch(PendingInput::ViewerCreated);
            }
            Err(e) => {
                tracing::warn!(error = %e, "viewer WKWebView unavailable");
                host.borrow_mut().failed = Some(e);
                terminal.dispatch(PendingInput::ViewerUnavailable(UNAVAILABLE_TEXT.into()));
            }
        }
    }
    let Some((web, old_frame, old_hidden)) = host
        .borrow()
        .page
        .as_ref()
        .map(|p| (p.web.clone(), p.frame, p.hidden))
    else {
        return;
    };
    let visible = spec.as_ref().is_some_and(|s| s.visible);
    if let Some(f) = spec.as_ref().map(body_frame)
        && old_frame != Some(f)
    {
        web.setFrame(f);
        if let Some(p) = host.borrow_mut().page.as_mut() {
            p.frame = Some(f);
        }
    }
    if old_hidden != Some(!visible) {
        web.setHidden(!visible);
        if let Some(p) = host.borrow_mut().page.as_mut() {
            p.hidden = Some(!visible);
        }
    }
}

/// The body rect in the (flipped) container's points: DIP on macOS.
pub(crate) fn body_frame(spec: &ViewerSurfaceSpec) -> NSRect {
    let r = spec.body_rect_dip;
    NSRect::new(
        NSPoint::new(f64::from(r.x), f64::from(r.y)),
        NSSize::new(f64::from(r.width), f64::from(r.height)),
    )
}

/// Build the WKWebView (non-persistent data store: nothing under
/// `~/Library`), put it in `container` right above `terminal`, transparent
/// and with the body's bottom corners rounded. It starts hidden at a zero
/// frame; `apply_viewer` places and shows it.
fn create_page(container: &ContainerView, terminal: &TerminalView) -> Result<Page, String> {
    let mtm: MainThreadMarker = container.mtm();
    // SAFETY: main thread (`mtm`); the configuration is fresh and the data
    // store is set before any web view is created from it.
    let config = unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        config
    };
    let web = page_view::NoribaPageView::new(mtm, NSRect::ZERO, &config);
    let delegate = delegates::NoribaPageDelegate::new(mtm);
    // SAFETY: `delegate` is a live WKNavigationDelegate, kept alive by
    // `Page` for as long as the web view exists.
    unsafe { web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
    // SAFETY: `drawsBackground` is a KVC key WKWebView supports on macOS
    // (there is no public setter); the value is an NSNumber BOOL.
    unsafe {
        web.setValue_forKey(
            Some(&NSNumber::new_bool(false)),
            &NSString::from_str("drawsBackground"),
        )
    };
    web.setHidden(true);
    let view: &NSView = web.as_super().as_super();
    let terminal_view: &NSView = terminal.as_super();
    container.addSubview_positioned_relativeTo(
        view,
        NSWindowOrderingMode::Above,
        Some(terminal_view),
    );
    view.setWantsLayer(true);
    let Some(layer) = view.layer() else {
        view.removeFromSuperview();
        return Err("the WKWebView has no layer".into());
    };
    layer.setCornerRadius(f64::from(ViewerContainer::BODY_RADIUS_PX));
    layer.setMasksToBounds(true);
    // The corner mask is in the layer's own coordinates: its MinY edge is
    // the bottom on screen unless the layer renders flipped.
    let bottom = if layer.contentsAreFlipped() {
        CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner
    } else {
        CACornerMask::LayerMinXMinYCorner | CACornerMask::LayerMaxXMinYCorner
    };
    layer.setMaskedCorners(bottom);
    Ok(Page {
        web,
        _delegate: delegate,
        frame: None,
        hidden: Some(true),
    })
}

/// Release the page: take it out of the host, then remove it from the view
/// tree (the test harness's teardown; the app-exit path follows in a later
/// task). The viewer is also disabled and the declaration dropped in the
/// same borrow, so an `apply_viewer` turn still queued finds nothing to
/// create. The host borrow ends before the AppKit call.
pub(crate) fn shutdown(window: &Window) {
    let page = window
        .with_viewer_host(|h| {
            h.enabled = false;
            h.declared = None;
            h.page.take()
        })
        .flatten();
    if let Some(page) = page {
        page.web.removeFromSuperview();
    }
}
