//! The `WKDownloadDelegate` of a browser page (spec §4 [downloads]): every
//! callback is handed to `download.rs`, which owns the table of downloads
//! and decides. A download may only be redirected to another web URL, and
//! its authentication challenges are answered like a page's.

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{
    MainThreadMarker, NSData, NSError, NSHTTPURLResponse, NSObject, NSObjectProtocol, NSString,
    NSURL, NSURLAuthenticationChallenge, NSURLCredential, NSURLRequest, NSURLResponse,
    NSURLSessionAuthChallengeDisposition,
};
use objc2_web_kit::{WKDownload, WKDownloadDelegate, WKDownloadRedirectPolicy};

use noriba_viewer::web::WebUrl;

use super::PageCtx;
use super::download::{decide_destination, failed, finished};

define_class!(
    // SAFETY:
    // - NSObject has no subclassing requirements.
    // - `DownloadDelegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaBrowserDownloadDelegate"]
    #[ivars = PageCtx]
    pub struct DownloadDelegate;

    unsafe impl NSObjectProtocol for DownloadDelegate {}

    unsafe impl WKDownloadDelegate for DownloadDelegate {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        fn decide_destination(
            &self,
            download: &WKDownload,
            _response: &NSURLResponse,
            suggested_filename: &NSString,
            completion_handler: &DynBlock<dyn Fn(*mut NSURL)>,
        ) {
            match self.ivars().window() {
                Some(w) => decide_destination(
                    &w,
                    download,
                    &suggested_filename.to_string(),
                    completion_handler,
                ),
                None => completion_handler.call((std::ptr::null_mut(),)),
            }
        }

        /// A download may only be redirected to another web URL.
        #[unsafe(method(download:willPerformHTTPRedirection:newRequest:decisionHandler:))]
        fn will_redirect(
            &self,
            _download: &WKDownload,
            _response: &NSHTTPURLResponse,
            request: &NSURLRequest,
            decision_handler: &DynBlock<dyn Fn(WKDownloadRedirectPolicy)>,
        ) {
            let web = request
                .URL()
                .and_then(|u| u.absoluteString())
                .is_some_and(|u| WebUrl::parse(&u.to_string()).is_ok());
            decision_handler.call((if web {
                WKDownloadRedirectPolicy::Allow
            } else {
                WKDownloadRedirectPolicy::Cancel
            },));
        }

        #[unsafe(method(download:didReceiveAuthenticationChallenge:completionHandler:))]
        fn did_receive_challenge(
            &self,
            _download: &WKDownload,
            challenge: &NSURLAuthenticationChallenge,
            completion_handler: &DynBlock<
                dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential),
            >,
        ) {
            super::navigation::answer_challenge(challenge, completion_handler);
        }

        #[unsafe(method(downloadDidFinish:))]
        fn did_finish(&self, download: &WKDownload) {
            if let Some(w) = self.ivars().window() {
                finished(&w, download);
            }
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn did_fail(&self, download: &WKDownload, _error: &NSError, _resume_data: Option<&NSData>) {
            if let Some(w) = self.ivars().window() {
                failed(&w, download);
            }
        }
    }
);

impl DownloadDelegate {
    pub(super) fn new(mtm: MainThreadMarker, ctx: PageCtx) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ctx);
        // SAFETY: `init` is NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }
}
