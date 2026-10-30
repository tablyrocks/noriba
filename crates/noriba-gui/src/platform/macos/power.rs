//! AC / battery and Low Power Mode probes plus their change observers
//! (v0.5.0-mac.5a spec §2-1 / §2-2) — the macOS counterpart of Windows'
//! `Window::query_power_source` + `WM_POWERBROADCAST`.
//!
//! Both observers only *request* a coalesced main-queue callback (the
//! `CoalescedMainCall` pattern from `timer.rs`); the callback that
//! `TerminalView::install_callbacks` registers re-probes and dispatches
//! `PendingInput::{PowerSource, LowPowerMode}`, so the host is only ever
//! touched through the pending queue (borrow rule 2).
//!
//! - AC / battery: IOKit `IOPSNotificationCreateRunLoopSource` on the main
//!   run loop. `objc2-io-kit` is not a dependency, so the three IOKit
//!   functions are bound by hand below.
//! - Low Power Mode: `NSProcessInfoPowerStateDidChangeNotification`, which
//!   Foundation posts on an arbitrary thread; the block only touches the
//!   thread-safe requester.

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::{LazyLock, Once};

use block2::RcBlock;
use objc2_core_foundation::{
    CFRetained, CFRunLoop, CFRunLoopSource, CFString, CFType, kCFRunLoopCommonModes,
};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSNotificationCenter, NSProcessInfo,
    NSProcessInfoPowerStateDidChangeNotification,
};

use crate::state::window_state::PowerSource;

use super::redraw::{CoalescedMainCall, main_queue_post};

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    /// Create rule: a +1 power-sources snapshot, or NULL.
    fn IOPSCopyPowerSourcesInfo() -> Option<NonNull<CFType>>;
    /// Get rule: one of the `kIOPM*PowerKey` strings, owned by `snapshot`.
    fn IOPSGetProvidingPowerSourceType(snapshot: &CFType) -> Option<NonNull<CFString>>;
    /// Create rule: a +1 run-loop source that calls `callback(context)`
    /// whenever any power source changes, or NULL.
    fn IOPSNotificationCreateRunLoopSource(
        callback: extern "C" fn(*mut c_void),
        context: *mut c_void,
    ) -> Option<NonNull<CFRunLoopSource>>;
}

/// `kIOPMACPowerKey`.
const AC_POWER: &str = "AC Power";
/// `kIOPMBatteryPowerKey`.
const BATTERY_POWER: &str = "Battery Power";

/// Map `IOPSGetProvidingPowerSourceType`'s answer to a [`PowerSource`].
/// Anything but the exact AC / battery keys (`"UPS Power"`, a future key,
/// an empty string) is `Unknown`, which the ambient cadence treats like AC —
/// the same safe default as Windows' `ACLineStatus == 255`.
pub fn power_source_from_type(s: &str) -> PowerSource {
    match s {
        AC_POWER => PowerSource::Ac,
        BATTERY_POWER => PowerSource::Battery,
        _ => PowerSource::Unknown,
    }
}

/// Ask IOKit which power source is providing power right now. Any failure
/// is `PowerSource::Unknown`. Thread-safe.
pub fn query_power_source() -> PowerSource {
    // SAFETY: no preconditions; returns a +1 snapshot or NULL.
    let Some(raw) = (unsafe { IOPSCopyPowerSourcesInfo() }) else {
        tracing::debug!("IOPSCopyPowerSourcesInfo returned NULL; PowerSource::Unknown");
        return PowerSource::Unknown;
    };
    // SAFETY: Create rule — we own the +1 reference, released on drop.
    let snapshot: CFRetained<CFType> = unsafe { CFRetained::from_raw(raw) };
    // SAFETY: `snapshot` is the live blob IOPSCopyPowerSourcesInfo returned.
    let Some(kind) = (unsafe { IOPSGetProvidingPowerSourceType(&snapshot) }) else {
        tracing::debug!("IOPSGetProvidingPowerSourceType returned NULL; PowerSource::Unknown");
        return PowerSource::Unknown;
    };
    // SAFETY: Get rule — the string is owned by `snapshot`, which outlives
    // this borrow (it is dropped at the end of the function).
    let kind = unsafe { kind.as_ref() }.to_string();
    power_source_from_type(&kind)
}

