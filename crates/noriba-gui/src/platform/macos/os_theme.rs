//! OS light / dark appearance detection on macOS.

use std::cell::Cell;

use objc2_app_kit::{NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication};
use objc2_foundation::{MainThreadMarker, NSArray};

use super::Window;

thread_local! {
    /// Test hook override for `os_apps_use_dark()`.
    /// `None`: no override (real NSApp query or default for test windows)
    /// `Some(b)`: forced value
    static TEST_APPS_USE_DARK: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Detects whether macOS applications use dark mode.
///
/// Queries `NSApp.effectiveAppearance()` and compares against Aqua and Dark Aqua.
pub fn os_apps_use_dark() -> bool {
    if let Some(forced) = TEST_APPS_USE_DARK.with(|c| c.get()) {
        return forced;
    }

    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let app = NSApplication::sharedApplication(mtm);
    let effective = app.effectiveAppearance();
    let (aqua, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    effective
        .bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[aqua, dark]))
        .is_some_and(|best| &*best == dark)
}

/// Whether OS applications use dark mode for the given window.
///
/// If a test override is set via `set_os_apps_use_dark_for_test`, that override is used.
/// Otherwise, if the window was created headless (test window), defaults to `false` (Light)
/// without querying `NSApp` (ensuring hermetic test execution).
/// For production windows, queries `NSApp` via `os_apps_use_dark()`.
pub fn os_apps_use_dark_for(window: &Window) -> bool {
    if let Some(forced) = TEST_APPS_USE_DARK.with(|c| c.get()) {
        return forced;
    }
    if window.is_headless()
        || super::os_state::overrides_active()
        || super::side_effects::recording()
    {
        return false;
    }
    os_apps_use_dark()
}

/// Sets an override for `os_apps_use_dark()` during automated tests.
/// Passing `None` clears the override.
#[doc(hidden)]
pub fn set_os_apps_use_dark_for_test(dark: Option<bool>) {
    TEST_APPS_USE_DARK.with(|c| c.set(dark));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_override_controls_os_apps_use_dark() {
        set_os_apps_use_dark_for_test(Some(true));
        assert!(os_apps_use_dark());
        set_os_apps_use_dark_for_test(Some(false));
        assert!(!os_apps_use_dark());
        set_os_apps_use_dark_for_test(None);
    }
}
