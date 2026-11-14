//! The browser's `WKWebViewConfiguration` (spec §4, §5.7): the persistent
//! data store of this build (`dataStoreForIdentifier:`, shared by every
//! browser page and by nothing else), the Safari tail of the user agent,
//! the fraud warning and no window opened without the user's press. On
//! purpose it registers no script message handler and
//! no URL scheme handler: a web page has no channel to noriba and cannot
//! reach the viewer's `noriba-viewer://` resources.

use std::cell::Cell;

use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_foundation::{MainThreadMarker, NSBundle, NSString, NSUUID};
use objc2_web_kit::{WKWebViewConfiguration, WKWebsiteDataStore};

use crate::browser::ua::safari_suffix;
use crate::platform::macos::side_effects;

/// Safari's bundle: its version is the `Version/x.y` of the user agent.
const SAFARI_APP: &str = "/Applications/Safari.app";

thread_local! {
    /// Test-only: the data store the pages of this thread use instead of
    /// the build's own (`test_use_data_store`).
    static TEST_STORE: Cell<Option<uuid::Uuid>> = const { Cell::new(None) };
}

/// Test-only: every browser page created from now on uses the data store
/// `id` (a fresh UUID per test, removed after it). Tests never open the
/// release or the debug store.
#[doc(hidden)]
pub fn test_use_data_store(id: uuid::Uuid) {
    TEST_STORE.with(|s| s.set(Some(id)));
}

/// Test-only: the store set by [`test_use_data_store`].
pub(super) fn test_store() -> Option<uuid::Uuid> {
    TEST_STORE.with(Cell::get)
}

/// The identifier of the data store to use: the test's own, else this
/// build's fixed one. `None` while a test records side effects without
/// having named a store: a test must never create the real one.
pub(super) fn store_id() -> Option<String> {
    match test_store() {
        Some(id) => Some(id.to_string()),
        None if side_effects::recording() => None,
        None => Some(crate::browser::browser_store_id().to_owned()),
    }
}

/// The browser's data store (created on first use by WebKit).
pub(super) fn data_store(mtm: MainThreadMarker) -> Result<Retained<WKWebsiteDataStore>, String> {
    let id = store_id().ok_or("no browser data store was named for this test")?;
    let uuid = NSUUID::initWithUUIDString(NSUUID::alloc(), &NSString::from_str(&id))
        .ok_or("the browser data store identifier is not a UUID")?;
    // SAFETY: main thread (`mtm`); `uuid` is a valid identifier (macOS 14+,
    // the minimum system version).
    Ok(unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&uuid, mtm) })
}

/// Safari's `CFBundleShortVersionString` on this Mac, when readable.
fn safari_version() -> Option<String> {
    let bundle = NSBundle::bundleWithPath(&NSString::from_str(SAFARI_APP))?;
    let value =
        bundle.objectForInfoDictionaryKey(&NSString::from_str("CFBundleShortVersionString"))?;
    value.downcast_ref::<NSString>().map(|s| s.to_string())
}

/// The configuration every browser page is created from.
pub(super) fn configuration(
    mtm: MainThreadMarker,
) -> Result<Retained<WKWebViewConfiguration>, String> {
    let store = data_store(mtm)?;
    let suffix = safari_suffix(safari_version().as_deref());
    // SAFETY: main thread (`mtm`); the configuration is fresh and every
    // setter takes a valid object. No script message handler and no URL
    // scheme handler is added.
    unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setWebsiteDataStore(&store);
        // Unreadable Safari version: the system user agent is left alone.
        if let Some(suffix) = suffix {
            config.setApplicationNameForUserAgent(Some(&NSString::from_str(&suffix)));
        }
        let preferences = config.preferences();
        preferences.setFraudulentWebsiteWarningEnabled(true);
        // The default on macOS lets script open windows by itself, and a
        // window opens in the page's own view here: a timer in any frame
        // could replace the page. Only the user's press may.
        preferences.setJavaScriptCanOpenWindowsAutomatically(false);
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_never_gets_a_real_store() {
        // The product (no test store, nothing recorded): this build's own.
        assert_eq!(
            store_id().as_deref(),
            Some(crate::browser::browser_store_id())
        );
        // A test that records side effects but named no store gets none.
        side_effects::record_for_test(true);
        assert_eq!(store_id(), None);
        // The store a test named is the one used.
        let mine = uuid::Uuid::new_v4();
        test_use_data_store(mine);
        assert_eq!(store_id(), Some(mine.to_string()));
        side_effects::record_for_test(false);
        assert_eq!(store_id(), Some(mine.to_string()));
        for real in [
            crate::browser::BROWSER_STORE_RELEASE,
            crate::browser::BROWSER_STORE_DEBUG,
        ] {
            assert_ne!(mine.to_string(), real);
        }
    }
}
