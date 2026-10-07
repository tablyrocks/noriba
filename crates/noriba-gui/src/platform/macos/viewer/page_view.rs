//! `NoribaPageView`: the viewer's `WKWebView` subclass (v0.5.0 plan 3). It
//! reports the page's real focus to the App: `becomeFirstResponder` /
//! `resignFirstResponder` dispatch `PendingInput::ViewerFocus` through the
//! terminal view (queued while the App is busy).

use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{MainThreadMarker, NSObjectProtocol, NSRect};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};

use crate::platform::macos::event_loop::{PendingInput, TerminalView};

pub struct PageViewIvars {
    /// Where focus changes go (weak: the view owns the App, which owns the
    /// window services that own the page).
    terminal: Weak<TerminalView>,
}

define_class!(
    // SAFETY:
    // - WKWebView allows subclassing; the two responder overrides call
    //   `super` and only add a report.
    // - `NoribaPageView` does not implement `Drop`.
    #[unsafe(super(WKWebView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaPageView"]
    #[ivars = PageViewIvars]
    pub struct NoribaPageView;

    unsafe impl NSObjectProtocol for NoribaPageView {}

    impl NoribaPageView {
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            // SAFETY: forwarding to WKWebView's becomeFirstResponder.
            let accepted: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if accepted {
                self.report_focus(true);
            }
            accepted
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            // SAFETY: forwarding to WKWebView's resignFirstResponder.
            let resigned: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            if resigned {
                self.report_focus(false);
            }
            resigned
        }
    }
);

impl NoribaPageView {
    /// A page view at `frame` built from `config`, reporting its focus to
    /// `terminal`; `None` when WebKit's initializer returns nil.
    pub(crate) fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        config: &WKWebViewConfiguration,
        terminal: &TerminalView,
    ) -> Option<Retained<Self>> {
        let this = Self::alloc(mtm).set_ivars(PageViewIvars {
            terminal: Weak::new(terminal),
        });
        // SAFETY: `initWithFrame:configuration:` is WKWebView's designated
        // initializer; `config` is a valid configuration and `frame` a
        // finite rect.
        unsafe { msg_send![super(this), initWithFrame: frame, configuration: config] }
    }

    /// Record the real focus in the viewer host (so `apply_viewer` knows
    /// it), then tell the App.
    fn report_focus(&self, focused: bool) {
        if let Some(terminal) = self.ivars().terminal.load() {
            if let Some(window) = terminal.window_services_handle() {
                window.viewer_page_focus_reported(focused);
            }
            terminal.dispatch(PendingInput::ViewerFocus(focused));
        }
    }
}
