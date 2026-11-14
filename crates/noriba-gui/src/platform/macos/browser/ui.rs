//! The browser page's `WKUIDelegate` (spec §4 [dialogs, uploads,
//! permissions], §5.7): `target=_blank` / `window.open` open in the same
//! view (for the page itself and frames of its origin only),
//! `alert` / `confirm` / `prompt` are held until the App answers,
//! a file input opens the OS file panel, and camera / microphone are
//! refused.
//!
//! WebKit raises when a completion handler is released without having been
//! called, so every held one sits in the host's table and is answered
//! exactly once: by the App's `AnswerDialog`, or with the automatic answer
//! when its page closes, is replaced, crashes or noriba quits
//! (`browser::complete_dialogs`).

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSModalResponse, NSModalResponseOK, NSOpenPanel};
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_web_kit::{
    WKFrameInfo, WKMediaCaptureType, WKNavigationAction, WKOpenPanelParameters,
    WKPermissionDecision, WKSecurityOrigin, WKUIDelegate, WKWebView, WKWebViewConfiguration,
    WKWindowFeatures,
};

use noriba_viewer::web::WebUrl;

use super::PageCtx;
use super::navigation::{ActionDecision, action_url, decide_action};
use crate::browser::dialog::auto_answer;
use crate::browser::event::{BlockedKind, BrowserEvent, DialogAnswer, DialogKind};
use crate::browser::scheme_policy::FrameKind;
use crate::platform::macos::side_effects;
use crate::state::ids::TerminalId;

/// The completion handler of a held dialog.
enum Handler {
    Alert(RcBlock<dyn Fn()>),
    Confirm(RcBlock<dyn Fn(Bool)>),
    Prompt(RcBlock<dyn Fn(*mut NSString)>),
}

/// A dialog the page is waiting on.
pub(super) struct PendingDialog {
    pub(super) tid: TerminalId,
    pub(super) kind: DialogKind,
    handler: Handler,
}

/// What an answer does to the dialog: whether it is accepted, and the text
/// a prompt returns (`None`: `null`). `Ok`, `Text` and `Leave` accept;
/// `Cancel` and `Stay` do not.
pub(crate) fn decide(answer: &DialogAnswer) -> (bool, Option<String>) {
    match answer {
        DialogAnswer::Ok | DialogAnswer::Leave => (true, Some(String::new())),
        DialogAnswer::Text(t) => (true, Some(t.clone())),
        DialogAnswer::Cancel | DialogAnswer::Stay => (false, None),
    }
}

/// Whether a frame of origin `frame` (protocol, host, port; WebKit gives
/// port 0 for the scheme's default) has the origin of the page at
/// `page_url`. Only web origins compare equal: a frame with an opaque
/// origin (sandboxed, `data:`) or a page that is not a web page never does.
/// Both are what the engine reports, so neither is held to the length cap
/// of typed text (a long page URL must not turn its own frames away).
pub(crate) fn frame_has_page_origin(frame: (&str, &str, i64), page_url: &str) -> bool {
    let (protocol, host, port) = frame;
    // An IPv6 host comes without its brackets.
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    let frame_url = if port == 0 {
        format!("{protocol}://{host}/")
    } else {
        format!("{protocol}://{host}:{port}/")
    };
    match (
        WebUrl::parse_serialized(&frame_url),
        WebUrl::parse_reporting(page_url),
    ) {
        (Ok(frame), Ok(page)) => frame.origin() == page.origin(),
        _ => false,
    }
}

/// Whether the frame that asked for a new window may have it opened in
/// the page's own view, which replaces the page: the page itself (its main
/// frame) or a frame of the page's origin. An embedded page of another
/// origin (an ad, a widget) must not navigate the page it sits in.
/// `page_url`: the URL of the document shown, as recorded when it
/// committed (the web view's own URL already names a load on its way).
fn may_replace_page(page_url: Option<&str>, action: &WKNavigationAction) -> bool {
    // SAFETY: WebKit hands a live action; plain getters.
    unsafe {
        // No source frame to read: refused.
        let Some(source) = action.sourceFrame() else {
            return false;
        };
        if source.isMainFrame() {
            return true;
        }
        let origin = source.securityOrigin();
        page_url.is_some_and(|page| {
            frame_has_page_origin(
                (
                    &origin.protocol().to_string(),
                    &origin.host().to_string(),
                    origin.port() as i64,
                ),
                page,
            )
        })
    }
}

impl PendingDialog {
    /// Call the completion handler with `answer`. Consumes the dialog: a
    /// handler is never called twice.
    pub(super) fn finish(self, answer: &DialogAnswer) {
        let (accept, text) = decide(answer);
        match self.handler {
            Handler::Alert(h) => h.call(()),
            Handler::Confirm(h) => h.call((Bool::new(accept),)),
            Handler::Prompt(h) => match text {
                Some(t) => {
                    let s = NSString::from_str(&t);
                    h.call((Retained::as_ptr(&s).cast_mut(),));
                }
                None => h.call((std::ptr::null_mut(),)),
            },
        }
    }

