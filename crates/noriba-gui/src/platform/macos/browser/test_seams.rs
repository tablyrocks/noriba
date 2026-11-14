//! Test-only seams of the macOS browser host (`#[doc(hidden)]` on
//! `Window`): reading a page, evaluating script in it, injecting failures
//! and removing a test's own data store. The product never calls these.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, Message};
use objc2_app_kit::{NSMenu, NSMenuItem, NSUserInterfaceItemIdentification};
use objc2_foundation::{MainThreadMarker, NSError, NSString, NSUUID};
use objc2_web_kit::{WKWebView, WKWebsiteDataStore};

use super::{Evals, MenuSeen, web_view};
use crate::browser::event::BrowserCommand;
use crate::browser::surface::BrowserSurfaceSpec;
use crate::platform::macos::window::Window;
use crate::state::ids::TerminalId;

/// The host's test-only state.
#[derive(Default)]
pub(super) struct Seams {
    /// The next page creation fails.
    pub(super) fail_next: bool,
    /// Data removals do not complete until released.
    pub(super) hold_clear: bool,
    /// Removals that finished while held.
    pub(super) held_clears: u32,
    /// A page was created or the data store was cleared: the test's store
    /// exists and must be removed.
    pub(super) store_used: bool,
    /// `evaluateJavaScript` results by id.
    evals: Evals,
    next_eval: u64,
}

impl Window {
    /// Test-only: the host reports that clearing failed.
    #[doc(hidden)]
    pub fn test_browser_report_clear_failure(&self, reason: &str) {
        self.browser.fail_clear(reason.to_owned());
    }

    /// Test-only: the clear-data requests not yet taken by the host.
    #[doc(hidden)]
    pub fn test_browser_clear_data_requests(&self) -> u32 {
        self.browser.clear_data_requests()
    }

    /// Test-only: the last declared browser surface.
    #[doc(hidden)]
    pub fn test_browser_surface(&self) -> Option<BrowserSurfaceSpec> {
        self.browser.last()
    }

    /// Test-only: every command queued and not yet applied (a headless
    /// window applies none, so it keeps them all).
    #[doc(hidden)]
    pub fn test_browser_commands(&self) -> Vec<(TerminalId, BrowserCommand)> {
        self.browser.commands()
    }

    /// Test-only: `tid`'s browser WKWebView, once created.
    #[doc(hidden)]
    pub fn test_browser_page(&self, tid: TerminalId) -> Option<Retained<WKWebView>> {
        self.with_browser_host(|h| h.pages.get(&tid).map(|p| p.web.as_web().retain()))
            .flatten()
    }

    /// Test-only: how many browser pages exist.
    #[doc(hidden)]
    pub fn test_browser_page_count(&self) -> usize {
        self.with_browser_host(|h| h.pages.len()).unwrap_or(0)
    }

