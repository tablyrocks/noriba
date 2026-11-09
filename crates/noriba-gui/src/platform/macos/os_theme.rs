//! OS light / dark appearance detection on macOS.

use std::sync::atomic::{AtomicI32, Ordering};

use objc2_app_kit::{NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication};
use objc2_foundation::{MainThreadMarker, NSArray};

/// Test hook override for `os_apps_use_dark()`.
/// -1: no override (real NSApp query)
///  0: force light (false)
///  1: force dark (true)
static TEST_APPS_USE_DARK: AtomicI32 = AtomicI32::new(-1);

/// Detects whether macOS applications use dark mode.
///
/// Queries `NSApp.effectiveAppearance()` and compares against Aqua and Dark Aqua.
pub fn os_apps_use_dark() -> bool {
    let test_override = TEST_APPS_USE_DARK.load(Ordering::Relaxed);
    if test_override >= 0 {
        return test_override != 0;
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

/// Sets an override for `os_apps_use_dark()` during automated tests.
/// Passing `None` clears the override.
#[doc(hidden)]
pub fn set_os_apps_use_dark_for_test(dark: Option<bool>) {
    let val = match dark {
        None => -1,
        Some(false) => 0,
        Some(true) => 1,
    };
    TEST_APPS_USE_DARK.store(val, Ordering::Relaxed);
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
