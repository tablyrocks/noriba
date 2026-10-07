//! `OverlayView` (`NoribaOverlayView`, v0.5.0 spec §4.7): a transparent,
//! layer-hosting view above the viewer page, on which the App draws the
//! toasts so the WKWebView never hides them. It takes the pointer only
//! inside the toast rects the last frame drew (`hitTest:`); everywhere
//! else AppKit finds the page or the terminal below. The mouse events it
//! takes go to the terminal view's own handlers (the router), which read
//! the location from the event's window coordinates, so no conversion is
//! needed here. It never takes keys (`acceptsFirstResponder` is NO).

use std::cell::RefCell;

use objc2::rc::{Retained, Weak};
use objc2::{ClassType, DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSEvent, NSResponder, NSView};
use objc2_foundation::{MainThreadMarker, NSObjectProtocol, NSPoint, NSRect};
use objc2_quartz_core::CAMetalLayer;

use noriba_render::Rect;

use crate::platform::macos::event_loop::TerminalView;

/// Instance variables for `OverlayView`.
pub struct OverlayViewIvars {
    /// Where the mouse events go (weak: the view hierarchy owns it).
    terminal: Weak<TerminalView>,
    /// The toast rects of the last frame, in this view's (flipped) points,
    /// which are the widget tree's DIP.
    hit_rects: RefCell<Vec<Rect>>,
}

define_class!(
    // SAFETY:
    // - NSView has no subclassing requirements beyond what is overridden
    //   here; `hitTest:` returns `self` or nil, as NSView's contract allows.
    // - `OverlayView` does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaOverlayView"]
    #[ivars = OverlayViewIvars]
    pub struct OverlayView;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for OverlayView {}

    impl OverlayView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            false
        }

        /// A toast is clickable while the window is inactive, as the
        /// terminal is.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        /// `point` is in the superview's coordinates: `self` inside a toast
        /// rect, nil everywhere else (the views below get the event).
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            self.takes_point(point)
                .then(|| Retained::into_super(self.retain()))
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.forward(event, |t, e| t.mouseDown(e));
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.forward(event, |t, e| t.mouseDragged(e));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.forward(event, |t, e| t.mouseUp(e));
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.forward(event, |t, e| t.rightMouseDown(e));
        }

        #[unsafe(method(rightMouseDragged:))]
        fn right_mouse_dragged(&self, event: &NSEvent) {
            self.forward(event, |t, e| t.rightMouseDragged(e));
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.forward(event, |t, e| t.rightMouseUp(e));
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            self.forward(event, |t, e| t.scrollWheel(e));
        }
    }
);

impl OverlayView {
    /// A transparent overlay at `frame` (the container's bounds), following
    /// the container's size, handing its mouse events to `terminal`.
    pub(crate) fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        terminal: &TerminalView,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(OverlayViewIvars {
            terminal: Weak::new(terminal),
            hit_rects: RefCell::new(Vec::new()),
        });
        // SAFETY: `initWithFrame:` is NSView's designated initializer; `this`
        // is freshly allocated and `frame` is a valid, finite NSRect.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        // `setLayer:` before `setWantsLayer:` (mac.0 spike-02, as
        // TerminalView / ModalView): the pre-installed layer is used as is.
        let layer = CAMetalLayer::new();
        layer.setOpaque(false);
        this.setLayer(Some(&layer));
        this.setWantsLayer(true);
        this.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        this
    }

    /// Downcasts `self.layer()` back to the `CAMetalLayer` `new` installed.
    pub(crate) fn metal_layer(&self) -> Retained<CAMetalLayer> {
        self.layer()
            .expect("OverlayView installs its layer in new()")
            .downcast::<CAMetalLayer>()
            .expect("OverlayView's layer is a CAMetalLayer")
    }

    /// The toast rects (DIP, flipped) the overlay takes the pointer in.
    /// Touches only this view's own state, never AppKit.
    pub(crate) fn set_hit_rects(&self, rects: Vec<Rect>) {
        *self.ivars().hit_rects.borrow_mut() = rects;
    }

    /// Whether `(x, y)` (this view's points) is inside a toast rect.
    pub(crate) fn contains(&self, x: f64, y: f64) -> bool {
        self.ivars().hit_rects.borrow().iter().any(|r| {
            let (l, t) = (f64::from(r.x), f64::from(r.y));
            x >= l && x < l + f64::from(r.width) && y >= t && y < t + f64::from(r.height)
        })
    }

    /// `hitTest:`'s decision for `point` in the superview's coordinates.
    fn takes_point(&self, point: NSPoint) -> bool {
        if self.isHidden() {
            return false;
        }
        // SAFETY: a view in a hierarchy; AppKit keeps the superview alive
        // on the main thread for the duration of the hit test.
        let parent = unsafe { self.superview() };
        let local = self.convertPoint_fromView(point, parent.as_deref());
        self.contains(local.x, local.y)
    }

    /// Hand `event` to the terminal view's handler for the same selector.
    fn forward(&self, event: &NSEvent, f: impl FnOnce(&NSResponder, &NSEvent)) {
        if let Some(terminal) = self.ivars().terminal.load() {
            let view: &NSView = terminal.as_super();
            f(view, event);
        }
    }
}