    /// The answer that changes nothing (the page is going away, or nobody
    /// can see the dialog).
    pub(super) fn finish_auto(self) {
        let answer = auto_answer(self.kind);
        self.finish(&answer);
    }
}

define_class!(
    // SAFETY:
    // - NSObject has no subclassing requirements.
    // - `UiDelegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaBrowserUiDelegate"]
    #[ivars = PageCtx]
    pub struct UiDelegate;

    unsafe impl NSObjectProtocol for UiDelegate {}

    unsafe impl WKUIDelegate for UiDelegate {
        /// `target=_blank` / `window.open`: no new view is ever made.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            web_view: &WKWebView,
            _configuration: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            let page_url = self.ivars().document_url();
            if may_replace_page(page_url.as_deref(), action) {
                self.open_in_same_view(web_view, action);
            } else {
                tracing::debug!("browser: a frame of another origin asked for a window");
            }
            None
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn alert(
            &self,
            _web_view: &WKWebView,
            message: &NSString,
            frame: &WKFrameInfo,
            completion_handler: &DynBlock<dyn Fn()>,
        ) {
            self.hold(
                DialogKind::Alert,
                Handler::Alert(completion_handler.copy()),
                frame,
                message,
                None,
            );
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirm(
            &self,
            _web_view: &WKWebView,
            message: &NSString,
            frame: &WKFrameInfo,
            completion_handler: &DynBlock<dyn Fn(Bool)>,
        ) {
            self.hold(
                DialogKind::Confirm,
                Handler::Confirm(completion_handler.copy()),
                frame,
                message,
                None,
            );
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn prompt(
            &self,
            _web_view: &WKWebView,
            prompt: &NSString,
            default_text: Option<&NSString>,
            frame: &WKFrameInfo,
            completion_handler: &DynBlock<dyn Fn(*mut NSString)>,
        ) {
            self.hold(
                DialogKind::Prompt,
                Handler::Prompt(completion_handler.copy()),
                frame,
                prompt,
                default_text,
            );
        }

        /// Camera and microphone: always refused, never asked.
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn media_capture(
            &self,
            _web_view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            _type: WKMediaCaptureType,
            decision_handler: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            self.deny(decision_handler);
        }

        #[unsafe(method(webView:requestDeviceOrientationAndMotionPermissionForOrigin:initiatedByFrame:decisionHandler:))]
        fn motion(
            &self,
            _web_view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            decision_handler: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            self.deny(decision_handler);
        }

        /// `<input type=file>`: the OS file panel only; the page names no path.
        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn open_panel(
            &self,
            _web_view: &WKWebView,
            parameters: &WKOpenPanelParameters,
            _frame: &WKFrameInfo,
            completion_handler: &DynBlock<dyn Fn(*mut NSArray<NSURL>)>,
        ) {
            self.choose_files(parameters, completion_handler);
        }
    }
);

impl UiDelegate {
    pub(super) fn new(mtm: MainThreadMarker, ctx: PageCtx) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ctx);
        // SAFETY: `init` is NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }

    /// Load a new-window request in `web_view` itself, after the same check
    /// as any outermost navigation. A blank popup would only wipe the page.
    fn open_in_same_view(&self, web_view: &WKWebView, action: &WKNavigationAction) {
        let url = action_url(action);
        match decide_action(url.as_deref(), FrameKind::TopLevel, false) {
            ActionDecision::Allow => {
                if !url.is_some_and(|u| u.eq_ignore_ascii_case("about:blank")) {
                    // SAFETY: main thread; a live request of a live action.
                    unsafe { web_view.loadRequest(&action.request()) };
                }
            }
            ActionDecision::Cancel(what) => self.ivars().send(BrowserEvent::Blocked { what }),
            // Not asked for (`download` is false above): nothing opens.
            ActionDecision::Download => {}
        }
    }

    /// Keep the dialog's handler in the host and tell the App. With no page
    /// to hold it for, it is answered at once (never left unanswered).
    fn hold(
        &self,
        kind: DialogKind,
        handler: Handler,
        frame: &WKFrameInfo,
        message: &NSString,
        default_text: Option<&NSString>,
    ) {
        let ctx = self.ivars();
        let dialog = PendingDialog {
            tid: ctx.tid,
            kind,
            handler,
        };
        let Some(window) = ctx.window() else {
            return dialog.finish_auto();
        };
        match super::hold_dialog(&window, dialog) {
            Ok(request) => {
                // SAFETY: WebKit hands a live frame; plain getters.
                let domain = unsafe { frame.securityOrigin().host() }.to_string();
                ctx.send(BrowserEvent::Dialog {
                    request,
                    kind,
                    domain,
                    message: message.to_string(),
                    default_text: default_text.map(|s| s.to_string()).unwrap_or_default(),
                });
            }
            Err(Some(dialog)) => dialog.finish_auto(),
            Err(None) => {}
        }
    }

    fn deny(&self, decision_handler: &DynBlock<dyn Fn(WKPermissionDecision)>) {
        decision_handler.call((WKPermissionDecision::Deny,));
        self.ivars().send(BrowserEvent::Blocked {
            what: BlockedKind::Permission,
        });
    }

    /// Show `NSOpenPanel` (as a sheet of the main window) and hand the
    /// chosen files to the page; cancelling answers with nothing. While a
    /// test records side effects no panel is shown: nothing is chosen.
    fn choose_files(
        &self,
        parameters: &WKOpenPanelParameters,
        completion_handler: &DynBlock<dyn Fn(*mut NSArray<NSURL>)>,
    ) {
        let ctx = self.ivars();
        let host_window = ctx
            .terminal
            .load()
            .and_then(|t| t.window())
            .filter(|_| !side_effects::recording());
        let Some(host_window) = host_window else {
            return completion_handler.call((std::ptr::null_mut(),));
        };
        let panel = NSOpenPanel::openPanel(self.mtm());
        // SAFETY: WebKit hands live parameters; plain getters.
        let (multiple, directories) = unsafe {
            (
                parameters.allowsMultipleSelection(),
                parameters.allowsDirectories(),
            )
        };
        panel.setAllowsMultipleSelection(multiple);
        panel.setCanChooseDirectories(directories);
        panel.setCanChooseFiles(true);
        let handler = completion_handler.copy();
        let window = ctx.window();
        let (tid, chosen_from) = (ctx.tid, panel.clone());
        if let Some(w) = &window {
            super::hold_panel(w, tid, &panel);
        }
        let done = RcBlock::new(move |response: NSModalResponse| {
            if let Some(w) = &window {
                super::forget_panel(w, &chosen_from);
            }
            if response == NSModalResponseOK {
                let urls = chosen_from.URLs();
                handler.call((Retained::as_ptr(&urls).cast_mut(),));
            } else {
                handler.call((std::ptr::null_mut(),));
            }
        });
        panel.beginSheetModalForWindow_completionHandler(&host_window, &done);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_accept_or_decline_and_only_a_prompt_carries_text() {
        assert_eq!(decide(&DialogAnswer::Ok), (true, Some(String::new())));
        assert!(decide(&DialogAnswer::Leave).0);
        assert_eq!(
            decide(&DialogAnswer::Text("x".into())),
            (true, Some("x".into()))
        );
        assert_eq!(decide(&DialogAnswer::Cancel), (false, None));
        assert_eq!(decide(&DialogAnswer::Stay), (false, None));
    }

    #[test]
    fn only_a_frame_of_the_pages_own_web_origin_has_its_origin() {
        let page = "https://www.example.com/a/b?q=1#f";
        // WebKit's port 0 is the scheme's default; an explicit one is equal.
        assert!(frame_has_page_origin(("https", "www.example.com", 0), page));
        assert!(frame_has_page_origin(
            ("https", "www.example.com", 443),
            page
        ));
        assert!(frame_has_page_origin(("HTTPS", "WWW.Example.com", 0), page));
        assert!(frame_has_page_origin(
            ("http", "127.0.0.1", 8080),
            "http://127.0.0.1:8080/x"
        ));
        assert!(frame_has_page_origin(
            ("http", "example.com", 0),
            "http://example.com:80/"
        ));
        assert!(frame_has_page_origin(
            ("http", "::1", 8080),
            "http://[::1]:8080/"
        ));
        for other in [
            ("http", "www.example.com", 0),
            ("https", "example.com", 0),
            ("https", "evil.example", 0),
            ("https", "www.example.com", 8443),
            ("https", "www.example.com.evil.example", 0),
            // Opaque origins (a sandboxed or `data:` frame).
            ("", "", 0),
            ("data", "", 0),
            ("https", "", 0),
            ("file", "www.example.com", 0),
        ] {
            assert!(!frame_has_page_origin(other, page), "{other:?}");
        }
        assert!(!frame_has_page_origin(
            ("http", "127.0.0.1", 8081),
            "http://127.0.0.1:8080/"
        ));
        // The engine's own URLs are not held to the cap of typed text.
        let long = format!("https://www.example.com/?q={}", "x".repeat(5000));
        assert!(frame_has_page_origin(
            ("https", "www.example.com", 0),
            &long
        ));
        assert!(!frame_has_page_origin(("https", "evil.example", 0), &long));
        // A user name in the page URL names no other origin.
        assert!(frame_has_page_origin(
            ("https", "evil.example", 0),
            "https://www.example.com@evil.example/"
        ));
        assert!(!frame_has_page_origin(
            ("https", "www.example.com", 0),
            "https://www.example.com@evil.example/"
        ));
        // A page that is not a web page has no origin to share.
        for not_web in ["about:blank", "", "not a url", "file:///x"] {
            assert!(
                !frame_has_page_origin(("https", "www.example.com", 0), not_web),
                "{not_web}"
            );
        }
    }
}