    /// Test-only: start evaluating `js` in `tid`'s page;
    /// [`Self::test_browser_eval_result`] gives its result as JSON
    /// (`undefined` when there is none, `error: ..` when it threw).
    #[doc(hidden)]
    pub fn test_browser_eval(&self, tid: TerminalId, js: &str) -> u64 {
        let Some((id, web, evals)) = self.with_browser_host(|h| {
            h.seams.next_eval += 1;
            (
                h.seams.next_eval,
                h.pages.get(&tid).map(|p| p.web.clone()),
                h.seams.evals.clone(),
            )
        }) else {
            return 0;
        };
        let Some(web) = web else {
            evals.borrow_mut().insert(id, "error: no page".into());
            return id;
        };
        let sink = evals.clone();
        let block = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
            // SAFETY: WebKit passes either null or a valid object for each.
            let text = unsafe {
                crate::platform::macos::viewer::eval_result_text(result.as_ref(), error.as_ref())
            };
            sink.borrow_mut().insert(id, text);
        });
        // SAFETY: main thread; the block owns what it captures.
        unsafe { web.evaluateJavaScript_completionHandler(&NSString::from_str(js), Some(&block)) };
        id
    }

    /// Test-only: the result of [`Self::test_browser_eval`] `id`, once it
    /// arrived.
    #[doc(hidden)]
    pub fn test_browser_eval_result(&self, id: u64) -> Option<String> {
        self.with_browser_host(|h| h.seams.evals.borrow_mut().remove(&id))
            .flatten()
    }

    /// Test-only: make the next browser page creation fail.
    #[doc(hidden)]
    pub fn test_fail_next_browser(&self) {
        self.with_browser_host(|h| h.seams.fail_next = true);
    }

    /// Test-only: what `webViewWebContentProcessDidTerminate:` does for
    /// `tid`'s page, without a real termination.
    #[doc(hidden)]
    pub fn test_browser_process_terminated(&self, tid: TerminalId) {
        super::process_terminated(self, tid);
    }

    /// Test-only: downloads go to `dir` instead of the user's folder.
    #[doc(hidden)]
    pub fn test_set_browser_download_dir(&self, dir: &Path) {
        self.with_browser_host(|h| h.downloads.dir_override = Some(dir.to_path_buf()));
    }

    /// Test-only: the requests of the dialogs pages are waiting on.
    #[doc(hidden)]
    pub fn test_browser_held_dialogs(&self) -> Vec<u64> {
        self.with_browser_host(|h| {
            let mut v: Vec<u64> = h.dialogs.keys().copied().collect();
            v.sort_unstable();
            v
        })
        .unwrap_or_default()
    }

    /// Test-only: the requests of the downloads waiting for Save / Discard.
    #[doc(hidden)]
    pub fn test_browser_held_downloads(&self) -> Vec<u64> {
        self.with_browser_host(|h| h.downloads.held_requests())
            .unwrap_or_default()
    }

    /// Test-only: downloads handed over by WebKit and not finished yet.
    #[doc(hidden)]
    pub fn test_browser_active_downloads(&self) -> usize {
        self.with_browser_host(|h| h.downloads.active_count())
            .unwrap_or(0)
    }

    /// Test-only: a press of the user in `tid`'s page, as its view reports
    /// one (for a page no press can reach: a hidden one).
    #[doc(hidden)]
    pub fn test_browser_user_pressed(&self, tid: TerminalId) {
        self.browser_user_pressed(tid);
    }

    /// Test-only: the quarantine origin recorded for each download handed
    /// over and not finished yet.
    #[doc(hidden)]
    pub fn test_browser_download_origins(&self) -> Vec<Option<String>> {
        self.with_browser_host(|h| h.downloads.origins())
            .unwrap_or_default()
    }

    /// Test-only: hold (`true`) the completion of data removals until
    /// [`Self::test_release_browser_clear`].
    #[doc(hidden)]
    pub fn test_hold_browser_clear(&self, on: bool) {
        self.with_browser_host(|h| h.seams.hold_clear = on);
    }

    /// Test-only: let the held data removals complete.
    #[doc(hidden)]
    pub fn test_release_browser_clear(&self) {
        let held = self
            .with_browser_host(|h| {
                h.seams.hold_clear = false;
                std::mem::take(&mut h.seams.held_clears)
            })
            .unwrap_or(0);
        for _ in 0..held {
            super::clear::completed(self);
        }
    }

    /// Test-only: data removals started and not completed (held ones count).
    #[doc(hidden)]
    pub fn test_browser_clears_running(&self) -> u32 {
        self.with_browser_host(|h| h.clears_running).unwrap_or(0)
    }

    /// Test-only: removals that finished in WebKit but are held back.
    #[doc(hidden)]
    pub fn test_browser_held_clears(&self) -> u32 {
        self.with_browser_host(|h| h.seams.held_clears).unwrap_or(0)
    }

    /// Test-only: `becomeFirstResponder` calls `tid`'s page refused.
    #[doc(hidden)]
    pub fn test_browser_refused_focus(&self, tid: TerminalId) -> u32 {
        self.with_browser_host(|h| h.pages.get(&tid).map(|p| p.web.refused()))
            .flatten()
            .unwrap_or(0)
    }

    /// Test-only: the identifier of the data store `tid`'s page uses.
    #[doc(hidden)]
    pub fn test_browser_data_store_id(&self, tid: TerminalId) -> Option<String> {
        let web = self.test_browser_page(tid)?;
        // SAFETY: main thread; plain getters of a live web view.
        let id = unsafe { web.configuration().websiteDataStore().identifier() }?;
        Some(id.UUIDString().to_string().to_ascii_lowercase())
    }

    /// Test-only: release every browser page the way exit does.
    #[doc(hidden)]
    pub fn test_shutdown_browser(&self) {
        super::shutdown(self);
    }

    /// Test-only: whether this window's host created a page or cleared the
    /// data (the test's data store exists).
    #[doc(hidden)]
    pub fn test_browser_store_used(&self) -> bool {
        self.with_browser_host(|h| h.seams.store_used)
            .unwrap_or(false)
    }
}

