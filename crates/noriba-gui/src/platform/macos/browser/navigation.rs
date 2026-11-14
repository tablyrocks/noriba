//! The browser page's `WKNavigationDelegate` (spec §4, §5.7): which URLs
//! the page and its frames may go to, which responses become downloads,
//! the authentication challenges (all refused but the server's own trust)
//! and the end of the WebContent process.
//!
//! Every decision is made here, synchronously, from pure rules; anything
//! for the App is only queued (`PageCtx::send`). Fail closed: a URL that
//! cannot be read is a refused one. External app schemes (`mailto:`,
//! `tel:`, ...) are never allowed, so nothing is ever handed to the OS.

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{
    MainThreadMarker, NSError, NSHTTPURLResponse, NSObject, NSObjectProtocol, NSString,
    NSURLAuthenticationChallenge, NSURLAuthenticationMethodServerTrust, NSURLCredential,
    NSURLErrorDomain, NSURLProtectionSpace, NSURLSessionAuthChallengeDisposition,
};
use objc2_web_kit::{
    WKDownload, WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKNavigationResponse, WKNavigationResponsePolicy, WKWebView,
};

use super::PageCtx;
use crate::browser::event::{BlockedKind, BrowserEvent};
use crate::browser::scheme_policy::{FrameKind, navigation_allowed};
use crate::platform::macos::window::Window;
use crate::state::ids::TerminalId;

/// What `decidePolicyForNavigationAction` answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActionDecision {
    Allow,
    /// A link with the `download` attribute: saved, never shown.
    Download,
    Cancel(BlockedKind),
}

/// Schemes that are not web pages but not another app's either: refusing
/// one is reported as a blocked link, not as a blocked app.
const NOT_AN_APP: &[&str] = &[
    "file",
    "javascript",
    "data",
    "blob",
    "about",
    "view-source",
    "ftp",
    "ws",
    "wss",
];

/// How a refused URL is reported: a scheme that only another app could
/// open (`mailto:`, `tel:`, a custom scheme) or a link that is not a page.
pub(crate) fn blocked_kind(url: &str) -> BlockedKind {
    match url.split_once(':') {
        Some((scheme, _))
            if !scheme.is_empty()
                && !NOT_AN_APP.contains(&scheme.to_ascii_lowercase().as_str()) =>
        {
            BlockedKind::ExternalApp
        }
        _ => BlockedKind::Scheme,
    }
}

/// The decision for a navigation to `url` in `frame`. `download`: the link
/// asked to be saved (`download` attribute), which a page may also ask for
/// a `blob:` / `data:` URL it made itself; that never navigates.
pub(crate) fn decide_action(url: Option<&str>, frame: FrameKind, download: bool) -> ActionDecision {
    let Some(url) = url.filter(|u| !u.is_empty()) else {
        return ActionDecision::Cancel(BlockedKind::Scheme);
    };
    if download {
        let lower = url.to_ascii_lowercase();
        let savable = ["http://", "https://", "blob:", "data:"]
            .iter()
            .any(|p| lower.starts_with(p));
        return if savable {
            ActionDecision::Download
        } else {
            ActionDecision::Cancel(blocked_kind(url))
        };
    }
    if navigation_allowed(url, frame) {
        ActionDecision::Allow
    } else {
        ActionDecision::Cancel(blocked_kind(url))
    }
}

/// Whether a response is saved instead of shown: a type WebKit cannot show,
/// or one the server marked as an attachment (which must never render in
/// the site's origin).
pub(crate) fn response_is_download(can_show: bool, content_disposition: Option<&str>) -> bool {
    !can_show
        || content_disposition.is_some_and(|d| {
            d.trim_start()
                .to_ascii_lowercase()
                .starts_with("attachment")
        })
}

/// `NSURLErrorDomain` codes of a server certificate that is not valid
/// (bad date, untrusted, unknown root, not yet valid).
pub(crate) fn is_certificate_error(code: isize) -> bool {
    (-1204..=-1201).contains(&code)
}

