//! Panic dialog on macOS (v0.5.0-mac.5a, spec §3-5).
//!
//! Uses `CFUserNotificationDisplayAlert` rather than `NSAlert`: a panic can
//! fire on any thread and AppKit may already be in a broken state, while
//! CFUserNotification is thread-agnostic and does not touch AppKit (the
//! system's notification service draws the alert). Never shown for signal
//! crashes — this is not async-signal-safe; those surface as the next
//! launch's startup notification instead.

use objc2_core_foundation::{
    CFOptionFlags, CFString, CFUserNotification, kCFUserNotificationStopAlertLevel,
};

use super::panic_hook::FATAL_ERROR_TITLE;

/// Shows a blocking stop-level alert with `message` and a single OK button
/// (no timeout), titled like the Windows `MessageBoxW`. Best-effort: when
/// no window server is reachable the call simply returns.
pub fn show_panic_dialog(message: &str) {
    let title = CFString::from_str(FATAL_ERROR_TITLE);
    let body = CFString::from_str(message);
    let mut response: CFOptionFlags = 0;
    // SAFETY: both strings outlive the call; `None` URLs / button titles
    // select the defaults (one "OK" button); `response` is a valid
    // out-pointer.
    unsafe {
        CFUserNotification::display_alert(
            0.0,
            kCFUserNotificationStopAlertLevel,
            None,
            None,
            None,
            Some(&title),
            Some(&body),
            None,
            None,
            None,
            &mut response,
        );
    }
}