/// `NSProcessInfo.isLowPowerModeEnabled` (macOS 12+; noriba requires 14).
/// Thread-safe.
pub fn query_low_power_mode() -> bool {
    NSProcessInfo::processInfo().isLowPowerModeEnabled()
}

/// Coalesced main-queue deliveries for the two observers. Statics are never
/// dropped, so their `MainThreadBound` callback slots never hop threads.
static POWER_SOURCE_CALL: LazyLock<CoalescedMainCall> =
    LazyLock::new(|| CoalescedMainCall::new(main_queue_post()));
static LOW_POWER_CALL: LazyLock<CoalescedMainCall> =
    LazyLock::new(|| CoalescedMainCall::new(main_queue_post()));

/// Test-only: run both observer handlers as if the OS had posted a
/// power-source and a Low Power Mode change (MEV-015).
#[doc(hidden)]
pub fn trigger_power_observers_for_test() {
    POWER_SOURCE_CALL.request();
    LOW_POWER_CALL.request();
}

static OBSERVERS: Once = Once::new();

/// Register the main-thread handlers run after a power-source / Low Power
/// Mode change, and install the OS observers on the first call (calling
/// again only replaces the handlers). The handlers should re-probe with
/// [`query_power_source`] / [`query_low_power_mode`] and dispatch the
/// result; a burst of OS notifications is coalesced into one call each.
pub fn install_power_observers(
    mtm: MainThreadMarker,
    on_power_source: Box<dyn Fn()>,
    on_low_power_mode: Box<dyn Fn()>,
) {
    POWER_SOURCE_CALL.set_callback(mtm, on_power_source);
    LOW_POWER_CALL.set_callback(mtm, on_low_power_mode);
    OBSERVERS.call_once(|| {
        install_power_source_notification();
        install_low_power_mode_observer();
    });
    // Re-probe once now: the startup probe in `App::new_macos` ran before
    // the observers existed, so a transition in between would be missed
    // until the next notification.
    POWER_SOURCE_CALL.request();
    LOW_POWER_CALL.request();
}

/// IOKit run-loop callback (main thread). Only requests the coalesced
/// main-queue call; never touches `App`.
extern "C" fn power_sources_changed(_context: *mut c_void) {
    POWER_SOURCE_CALL.request();
}

fn install_power_source_notification() {
    // SAFETY: `power_sources_changed` is a `'static` extern "C" fn that
    // ignores its context, so a null context is fine.
    let Some(raw) =
        (unsafe { IOPSNotificationCreateRunLoopSource(power_sources_changed, ptr::null_mut()) })
    else {
        tracing::warn!(
            "IOPSNotificationCreateRunLoopSource failed; AC/battery changes are not tracked"
        );
        return;
    };
    // SAFETY: Create rule — we own the +1 reference.
    let source: CFRetained<CFRunLoopSource> = unsafe { CFRetained::from_raw(raw) };
    let Some(main) = CFRunLoop::main() else {
        tracing::warn!("CFRunLoopGetMain returned NULL; AC/battery changes are not tracked");
        return;
    };
    // Common modes so delivery is not delayed during modal / event-tracking
    // loops. SAFETY: `kCFRunLoopCommonModes` is an immutable CoreFoundation
    // constant initialised before any Rust code runs.
    let mode = unsafe { kCFRunLoopCommonModes };
    // The run loop retains the source for the process lifetime; our +1
    // is released when `source` drops.
    main.add_source(Some(&source), mode);
}

fn install_low_power_mode_observer() {
    let requester = LOW_POWER_CALL.requester();
    let block: RcBlock<dyn Fn(NonNull<NSNotification>)> =
        RcBlock::new(move |_notification: NonNull<NSNotification>| requester.request());
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: the name is Foundation's immutable constant; `object` is
    // None (any sender); `queue` is None, so the block runs on the posting
    // thread — it is sendable, touching only the `Send + Sync` requester.
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(NSProcessInfoPowerStateDidChangeNotification),
            None,
            None,
            &block,
        )
    };
    // Process-lifetime observer: never removed, so the token is leaked
    // rather than dropped.
    std::mem::forget(token);
}
