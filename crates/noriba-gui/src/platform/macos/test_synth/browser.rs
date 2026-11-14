//! The browser side of the harness (#169). Every harness names a fresh
//! WebKit data store before it boots, so no test ever opens the release or
//! the debug store; a store a test really used (a page was created or the
//! data cleared) is removed from disk once the test's objects are gone.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use objc2_app_kit::NSApplication;
use objc2_foundation::MainThreadMarker;

use super::pump_main_queue;
use crate::platform::macos::browser;
use crate::platform::macos::window::Window;

/// How long a store may stay "in use" after its last web view was released
/// (WebKit ends the page's processes a moment later).
const REMOVE_DEADLINE: Duration = Duration::from_secs(20);

thread_local! {
    /// Stores of finished harnesses, still on disk.
    static USED: RefCell<Vec<uuid::Uuid>> = const { RefCell::new(Vec::new()) };
}

/// Boot: this harness's pages go to a store of their own.
pub(super) fn use_fresh_store() {
    browser::test_use_data_store(uuid::Uuid::new_v4());
}

/// Teardown: no WKWebView outlives the harness; its store is remembered for
/// [`remove_used_data_stores`].
pub(super) fn release(window: &Window) {
    browser::shutdown(window);
    if window.test_browser_store_used()
        && let Some(id) = browser::test_data_store()
    {
        USED.with(|u| u.borrow_mut().push(id));
    }
}

/// Remove the data stores of the harnesses dropped so far. Call it after
/// the test's autorelease pool drained (a web view still alive keeps its
/// store in use). Returns what could not be removed, with WebKit's reason.
pub fn remove_used_data_stores() -> Vec<(uuid::Uuid, String)> {
    let Some(mtm) = MainThreadMarker::new() else {
        return Vec::new();
    };
    let app = NSApplication::sharedApplication(mtm);
    let mut failed = Vec::new();
    for id in USED.with(|u| std::mem::take(&mut *u.borrow_mut())) {
        let deadline = Instant::now() + REMOVE_DEADLINE;
        let outcome = loop {
            let answer = browser::test_remove_data_store(mtm, id);
            let result = loop {
                if let Some(result) = answer.take() {
                    break result;
                }
                if Instant::now() >= deadline {
                    break Err("WebKit never answered".to_owned());
                }
                pump_main_queue(&app);
            };
            match result {
                Err(_) if Instant::now() < deadline => {
                    for _ in 0..5 {
                        pump_main_queue(&app);
                    }
                }
                other => break other,
            }
        };
        if let Err(e) = outcome {
            failed.push((id, e));
        }
    }
    failed
}
