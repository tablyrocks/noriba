//! "Clear browser data" (spec §5.8): everything in the browser's data
//! store is removed (`removeDataOfTypes:modifiedSince:` with every type,
//! since the distant past). A window-level request: it needs no page and
//! no terminal. A page created while a removal runs holds its first load
//! until it is done, so no page loads with the old cookies.

use block2::RcBlock;
use objc2_foundation::{MainThreadMarker, NSDate};
use objc2_web_kit::WKWebsiteDataStore;

use super::{config, load};
use crate::platform::macos::window::Window;

/// Tell the App (through the window's slot, on its next frame) why a
/// confirmed "Clear browser data" did not happen.
fn report_failure(window: &Window, reason: &str) {
    window
        .browser
        .fail_clear(reason.chars().take(160).collect());
    window.invalidate();
}

/// A confirmed "Clear browser data" (window-level: no page is needed):
/// remove everything in the browser's data store. Pages created meanwhile
/// hold their first load until it is done (`completed`).
pub(super) fn run(window: &Window, mtm: MainThreadMarker) {
    if !window.browser.take_clear_data() {
        return;
    }
    let store = match config::data_store(mtm) {
        Ok(store) => store,
        Err(e) => return report_failure(window, &e),
    };
    window.with_browser_host(|h| {
        h.clears_running += 1;
        h.seams.store_used = true;
    });
    let w = window.clone();
    let done = RcBlock::new(move || completed(&w));
    // SAFETY: main thread; every data type, since the beginning of time;
    // WebKit calls the block once, on the main thread.
    unsafe {
        store.removeDataOfTypes_modifiedSince_completionHandler(
            &WKWebsiteDataStore::allWebsiteDataTypes(mtm),
            &NSDate::distantPast(),
            &done,
        );
    }
}

/// A data removal finished: once none is running, the first loads held for
/// it start.
pub(super) fn completed(window: &Window) {
    let held = window
        .with_browser_host(|h| {
            if h.seams.hold_clear {
                h.seams.held_clears += 1;
                return None;
            }
            h.clears_running = h.clears_running.saturating_sub(1);
            if h.clears_running > 0 {
                return Some(Vec::new());
            }
            Some(
                h.pages
                    .values_mut()
                    .filter_map(|p| p.held_url.take().map(|u| (p.web.clone(), u)))
                    .collect::<Vec<_>>(),
            )
        })
        .flatten()
        .unwrap_or_default();
    for (web, url) in held {
        load(&web, &url);
    }
}
