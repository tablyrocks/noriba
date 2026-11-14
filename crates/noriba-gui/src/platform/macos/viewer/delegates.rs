//! The viewer page's WebKit delegate (v0.5.0 plan 3): the navigation policy
//! (the page never leaves the shell) and the `noriba` script message
//! handler (page messages go to the App as `PendingInput::ViewerMessage`).
//! WebKit holds a navigation delegate weakly, so `Page` keeps it alive; the
//! user content controller retains it as a message handler until `shutdown`
//! removes the handlers.

use block2::DynBlock;
use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol, NSString};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKWebView,
};

use noriba_viewer::protocol::{PageMessage, decode_page_message};

use crate::platform::macos::event_loop::{PendingInput, TerminalView};

/// The script message handler's name (`webkit.messageHandlers.noriba`).
pub(crate) const MESSAGE_HANDLER: &str = "noriba";

/// Whether the page may navigate to `url`: only inside the shell's origin.
/// Links reach the App as `link` messages; what arrives here is
/// `location.href = ..`, a reload or a drop.
pub(crate) fn navigation_allowed(url: &str) -> bool {
    url.starts_with(noriba_viewer::shell::MACOS_ORIGIN)
}

pub struct DelegateIvars {
    /// Where page messages go (weak: the view owns the App, which owns the
    /// window services that own the page).
    terminal: Weak<TerminalView>,
}

define_class!(
    // SAFETY:
    // - NSObject has no subclassing requirements.
    // - `NoribaPageDelegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaPageDelegate"]
    #[ivars = DelegateIvars]
    pub struct NoribaPageDelegate;

    unsafe impl NSObjectProtocol for NoribaPageDelegate {}

    unsafe impl WKNavigationDelegate for NoribaPageDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_policy(
            &self,
            _web_view: &WKWebView,
            action: &WKNavigationAction,
            decision_handler: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            self.decide(action, decision_handler);
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn did_commit_navigation(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.page_unloaded();
        }

        /// The page's WebContent process ended (spec §7.4): reload once,
        /// then report (`Window::viewer_process_terminated`).
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn web_content_process_did_terminate(&self, _web_view: &WKWebView) {
            if let Some(window) = self.window() {
                window.viewer_process_terminated();
            }
        }
    }

    unsafe impl WKScriptMessageHandler for NoribaPageDelegate {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive_script_message(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
        ) {
            self.on_message(message);
        }
    }
);

impl NoribaPageDelegate {
    pub(crate) fn new(mtm: MainThreadMarker, terminal: &TerminalView) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DelegateIvars {
            terminal: Weak::new(terminal),
        });
        // SAFETY: `init` is NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }

    fn decide(
        &self,
        action: &WKNavigationAction,
        decision_handler: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
    ) {
        // SAFETY: WebKit hands a live action; `request` has no
        // preconditions.
        let url = unsafe { action.request() }
            .URL()
            .and_then(|u| u.absoluteString())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let allow = navigation_allowed(&url);
        if !allow {
            tracing::debug!(
                url = %crate::viewer::url::redacted_for_log(&url),
                "viewer: navigation away from the shell cancelled"
            );
        }
        let policy = if allow {
            WKNavigationActionPolicy::Allow
        } else {
            WKNavigationActionPolicy::Cancel
        };
        decision_handler.call((policy,));
    }

    /// A new document committed (a load or reload of the shell; an in-page
    /// anchor is a same-document navigation and commits nothing): what was
    /// pushed is gone, and nothing is pushed until it reports `ready`.
    fn page_unloaded(&self) {
        if let Some(window) = self.window() {
            window.viewer_page_unloaded();
        }
    }

    /// The main window's services (`None` once the terminal view is gone).
    fn window(&self) -> Option<crate::platform::macos::window::Window> {
        self.ivars()
            .terminal
            .load()
            .and_then(|t| t.window_services_handle())
    }

    fn on_message(&self, message: &WKScriptMessage) {
        // SAFETY: WebKit hands a live message; `body` has no preconditions.
        let body = unsafe { message.body() };
        // `viewer.js` posts `JSON.stringify(m)`: anything else is ignored.
        let Some(text) = body.downcast_ref::<NSString>().map(|s| s.to_string()) else {
            return;
        };
        let Some(terminal) = self.ivars().terminal.load() else {
            return;
        };
        // A page given up on says nothing more to the App.
        if terminal
            .window_services_handle()
            .is_some_and(|w| w.viewer_failed())
        {
            return;
        }
        if matches!(decode_page_message(&text), Ok(PageMessage::Ready))
            && let Some(window) = terminal.window_services_handle()
        {
            window.viewer_page_ready_from_platform();
        }
        terminal.dispatch(PendingInput::ViewerMessage(text));
    }
}

#[cfg(test)]
mod tests {
    use super::navigation_allowed;

    #[test]
    fn only_the_shell_origin_is_navigable() {
        assert!(navigation_allowed("noriba-viewer://app/index.html"));
        assert!(navigation_allowed("noriba-viewer://app/index.html#x"));
        for url in [
            "https://example.com/",
            "noriba-viewer://other/index.html",
            "noriba-viewer://app.evil/index.html",
            "file:///etc/passwd",
            "about:blank",
            "",
        ] {
            assert!(!navigation_allowed(url), "{url}");
        }
    }
}
