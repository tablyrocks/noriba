//! WKWebView parts shared by every web view hosted in the main window's
//! `ContainerView`: placing the view above the terminal with the body's
//! bottom corners rounded, and the first-responder helpers. They hold no
//! per-page state and never touch a host, so the viewer (and later the
//! browser) keep their own hosts and delegates, and no host borrow is held
//! across the AppKit calls made here.

pub(crate) mod edit;
mod flags_monitor;

pub(crate) use flags_monitor::FlagsMonitor;

use objc2::{ClassType, Message};
use objc2_app_kit::{NSResponder, NSView, NSWindowOrderingMode};
use objc2_quartz_core::{CACornerMask, CALayer};

use noriba_gallery::widgets::ViewerContainer;

use crate::platform::macos::event_loop::{ContainerView, TerminalView};

/// Put `view` in `container` right above `terminal`, hidden, layer-backed
/// and with the body's bottom corners rounded. On `Err` the view is in the
/// container (the caller detaches it).
pub(crate) fn place_in_container(
    container: &ContainerView,
    terminal: &TerminalView,
    view: &NSView,
) -> Result<(), String> {
    view.setHidden(true);
    let terminal_view: &NSView = terminal.as_super();
    container.addSubview_positioned_relativeTo(
        view,
        NSWindowOrderingMode::Above,
        Some(terminal_view),
    );
    view.setWantsLayer(true);
    let Some(layer) = view.layer() else {
        return Err("the WKWebView has no layer".into());
    };
    set_bottom_corners(&layer);
    Ok(())
}

/// Round the two bottom corners of `layer` by the body's radius and clip
/// to them.
fn set_bottom_corners(layer: &CALayer) {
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
}

/// Whether `responder` is `view` or a view inside it (WebKit may make an
/// inner view first responder). Reads only the view hierarchy.
pub(crate) fn responder_in(view: &NSView, responder: &NSResponder) -> bool {
    let mut current = responder.downcast_ref::<NSView>().map(Message::retain);
    while let Some(v) = current {
        if std::ptr::eq(&*v, view) {
            return true;
        }
        // SAFETY: AppKit does not retain a superview for its subview; the
        // chain is in a window's view hierarchy, which keeps it alive
        // on the main thread, and each superview is retained here before
        // any other call.
        current = unsafe { v.superview() };
    }
    false
}

/// Make `view` the container window's first responder (no host borrow is
/// held: the page's responder overrides dispatch to the App).
pub(crate) fn focus_view(container: &ContainerView, view: &NSView) -> bool {
    container
        .window()
        .is_some_and(|w| w.makeFirstResponder(Some(view)))
}
