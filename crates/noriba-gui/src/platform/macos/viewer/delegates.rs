//! The viewer page's WebKit delegate (v0.5.0 plan 3). Installed as the
//! navigation delegate from the start; the navigation policy and the
//! script message handler land here in a later task. WebKit holds a
//! navigation delegate weakly, so `Page` keeps it alive.

use objc2::rc::Retained;
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol};
use objc2_web_kit::WKNavigationDelegate;

define_class!(
    // SAFETY:
    // - NSObject has no subclassing requirements.
    // - `NoribaPageDelegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaPageDelegate"]
    pub struct NoribaPageDelegate;

    unsafe impl NSObjectProtocol for NoribaPageDelegate {}

    // Every WKNavigationDelegate method is optional: none is implemented
    // yet, so WebKit applies its defaults.
    unsafe impl WKNavigationDelegate for NoribaPageDelegate {}
);

impl NoribaPageDelegate {
    pub(crate) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: `init` is NSObject's designated initializer.
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}
