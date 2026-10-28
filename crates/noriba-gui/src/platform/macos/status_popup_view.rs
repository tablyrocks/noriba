//! #144: the AppKit classes of the status popup (`status_popup.rs`): the borderless panel that
//! can become key, and its layer-hosting content view, which reports pointer, wheel, key and
//! resign-key events to App as `PendingInput::StatusItem` and draws through its own redraw
//! scheduler.

use std::cell::{Cell, RefCell};

use objc2::rc::{Retained, Weak};
use objc2::runtime::NSObjectProtocol;
use objc2::{AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBackingStoreType, NSEvent, NSPanel, NSTrackingArea,
    NSTrackingAreaOptions, NSView, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSNotification, NSRect};
use objc2_quartz_core::CAMetalLayer;

use super::event_loop::{PendingInput, TerminalView};
use super::geometry::resolve_backing_scale;
use super::redraw::RedrawScheduler;
use super::status_popup::{backing_changed, note_dismissed};
use super::window::Window;
use crate::status_item::StatusItemInput;
use crate::status_item::menu_bar::{popup_key_for_key_code, wheel_dy};

define_class!(
    // SAFETY:
    // - `NSPanel` has no subclassing requirements beyond overriding documented methods.
    // - `StatusPopupPanel` does not implement `Drop` and has no ivars.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaStatusPopupPanel"]
    pub(crate) struct StatusPopupPanel;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for StatusPopupPanel {}

    impl StatusPopupPanel {
        /// A borderless panel cannot become key by default; this one takes the popup keys.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            false
        }
    }
);

impl StatusPopupPanel {
    /// `initWithContentRect:styleMask:backing:defer:` for the subclass.
    ///
    /// # Safety
    /// Same contract as `NSWindow::initWithContentRect_styleMask_backing_defer`.
    pub(super) unsafe fn new_with(
        mtm: MainThreadMarker,
        content_rect: NSRect,
        style: NSWindowStyleMask,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm);
        // SAFETY: forwarded to the caller; the signature matches NSWindow's init.
        unsafe {
            msg_send![
                this,
                initWithContentRect: content_rect,
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        }
    }
}

/// Instance variables for `StatusPopupView`.
pub(crate) struct StatusPopupViewIvars {
    /// The view hosting `App`. Weak: the main view outlives the panel.
    main: Weak<TerminalView>,
    /// Strong owner of the panel's scheduler (main thread only).
    redraw: RedrawScheduler,
    tracking_area: RefCell<Option<Retained<NSTrackingArea>>>,
    /// Set by `close`: the panel is on its way out and reports nothing more.
    closing: Cell<bool>,
}

define_class!(
    // SAFETY:
    // - NSView has no subclassing requirements beyond what is overridden here.
    // - `StatusPopupView` does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaStatusPopupView"]
    #[ivars = StatusPopupViewIvars]
    pub(crate) struct StatusPopupView;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for StatusPopupView {}

    // SAFETY: the panel's delegate; the method matches the `NSWindowDelegate` selector and only
    // queues a `PendingInput` on the main view.
    unsafe impl NSWindowDelegate for StatusPopupView {
        /// Another window (or app) took the key: the popup closes (spec §4.3).
        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            if !self.ivars().closing.get() {
                note_dismissed();
                self.forward(StatusItemInput::Dismissed);
            }
        }
    }

    impl StatusPopupView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        /// Arrows, Return and Escape; every other key is swallowed (no beep).
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if let Some(key) = popup_key_for_key_code(event.keyCode()) {
                self.forward(StatusItemInput::Key(key));
            }
        }

        /// Taken so the release comes to this view; the click is its release.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let (x, y) = self.event_dip(event);
            self.forward(StatusItemInput::Click { x, y });
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            let (x, y) = self.event_dip(event);
            self.forward(StatusItemInput::Hover { x, y });
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.forward(StatusItemInput::Leave);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let precise = event.hasPreciseScrollingDeltas();
            let delta = if precise {
                event.scrollingDeltaY()
            } else {
                event.deltaY()
            };
            let dy = wheel_dy(delta, precise);
            if dy != 0.0 {
                self.forward(StatusItemInput::Wheel { dy });
            }
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn view_did_change_backing_properties(&self) {
            // SAFETY: Forwarding to the NSView hook first.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            let scale = self.window().map(|w| w.backingScaleFactor());
            if let (Some(window), Some(scale)) = (self.window_services(), scale) {
                backing_changed(&window, resolve_backing_scale(Some(scale), None));
            }
        }

        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            self.install_tracking_area();
            // SAFETY: Forwarding to the NSView hook.
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
        }
    }
);