/// The authentication method of `challenge` (`None`: unreadable).
///
/// WebKit hands a `WKNSURLAuthenticationChallenge`, a proxy that answers
/// `protectionSpace` only by forwarding. objc2's checked `msg_send!` looks
/// the method up on the class first and panics when it is not there (debug
/// builds), so this one message is sent through `objc_msgSend` directly.
fn challenge_method(challenge: &NSURLAuthenticationChallenge) -> Option<Retained<NSString>> {
    type Send = unsafe extern "C-unwind" fn(*const AnyObject, Sel) -> *mut NSURLProtectionSpace;
    let receiver: *const AnyObject = (challenge as *const NSURLAuthenticationChallenge).cast();
    // SAFETY: `protectionSpace` takes no argument and returns an object
    // pointer (or nil), which is the signature `objc_msgSend` is cast to;
    // the receiver is a live object that answers it (by forwarding).
    let space = unsafe {
        let send: Send =
            std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn());
        Retained::retain(send(receiver, sel!(protectionSpace)))
    }?;
    Some(space.authenticationMethod())
}

/// What a challenge with `method` (`None`: unreadable) gets: the server's
/// own trust is evaluated by the system (an invalid certificate stops the
/// load, with no way past it); every credential request (Basic, Digest,
/// NTLM, a client certificate, ...) and anything unreadable is cancelled.
pub(crate) fn challenge_disposition(method: Option<&str>) -> NSURLSessionAuthChallengeDisposition {
    // SAFETY: an immutable Foundation constant.
    let server_trust = unsafe { NSURLAuthenticationMethodServerTrust }.to_string();
    if method == Some(server_trust.as_str()) {
        NSURLSessionAuthChallengeDisposition::PerformDefaultHandling
    } else {
        NSURLSessionAuthChallengeDisposition::CancelAuthenticationChallenge
    }
}

/// Answer an authentication challenge (see [`challenge_disposition`]).
pub(super) fn answer_challenge(
    challenge: &NSURLAuthenticationChallenge,
    completion_handler: &DynBlock<
        dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential),
    >,
) {
    let method = challenge_method(challenge).map(|m| m.to_string());
    completion_handler.call((
        challenge_disposition(method.as_deref()),
        std::ptr::null_mut(),
    ));
}

/// The absolute string of the request URL of `action` (`None`: unreadable).
pub(super) fn action_url(action: &WKNavigationAction) -> Option<String> {
    // SAFETY: WebKit hands a live action; `request` has no preconditions.
    unsafe { action.request() }
        .URL()
        .and_then(|u| u.absoluteString())
        .map(|s| s.to_string())
}

