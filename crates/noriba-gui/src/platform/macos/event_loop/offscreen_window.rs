//! Test-only `NSWindow` subclass that AppKit does not pull back on screen
//! (v0.4.18 spec §9.1). A plain `NSWindow` constrains its frame to a visible
//! screen at init and at `orderFront`, and a window that is never ordered
//! front receives no mouse / scroll events from `sendEvent:`; the harness
//! therefore needs a window that can sit at e.g. (-20000, -20000) while still
//! being ordered front.

use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSScreen, NSWindow};
use objc2_foundation::{MainThreadMarker, NSRect};

define_class!(
    // SAFETY:
    // - `NSWindow` has no subclassing requirements beyond overriding
    //   documented methods.
    // - `OffscreenWindow` does not implement `Drop` and has no ivars.
    #[unsafe(super(NSWindow))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaOffscreenWindow"]
    #[derive(Debug)]
    pub struct OffscreenWindow;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for OffscreenWindow {}

    impl OffscreenWindow {
        // SAFETY: matches `-[NSWindow constrainFrameRect:toScreen:]`.
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrain_frame_rect(&self, frame: NSRect, _screen: Option<&NSScreen>) -> NSRect {
            // Keep the requested frame, even when no screen shows it.
            frame
        }
    }
);

impl OffscreenWindow {
    /// `initWithContentRect:styleMask:backing:defer:` for the subclass.
    ///
    /// # Safety
    /// Same contract as `NSWindow::initWithContentRect_styleMask_backing_defer`.
    #[doc(hidden)]
    pub unsafe fn new_with(
        mtm: MainThreadMarker,
        content_rect: NSRect,
        style: objc2_app_kit::NSWindowStyleMask,
        backing: objc2_app_kit::NSBackingStoreType,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm);
        // SAFETY: forwarded to the caller; the signature matches NSWindow's init.
        unsafe {
            msg_send![
                this,
                initWithContentRect: content_rect,
                styleMask: style,
                backing: backing,
                defer: false
            ]
        }
    }
}
