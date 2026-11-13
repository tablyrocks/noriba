//! `noriba-viewer://app/...` from memory (spec §5.2 / §7.2): the shell files
//! at once, images under the shown document's folder from a background
//! queue, nothing else.
//!
//! A task WebKit stopped (`webView:stopURLSchemeTask:`) is never answered:
//! `didReceiveResponse:` on it raises an Objective-C exception. The task
//! objects never leave the main thread: a background read gets only the
//! folder and the relative path and sends back only the result, keyed by an
//! id; the task waits in a main-thread table that a stop empties.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use dispatch2::{DispatchQoS, DispatchQueue, GlobalQueueIdentifier};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_foundation::{
    MainThreadMarker, NSData, NSDictionary, NSError, NSHTTPURLResponse, NSObject, NSObjectProtocol,
    NSString, NSURL, NSURLErrorDomain, NSURLErrorFileDoesNotExist,
};
use objc2_web_kit::{WKURLSchemeHandler, WKURLSchemeTask, WKWebView};

use crate::viewer::resource::{PageResource, Served, classify, load_doc_asset, serve_shell};

/// The URL scheme (`noriba_viewer::shell::MACOS_ORIGIN` without `://app/`).
pub(crate) const SCHEME: &str = "noriba-viewer";

/// The shell's entry page.
pub(crate) fn index_url() -> String {
    format!("{}index.html", noriba_viewer::shell::MACOS_ORIGIN)
}

/// A task waiting for its background read.
struct Waiting {
    /// The handler that started it (`shutdown` drops a handler's tasks).
    handler: usize,
    task: Retained<ProtocolObject<dyn WKURLSchemeTask>>,
}

