//! Key-value observation of a browser page (spec §5.7): `URL`, `title`,
//! `canGoBack`, `canGoForward`, `loading` and `hasOnlySecureContent`. The
//! observer only tells the host which page changed; the host reads the web
//! view and queues the `BrowserEvent` (`browser::report_state` / `report_title`
//! / `report_loading`). The observation is removed before the web view is
//! released (`unobserve`): an observer left on a deallocating object raises.

use std::ffi::c_void;

use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{
    MainThreadMarker, NSDictionary, NSObject, NSObjectNSKeyValueObserverRegistration,
    NSObjectProtocol, NSString,
};
use objc2_web_kit::WKWebView;

use crate::platform::macos::event_loop::TerminalView;
use crate::state::ids::TerminalId;

/// The observed key paths. `loading` is the KVO name of `isLoading`.
const KEYS: &[&str] = &[
    "URL",
    "title",
    "canGoBack",
    "canGoForward",
    "loading",
    "hasOnlySecureContent",
];

pub struct ObserverIvars {
    terminal: Weak<TerminalView>,
    tid: TerminalId,
}

define_class!(
    // SAFETY:
    // - NSObject has no subclassing requirements.
    // - `PageObserver` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaBrowserObserver"]
    #[ivars = ObserverIvars]
    pub struct PageObserver;

    unsafe impl NSObjectProtocol for PageObserver {}

    impl PageObserver {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value(
            &self,
            key_path: Option<&NSString>,
            _object: Option<&AnyObject>,
            _change: Option<&NSDictionary>,
            _context: *mut c_void,
        ) {
            if let Some(key) = key_path {
                self.changed(&key.to_string());
            }
        }
    }
);

impl PageObserver {
    pub(super) fn new(
        mtm: MainThreadMarker,
        terminal: &TerminalView,
        tid: TerminalId,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ObserverIvars {
            terminal: Weak::new(terminal),
            tid,
        });
        // SAFETY: `init` is NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }

    /// Start observing `web`. Paired with [`Self::unobserve`].
    pub(super) fn observe(&self, web: &WKWebView) {
        for key in KEYS {
            // SAFETY: `self` outlives the observation (the page keeps it
            // until `unobserve`); the key paths are KVO-compliant
            // properties of WKWebView; no context is used.
            unsafe {
                web.addObserver_forKeyPath_options_context(
                    self,
                    &NSString::from_str(key),
                    objc2_foundation::NSKeyValueObservingOptions::empty(),
                    std::ptr::null_mut(),
                );
            }
        }
    }

    /// Stop observing `web` (exactly once, after [`Self::observe`]).
    pub(super) fn unobserve(&self, web: &WKWebView) {
        for key in KEYS {
            // SAFETY: `self` was added for exactly these key paths.
            unsafe { web.removeObserver_forKeyPath(self, &NSString::from_str(key)) };
        }
    }

    fn changed(&self, key: &str) {
        let ivars = self.ivars();
        let Some(window) = ivars
            .terminal
            .load()
            .and_then(|t| t.window_services_handle())
        else {
            return;
        };
        match key {
            "title" => super::report_title(&window, ivars.tid),
            "loading" => super::report_loading(&window, ivars.tid),
            _ => super::report_state(&window, ivars.tid),
        }
    }
}
