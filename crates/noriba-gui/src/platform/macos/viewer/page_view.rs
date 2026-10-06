//! `NoribaPageView`: the viewer's `WKWebView` subclass (v0.5.0 plan 3). It
//! adds nothing yet; page focus reporting lands here in a later task.

use objc2::rc::Retained;
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_foundation::{MainThreadMarker, NSObjectProtocol, NSRect};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};

define_class!(
    // SAFETY:
    // - WKWebView allows subclassing; nothing is overridden yet.
    // - `NoribaPageView` does not implement `Drop`.
    #[unsafe(super(WKWebView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaPageView"]
    pub struct NoribaPageView;

    unsafe impl NSObjectProtocol for NoribaPageView {}
);

impl NoribaPageView {
    /// A page view at `frame` built from `config`.
    pub(crate) fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        config: &WKWebViewConfiguration,
    ) -> Retained<Self> {
        // SAFETY: `initWithFrame:configuration:` is WKWebView's designated
        // initializer; `config` is a valid configuration and `frame` a
        // finite rect.
        unsafe { msg_send![Self::alloc(mtm), initWithFrame: frame, configuration: config] }
    }
}
