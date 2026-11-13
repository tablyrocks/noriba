//! The browser page's `WKUIDelegate` (spec §4 [dialogs, uploads,
//! permissions], §5.7): `target=_blank` / `window.open` open in the same
//! view, `alert` / `confirm` / `prompt` are held until the App answers,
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
            self.open_in_same_view(web_view, action);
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
}