thread_local! {
    /// Tasks waiting for a background read, by id. Main thread only.
    static WAITING: RefCell<HashMap<u64, Waiting>> = RefCell::new(HashMap::new());
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// Test-only: an extra delay before each background read (ms).
static TEST_READ_DELAY_MS: AtomicU64 = AtomicU64::new(0);
/// Test-only: background results dropped because WebKit had stopped the
/// task (or the page was released) before they came back.
static DROPPED_ANSWERS: AtomicU64 = AtomicU64::new(0);

pub struct SchemeIvars {
    /// The shown document's folder: set by `apply_viewer` from the
    /// declaration before the page can ask for an image.
    doc_dir: RefCell<Option<PathBuf>>,
    /// v0.5.8: the declared PDF (`pdf/<version>` is answered from it).
    pdf: RefCell<Option<crate::viewer::surface::PdfBytes>>,
}

define_class!(
    // SAFETY:
    // - NSObject has no subclassing requirements.
    // - `NoribaSchemeHandler` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaSchemeHandler"]
    #[ivars = SchemeIvars]
    pub struct NoribaSchemeHandler;

    unsafe impl NSObjectProtocol for NoribaSchemeHandler {}

    unsafe impl WKURLSchemeHandler for NoribaSchemeHandler {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start(&self, _web_view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            self.start_task(task);
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop(&self, _web_view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            forget_task(task);
        }
    }
);

impl NoribaSchemeHandler {
    pub(crate) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(SchemeIvars {
            doc_dir: RefCell::new(None),
            pdf: RefCell::new(None),
        });
        // SAFETY: `init` is NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }

    /// The folder images are served from (`None`: no image is served).
    pub(crate) fn set_doc_dir(&self, dir: Option<PathBuf>) {
        *self.ivars().doc_dir.borrow_mut() = dir;
    }

    /// v0.5.8: the declared PDF (`pdf/<version>` is answered from it).
    pub(crate) fn set_pdf(&self, pdf: Option<crate::viewer::surface::PdfBytes>) {
        *self.ivars().pdf.borrow_mut() = pdf;
    }

    /// Drop every task of this handler still waiting for a read (the page
    /// is being released); their results are discarded when they arrive.
    pub(crate) fn forget_waiting(&self) {
        let me = self as *const Self as usize;
        let dropped: Vec<Waiting> = WAITING.with(|w| {
            let mut w = w.borrow_mut();
            let ids: Vec<u64> = w
                .iter()
                .filter(|(_, t)| t.handler == me)
                .map(|(id, _)| *id)
                .collect();
            ids.into_iter().filter_map(|id| w.remove(&id)).collect()
        });
        // Released outside the table borrow.
        drop(dropped);
    }

    fn start_task(&self, task: &ProtocolObject<dyn WKURLSchemeTask>) {
        // SAFETY: WebKit hands a live task; `request` has no preconditions.
        let request = unsafe { task.request() };
        let Some(url) = request.URL() else {
            refuse(task);
            return;
        };
        let uri = url
            .absoluteString()
            .map(|s| s.to_string())
            .unwrap_or_default();
        match classify(&uri, noriba_viewer::shell::MACOS_ORIGIN) {
            PageResource::Shell(path) => {
                match serve_shell(&path, noriba_viewer::shell::MACOS_ORIGIN) {
                    Some(served) => respond(task, &url, &served),
                    None => refuse(task),
                }
            }
            PageResource::DocAsset(rel) => {
                let Some(dir) = self.ivars().doc_dir.borrow().clone() else {
                    refuse(task);
                    return;
                };
                let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
                WAITING.with(|w| {
                    w.borrow_mut().insert(
                        id,
                        Waiting {
                            handler: self as *const Self as usize,
                            task: task.retain(),
                        },
                    )
                });
                let queue = DispatchQueue::global_queue(GlobalQueueIdentifier::QualityOfService(
                    DispatchQoS::UserInitiated,
                ));
                queue.exec_async(move || {
                    let delay = TEST_READ_DELAY_MS.load(Ordering::Relaxed);
                    if delay > 0 {
                        std::thread::sleep(Duration::from_millis(delay));
                    }
                    let result = load_doc_asset(&dir, &rel);
                    DispatchQueue::main().exec_async(move || finish_read(id, result));
                });
            }
            PageResource::PdfBytes(version) => {
                let r =
                    crate::viewer::resource::serve_pdf(self.ivars().pdf.borrow().as_ref(), version);
                match r {
                    Ok(served) => respond(task, &url, &served),
                    Err(_) => refuse(task),
                }
            }
            PageResource::ImageBytes(version) => {
                let r = crate::viewer::resource::serve_image(
                    self.ivars().pdf.borrow().as_ref(),
                    version,
                );
                match r {
                    Ok(served) => respond(task, &url, &served),
                    Err(_) => refuse(task),
                }
            }
            PageResource::Unknown => refuse(task),
        }
    }
}

/// Back on the main queue: answer the task unless WebKit stopped it (or the
/// page was released) in the meantime.
fn finish_read(id: u64, result: Result<Served, u16>) {
    let Some(waiting) = WAITING.with(|w| w.borrow_mut().remove(&id)) else {
        DROPPED_ANSWERS.fetch_add(1, Ordering::Relaxed);
        return;
    };
    let task = &*waiting.task;
    // SAFETY: the task is live (not stopped: a stop removes it from the
    // table) and has not been answered yet.
    let url = unsafe { task.request() }.URL();
    match (result, url) {
        (Ok(served), Some(url)) => respond(task, &url, &served),
        _ => refuse(task),
    }
}

/// `webView:stopURLSchemeTask:`: never answer this task.
fn forget_task(task: &ProtocolObject<dyn WKURLSchemeTask>) {
    let removed: Vec<Waiting> = WAITING.with(|w| {
        let mut w = w.borrow_mut();
        let ids: Vec<u64> = w
            .iter()
            .filter(|(_, t)| std::ptr::addr_eq(&*t.task, task))
            .map(|(id, _)| *id)
            .collect();
        ids.into_iter().filter_map(|id| w.remove(&id)).collect()
    });
    // Released outside the table borrow.
    drop(removed);
}

/// 200 with `served` as the body.
fn respond(task: &ProtocolObject<dyn WKURLSchemeTask>, url: &NSURL, served: &Served) {
    let keys = [
        NSString::from_str("Content-Type"),
        NSString::from_str("Content-Length"),
        NSString::from_str("Cache-Control"),
    ];
    let values = [
        NSString::from_str(served.mime),
        NSString::from_str(&served.bytes.len().to_string()),
        NSString::from_str("no-store"),
    ];
    let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let value_refs: Vec<&NSString> = values.iter().map(|v| &**v).collect();
    let headers = NSDictionary::from_slices(&key_refs, &value_refs);
    let Some(response) = NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(
        NSHTTPURLResponse::alloc(),
        url,
        200,
        Some(&NSString::from_str("HTTP/1.1")),
        Some(&headers),
    ) else {
        refuse(task);
        return;
    };
    // SAFETY: the task is live and unanswered (callers check); response,
    // data and finish are sent once each, in that order.
    unsafe {
        task.didReceiveResponse(&response);
        task.didReceiveData(&NSData::with_bytes(served.bytes.as_slice()));
        task.didFinish();
    }
}

/// Refuse the request as a failed load (`didFailWithError:`, no response
/// and no body). Checked on a real WKWebView (2026-10-07): an `<img>` gets
/// `complete`, `naturalWidth == 0` and one `error` event, no script
/// exception; a 404 with an empty body behaves the same in the page, so
/// the error (which needs no URL) is used.
fn refuse(task: &ProtocolObject<dyn WKURLSchemeTask>) {
    // SAFETY: `NSURLErrorDomain` is an immutable Foundation constant.
    let domain = unsafe { NSURLErrorDomain };
    let error = NSError::new(NSURLErrorFileDoesNotExist, domain);
    // SAFETY: the task is live and unanswered (callers check).
    unsafe { task.didFailWithError(&error) };
}

/// Test-only: delay every background read by `delay` (zero: none).
pub(crate) fn set_test_read_delay(delay: Duration) {
    TEST_READ_DELAY_MS.store(
        u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
        Ordering::Relaxed,
    );
}

/// Test-only: how many background results were dropped because their task
/// had been stopped.
pub(crate) fn test_dropped_answers() -> u64 {
    DROPPED_ANSWERS.load(Ordering::Relaxed)
}

impl crate::platform::macos::window::Window {
    /// Test-only: delay every background image read of the viewer scheme.
    #[doc(hidden)]
    pub fn test_set_doc_asset_delay(&self, delay: std::time::Duration) {
        set_test_read_delay(delay);
    }

    /// Test-only: image reads (process-wide) whose task WebKit had stopped
    /// by the time they came back, so they were dropped unanswered.
    #[doc(hidden)]
    pub fn test_viewer_dropped_asset_answers(&self) -> u64 {
        test_dropped_answers()
    }
}
