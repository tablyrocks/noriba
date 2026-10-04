//! `ModalView` (v0.4.20 spec §4): the content view of one modal sheet. It
//! owns the sheet's `CAMetalLayer` and redraw scheduler and interprets no
//! input: everything is handed to the main `TerminalView`, whose `MacHost`
//! owns `App` (borrow rules: module doc of `event_loop`). Input selectors
//! are added in Task 5, window-delegate ones in Task 6.

use std::cell::Cell;

use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView, NSWindowDelegate};
use objc2_foundation::{MainThreadMarker, NSObjectProtocol, NSRect};
use objc2_quartz_core::CAMetalLayer;

use crate::platform::macos::redraw::RedrawScheduler;

use super::TerminalView;

/// Instance variables for `ModalView`.
pub struct ModalViewIvars {
    /// The view hosting `App`. Weak: the main view outlives its sheets.
    pub(crate) main: Weak<TerminalView>,
    /// Stack position of this sheet's modal (`App::render_modal_surface`).
    pub(crate) index: Cell<usize>,
    /// Strong owner of this sheet's scheduler (main thread only).
    pub(crate) redraw: RedrawScheduler,
}

define_class!(
    // SAFETY:
    // - NSView has no subclassing requirements beyond what is overridden
    //   here.
    // - `ModalView` does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaModalView"]
    #[ivars = ModalViewIvars]
    pub struct ModalView;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for ModalView {}

    // SAFETY: the delegate methods are added in Task 6; adopting the
    // protocol has no requirement by itself (every method is optional).
    unsafe impl NSWindowDelegate for ModalView {}

    impl ModalView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }
    }
);

impl ModalView {
    /// A layer-hosting view for the sheet at stack `index`, drawing through
    /// `redraw` (whose callback `install_render_callback` installs).
    pub(crate) fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        main: &TerminalView,
        index: usize,
        redraw: RedrawScheduler,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ModalViewIvars {
            main: Weak::new(main),
            index: Cell::new(index),
            redraw,
        });
        // SAFETY: `initWithFrame:` is NSView's designated initializer; `this`
        // is freshly allocated and `frame` is a valid, finite NSRect.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        // `setLayer:` before `setWantsLayer:` (mac.0 spike-02, as
        // TerminalView): the pre-installed layer is used as is.
        let layer = CAMetalLayer::new();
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
            .expect("ModalView installs its layer in new()")
            .downcast::<CAMetalLayer>()
            .expect("ModalView's layer is a CAMetalLayer")
    }

    /// The main `TerminalView`, while it is alive.
    pub(crate) fn main_view(&self) -> Option<Retained<TerminalView>> {
        self.ivars().main.load()
    }

    /// Point this sheet's scheduler at the main view's modal render. The
    /// closure holds this view weakly, so the scheduler (owned by the view)
    /// does not keep it alive.
    pub(crate) fn install_render_callback(&self, mtm: MainThreadMarker) {
        let view = Weak::new(self);
        self.ivars().redraw.set_render_callback(
            mtm,
            Box::new(move || {
                if let Some(view) = view.load()
                    && let Some(main) = view.main_view()
                {
                    main.render_modal_now(view.ivars().index.get(), &view.ivars().redraw);
                }
            }),
        );
    }

    /// Drop the render callback; a queued frame becomes a no-op.
    pub(crate) fn clear_render_callback(&self, mtm: MainThreadMarker) {
        self.ivars().redraw.clear_render_callback(mtm);
    }

    /// Queue one coalesced frame of this sheet.
    pub(crate) fn request_redraw(&self) {
        self.ivars().redraw.request();
    }
}