impl StatusPopupView {
    /// A layer-hosting view drawing through `redraw` (whose callback `install_render_callback`
    /// installs), reporting to `main`.
    pub(super) fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        main: &TerminalView,
        redraw: RedrawScheduler,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(StatusPopupViewIvars {
            main: Weak::new(main),
            redraw,
            tracking_area: RefCell::new(None),
            closing: Cell::new(false),
        });
        // SAFETY: `initWithFrame:` is NSView's designated initializer; `this` is freshly
        // allocated and `frame` is a valid, finite NSRect.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        // `setLayer:` before `setWantsLayer:` (mac.0 spike-02, as `ModalView`): the
        // pre-installed layer is used as is.
        let layer = CAMetalLayer::new();
        this.setLayer(Some(&layer));
        this.setWantsLayer(true);
        this.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        this.install_tracking_area();
        this
    }

    pub(super) fn metal_layer(&self) -> Retained<CAMetalLayer> {
        self.layer()
            .expect("StatusPopupView installs its layer in new()")
            .downcast::<CAMetalLayer>()
            .expect("StatusPopupView's layer is a CAMetalLayer")
    }

    /// Set by `close`: the panel is on its way out and reports nothing more.
    pub(super) fn mark_closing(&self) {
        self.ivars().closing.set(true);
    }

    fn main_view(&self) -> Option<Retained<TerminalView>> {
        self.ivars().main.load()
    }

    fn window_services(&self) -> Option<Window> {
        self.main_view()?.window_services_handle()
    }

    /// Point the panel's scheduler at the main view's popup render. The closure holds this view
    /// weakly, so the scheduler (owned by the view) does not keep it alive.
    pub(super) fn install_render_callback(&self, mtm: MainThreadMarker) {
        let view = Weak::new(self);
        self.ivars().redraw.set_render_callback(
            mtm,
            Box::new(move || {
                if let Some(view) = view.load()
                    && let Some(main) = view.main_view()
                {
                    main.render_status_popup_now(&view.ivars().redraw);
                }
            }),
        );
    }

    pub(super) fn clear_render_callback(&self, mtm: MainThreadMarker) {
        self.ivars().redraw.clear_render_callback(mtm);
    }

    pub(super) fn request_redraw(&self) {
        self.ivars().redraw.request();
    }

    /// Queue `input` on the main view (and apply it if the host is free).
    fn forward(&self, input: StatusItemInput) {
        if self.ivars().closing.get() {
            return;
        }
        if let Some(main) = self.main_view() {
            main.dispatch(PendingInput::StatusItem(input));
        }
    }

    /// The event's location in this (flipped) view, in DIPs from the top-left.
    fn event_dip(&self, event: &NSEvent) -> (f32, f32) {
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        (p.x as f32, p.y as f32)
    }

    /// Replace the hover tracking area. Active always: the panel takes the key without
    /// activating noriba. No `RefCell` borrow is held across the AppKit calls.
    fn install_tracking_area(&self) {
        let old = self.ivars().tracking_area.borrow_mut().take();
        if let Some(old) = old {
            self.removeTrackingArea(&old);
        }
        let options = NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the owner is this view, which implements the `mouseMoved:` / `mouseExited:`
        // messages the options request; the tracking area does not retain its owner, and the
        // view removes the area before replacing it. No user info is passed.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                options,
                Some(self),
                None,
            )
        };
        self.addTrackingArea(&area);
        *self.ivars().tracking_area.borrow_mut() = Some(area);
    }
}