/// Test-only: record every context menu a page opens and cancel it at once
/// (`true`), or stop (`false`).
#[doc(hidden)]
pub fn test_probe_menus(on: bool) {
    web_view::probe_menus(on);
}

/// Test-only: the context menus recorded since the last take.
#[doc(hidden)]
pub fn test_take_probed_menus() -> Vec<MenuSeen> {
    web_view::take_probed_menus()
}

/// Test-only: what the context menu trim leaves of a menu whose items have
/// these identifiers (`None`: a separator), on a real `NSMenu`.
#[doc(hidden)]
pub fn test_trim_menu(mtm: MainThreadMarker, items: &[Option<&str>]) -> Vec<Option<String>> {
    let menu = NSMenu::new(mtm);
    for item in items {
        match item {
            Some(id) => {
                let it = NSMenuItem::new(mtm);
                it.setTitle(&NSString::from_str(id));
                it.setIdentifier(Some(&NSString::from_str(id)));
                menu.addItem(&it);
            }
            None => menu.addItem(&NSMenuItem::separatorItem(mtm)),
        }
    }
    web_view::trim_menu(&menu);
    menu.itemArray()
        .iter()
        .map(|i| {
            (!i.isSeparatorItem())
                .then(|| i.identifier().map(|s| s.to_string()).unwrap_or_default())
        })
        .collect()
}

/// Test-only: the data store named by [`super::test_use_data_store`].
#[doc(hidden)]
pub fn test_data_store() -> Option<uuid::Uuid> {
    super::config::test_store()
}

/// Test-only: start removing the data store `id` from disk. The returned
/// cell is set when WebKit answered: `Ok`, or the error text (the store is
/// still in use while a web view or its processes are alive).
#[doc(hidden)]
pub fn test_remove_data_store(
    mtm: MainThreadMarker,
    id: uuid::Uuid,
) -> Rc<Cell<Option<Result<(), String>>>> {
    let done: Rc<Cell<Option<Result<(), String>>>> = Rc::default();
    let Some(uuid) =
        NSUUID::initWithUUIDString(NSUUID::alloc(), &NSString::from_str(&id.to_string()))
    else {
        done.set(Some(Err("not a UUID".into())));
        return done;
    };
    let sink = done.clone();
    let block = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: WebKit passes null or a valid error.
        let result = match unsafe { error.as_ref() } {
            None => Ok(()),
            Some(e) => Err(e.localizedDescription().to_string()),
        };
        sink.set(Some(result));
    });
    // SAFETY: main thread (`mtm`); a valid identifier; the block is called
    // once on the main thread.
    unsafe {
        WKWebsiteDataStore::removeDataStoreForIdentifier_completionHandler(&uuid, &block, mtm)
    };
    done
}
