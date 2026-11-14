//! "Clear browser data" (spec §5.8): everything in the browser's data
//! store is removed (`removeDataOfTypes:modifiedSince:` with every type,
//! since the distant past). A window-level request: it needs no page and
//! no terminal. A page created while a removal runs holds its first load
//! until it is done, so no page loads with the old cookies, and every page
//! already open is reloaded when it is done: a document that stays keeps
//! its session in memory and would write its cookies back. A page that
//! noriba had sent somewhere else and that has not arrived yet is sent
//! there again instead (a reload would bring back the document it was
//! leaving). The reload is noriba's own doing, not the user's: it gives a
//! page no new download.

use block2::RcBlock;
use objc2_foundation::{MainThreadMarker, NSDate};
use objc2_web_kit::WKWebsiteDataStore;

use super::{config, host_load};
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
/// it start and every other page is reloaded.
pub(super) fn completed(window: &Window) {
    // (whose page, the page, the URL to load anew: its first load was held,
    // or a load of noriba's was on its way; `None`: reload what it shows)
    let pages = window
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
                    .iter_mut()
                    .map(|(tid, p)| {
                        let anew = p
                            .held_url
                            .take()
                            .or_else(|| p.host_load.as_ref().and_then(|l| l.url.clone()));
                        (*tid, p.web.clone(), anew)
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .flatten()
        .unwrap_or_default();
    for (tid, web, anew) in pages {
        match anew {
            // The URL the user opened: asked for, as when it was opened.
            Some(url) => host_load(window, tid, &web, &url, true),
            // What the page shows (a load the page itself had started is
            // dropped for it). Nothing is told to the flood gate.
            // SAFETY: main thread; plain calls on a live web view.
            None if unsafe { web.URL() }.is_some() => drop(unsafe { web.reload() }),
            // No URL: nothing was loaded, or the page's process ended (the
            // App decides about a crashed page, not a data clear).
            None => {}
        }
    }
}