define_class!(
    // SAFETY:
    // - NSObject has no subclassing requirements.
    // - `NavDelegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaBrowserNavDelegate"]
    #[ivars = PageCtx]
    pub struct NavDelegate;

    unsafe impl NSObjectProtocol for NavDelegate {}

    unsafe impl WKNavigationDelegate for NavDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_action(
            &self,
            _web_view: &WKWebView,
            action: &WKNavigationAction,
            decision_handler: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            self.on_action(action, decision_handler);
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_response(
            &self,
            _web_view: &WKWebView,
            response: &WKNavigationResponse,
            decision_handler: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            self.on_response(response, decision_handler);
        }

        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn action_became_download(
            &self,
            _web_view: &WKWebView,
            action: &WKNavigationAction,
            download: &WKDownload,
        ) {
            // A navigation turned into a download before any response
            // (a `download` link): never what a URL noriba opened became.
            let _ = action;
            self.on_download(download, false);
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn response_became_download(
            &self,
            _web_view: &WKWebView,
            response: &WKNavigationResponse,
            download: &WKDownload,
        ) {
            // SAFETY: WebKit hands a live response; a plain getter.
            let main_frame = unsafe { response.isForMainFrame() };
            self.on_download(download, main_frame);
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn did_start_provisional(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.navigated(super::navigation_started, false);
        }

        /// A new document committed (never called for a same-document
        /// change, a download or a load that failed before it).
        #[unsafe(method(webView:didCommitNavigation:))]
        fn did_commit(&self, _web_view: &WKWebView, navigation: Option<&WKNavigation>) {
            self.navigated(
                |window, tid| super::navigation_committed(window, tid, navigation),
                true,
            );
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional(
            &self,
            _web_view: &WKWebView,
            navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            self.failed_provisional(navigation, error);
        }

        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn did_receive_challenge(
            &self,
            _web_view: &WKWebView,
            challenge: &NSURLAuthenticationChallenge,
            completion_handler: &DynBlock<
                dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential),
            >,
        ) {
            answer_challenge(challenge, completion_handler);
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn process_did_terminate(&self, _web_view: &WKWebView) {
            self.terminated();
        }
    }
);

impl NavDelegate {
    pub(super) fn new(mtm: MainThreadMarker, ctx: PageCtx) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ctx);
        // SAFETY: `init` is NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }

    fn on_action(
        &self,
        action: &WKNavigationAction,
        decision_handler: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
    ) {
        // No target frame: a new window (`target=_blank`, `window.open`),
        // which opens in this view, so it is checked as the outermost page.
        // SAFETY: WebKit hands a live action; plain getters.
        let frame = match unsafe { action.targetFrame() } {
            Some(f) if !unsafe { f.isMainFrame() } => FrameKind::Frame,
            _ => FrameKind::TopLevel,
        };
        // SAFETY: as above.
        let download = unsafe { action.shouldPerformDownload() };
        let decision = decide_action(action_url(action).as_deref(), frame, download);
        let policy = match decision {
            ActionDecision::Allow => WKNavigationActionPolicy::Allow,
            ActionDecision::Download => WKNavigationActionPolicy::Download,
            ActionDecision::Cancel(_) => WKNavigationActionPolicy::Cancel,
        };
        decision_handler.call((policy,));
        if let ActionDecision::Cancel(what) = decision {
            self.ivars().send(BrowserEvent::Blocked { what });
        }
    }

    fn on_response(
        &self,
        response: &WKNavigationResponse,
        decision_handler: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
    ) {
        // SAFETY: WebKit hands a live response; plain getters.
        let (can_show, url_response) = unsafe { (response.canShowMIMEType(), response.response()) };
        let disposition = url_response
            .downcast_ref::<NSHTTPURLResponse>()
            .and_then(|r| r.valueForHTTPHeaderField(&NSString::from_str("Content-Disposition")))
            .map(|s| s.to_string());
        let policy = if response_is_download(can_show, disposition.as_deref()) {
            // SAFETY: as above.
            if unsafe { response.isForMainFrame() }
                && let Some(window) = self.ivars().window()
            {
                // Where the response came from: after redirects it is not
                // the URL that was opened, and the download is made of it.
                let from = url_response
                    .URL()
                    .and_then(|u| u.absoluteString())
                    .map(|u| u.to_string());
                super::host_load_becomes_download(&window, self.ivars().tid, from);
            }
            WKNavigationResponsePolicy::Download
        } else {
            WKNavigationResponsePolicy::Allow
        };
        decision_handler.call((policy,));
    }

    /// `page_response`: a response of the outermost page became
    /// `download` (the only way a load of noriba's turns into one).
    fn on_download(&self, download: &WKDownload, page_response: bool) {
        let ctx = self.ivars();
        if let Some(window) = ctx.window() {
            super::download::started(&window, ctx.tid, download, page_response);
        } else {
            // Nobody to decide where it goes: it must not run.
            // SAFETY: main thread; cancelling a download has no preconditions.
            unsafe { download.cancel(None) };
        }
    }

    /// A navigation started, committed or failed: `record` it in the
    /// host, tell the App of a new document (`committed`) and report the
    /// page's state.
    fn navigated(&self, record: impl FnOnce(&Window, TerminalId), committed: bool) {
        let ctx = self.ivars();
        if let Some(window) = ctx.window() {
            record(&window, ctx.tid);
            if committed {
                ctx.send(BrowserEvent::NavigationStarting);
            }
            super::report_state(&window, ctx.tid);
        }
    }

    fn failed_provisional(&self, navigation: Option<&WKNavigation>, error: &NSError) {
        self.navigated(
            |window, tid| super::navigation_failed(window, tid, navigation),
            false,
        );
        // SAFETY: an immutable Foundation constant.
        let url_domain = unsafe { NSURLErrorDomain };
        if error.domain().isEqualToString(url_domain) && is_certificate_error(error.code()) {
            self.ivars().send(BrowserEvent::Blocked {
                what: BlockedKind::Certificate,
            });
        }
    }

    fn terminated(&self) {
        let ctx = self.ivars();
        if let Some(window) = ctx.window() {
            super::process_terminated(&window, ctx.tid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_navigate_and_frames_may_hold_local_content() {
        use ActionDecision::{Allow, Cancel};
        let top = |u| decide_action(Some(u), FrameKind::TopLevel, false);
        let frame = |u| decide_action(Some(u), FrameKind::Frame, false);
        assert_eq!(top("https://example.com/"), Allow);
        assert_eq!(top("http://127.0.0.1:8080/x"), Allow);
        assert_eq!(top("about:blank"), Allow);
        assert_eq!(top("file:///etc/passwd"), Cancel(BlockedKind::Scheme));
        assert_eq!(top("data:text/html,x"), Cancel(BlockedKind::Scheme));
        assert_eq!(
            top("blob:https://example.com/1"),
            Cancel(BlockedKind::Scheme)
        );
        assert_eq!(
            top("noriba-viewer://app/index.html"),
            Cancel(BlockedKind::ExternalApp)
        );
        assert_eq!(frame("data:text/html,x"), Allow);
        assert_eq!(frame("about:srcdoc"), Allow);
        assert_eq!(frame("file:///etc/passwd"), Cancel(BlockedKind::Scheme));
    }

    #[test]
    fn external_app_schemes_are_cancelled_in_every_frame() {
        for url in [
            "mailto:a@example.com",
            "tel:+123",
            "facetime:x",
            "x-apple.systempreferences:",
        ] {
            for frame in [FrameKind::TopLevel, FrameKind::Frame] {
                for download in [false, true] {
                    assert_eq!(
                        decide_action(Some(url), frame, download),
                        ActionDecision::Cancel(BlockedKind::ExternalApp),
                        "{url}"
                    );
                }
            }
        }
    }

    #[test]
    fn an_unreadable_url_is_refused() {
        for url in [None, Some("")] {
            for download in [false, true] {
                assert_eq!(
                    decide_action(url, FrameKind::TopLevel, download),
                    ActionDecision::Cancel(BlockedKind::Scheme)
                );
            }
        }
    }

    #[test]
    fn a_download_link_saves_web_and_page_made_urls_only() {
        let dl = |u| decide_action(Some(u), FrameKind::TopLevel, true);
        assert_eq!(dl("https://example.com/a.zip"), ActionDecision::Download);
        assert_eq!(dl("blob:https://example.com/1"), ActionDecision::Download);
        assert_eq!(dl("data:text/plain,x"), ActionDecision::Download);
        assert_eq!(
            dl("file:///etc/passwd"),
            ActionDecision::Cancel(BlockedKind::Scheme)
        );
    }

    #[test]
    fn attachments_and_unshowable_types_are_downloads() {
        assert!(!response_is_download(true, None));
        assert!(!response_is_download(true, Some("inline")));
        assert!(response_is_download(false, None));
        assert!(response_is_download(
            true,
            Some("attachment; filename=a.html")
        ));
        assert!(response_is_download(true, Some(" Attachment")));
    }

    #[test]
    fn only_the_servers_own_trust_is_left_to_the_system() {
        use NSURLSessionAuthChallengeDisposition as D;
        assert_eq!(
            challenge_disposition(Some("NSURLAuthenticationMethodServerTrust")),
            D::PerformDefaultHandling
        );
        for method in [
            Some("NSURLAuthenticationMethodHTTPBasic"),
            Some("NSURLAuthenticationMethodHTTPDigest"),
            Some("NSURLAuthenticationMethodNTLM"),
            Some("NSURLAuthenticationMethodNegotiate"),
            Some("NSURLAuthenticationMethodClientCertificate"),
            Some("NSURLAuthenticationMethodDefault"),
            Some(""),
            None,
        ] {
            assert_eq!(
                challenge_disposition(method),
                D::CancelAuthenticationChallenge,
                "{method:?}"
            );
        }
    }

    #[test]
    fn only_certificate_codes_are_certificate_errors() {
        for code in [-1201, -1202, -1203, -1204] {
            assert!(is_certificate_error(code), "{code}");
        }
        for code in [-1200, -1205, -1206, -999, -1003, 0] {
            assert!(!is_certificate_error(code), "{code}");
        }
    }
}
