//! v0.5.2 OS notifications through the real window stack (spec §5).
//!
//! The harness (like `cargo run` and every test binary) has no bundle id,
//! so `UNUserNotificationCenter` must never be touched: outside a `.app`
//! `currentNotificationCenter()` aborts the process (spike M6), so a
//! stray UN call would end this test binary with SIGABRT rather than fail
//! an assertion. The two UN delegate selectors cannot be driven here (no
//! bundle id, and `UNNotification` / `UNNotificationResponse` have no
//! public initialisers); they are covered by OSNOTIFY-010 (manual).

use objc2::{msg_send, sel};
use objc2_app_kit::NSApplicationDidBecomeActiveNotification;
use objc2_foundation::{NSNotification, NSObjectProtocol};

use noriba_gui::os_notify::{NotifyKey, OsNotifyAvailability, OsNotifyCommand, UnavailableReason};
use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::os_notify::test_host_summary;
use noriba_gui::platform::macos::os_state;
use noriba_gui::platform::macos::side_effects;
use noriba_gui::platform::macos::test_synth::MacHarness;
use noriba_gui::state::ids::TerminalId;

/// What an idle unbundled host looks like.
const IDLE_UNBUNDLED: &str = "NotBundled queued=0 turn=false posted=0 pending=0";

fn no_status_change(h: &MacHarness) {
    let d = h.take_dispatched();
    assert!(
        !d.iter().any(|i| matches!(
            i,
            PendingInput::OsNotifyStatusChanged | PendingInput::OsNotificationClicked(_)
        )),
        "no notification input: {d:?}"
    );
}

/// MEV-041: the unbundled AppKit window reports `NotBundled`, and every
/// command is dropped without a UN call, a queued turn or a side effect.
pub fn mev041_an_unbundled_window_is_not_bundled_and_drops_every_command() {
    assert_eq!(
        os_state::bundle_identifier(),
        None,
        "the harness is unbundled"
    );
    let h = MacHarness::new();
    let window = h.main_window_services();
    assert_eq!(
        window.os_notify_availability(),
        OsNotifyAvailability::Unavailable(UnavailableReason::NotBundled)
    );
    assert_eq!(test_host_summary(&window).as_deref(), Some(IDLE_UNBUNDLED));
    side_effects::take_for_test();
    let tid = TerminalId::new();
    window.apply_os_notifications(vec![
        OsNotifyCommand::Post {
            key: NotifyKey::Terminal(tid),
            title: "p / t".into(),
            body: "Waiting for input".into(),
            group: "g".into(),
        },
        OsNotifyCommand::Remove { tid },
        OsNotifyCommand::RemoveAll,
    ]);
    assert_eq!(
        test_host_summary(&window).as_deref(),
        Some(IDLE_UNBUNDLED),
        "nothing queued"
    );
    h.pump();
    assert_eq!(test_host_summary(&window).as_deref(), Some(IDLE_UNBUNDLED));
    assert_eq!(
        window.os_notify_availability(),
        OsNotifyAvailability::Unavailable(UnavailableReason::NotBundled)
    );
    assert!(side_effects::take_for_test().is_empty(), "no side effect");
    no_status_change(&h);
}

/// MEV-042: `applicationDidBecomeActive:` sent to the real `NSApp`
/// delegate re-reads nothing on an unbundled window: no panic, no UN call,
/// still `NotBundled`, no side effect.
pub fn mev042_did_become_active_keeps_an_unbundled_window_not_bundled() {
    let h = MacHarness::new();
    let window = h.main_window_services();
    side_effects::take_for_test();
    let delegate = h.main.app.delegate().expect("delegate");
    assert!(
        delegate.respondsToSelector(sel!(applicationDidBecomeActive:)),
        "the app delegate implements applicationDidBecomeActive:"
    );
    // SAFETY: a valid notification name and object (what AppKit posts).
    let note = unsafe {
        NSNotification::notificationWithName_object(
            NSApplicationDidBecomeActiveNotification,
            Some(&*h.main.app),
        )
    };
    // SAFETY: the selector exists (checked above) and takes one
    // NSNotification.
    let () = unsafe { msg_send![&*delegate, applicationDidBecomeActive: &*note] };
    h.pump();
    assert_eq!(test_host_summary(&window).as_deref(), Some(IDLE_UNBUNDLED));
    assert_eq!(
        window.os_notify_availability(),
        OsNotifyAvailability::Unavailable(UnavailableReason::NotBundled)
    );
    assert!(side_effects::take_for_test().is_empty(), "no side effect");
    no_status_change(&h);
}
