//! #144: the menu bar item and its popup through the real window stack (spec §5.2, §7.4).
//!
//! The harness window (`WindowOpts::test()`) never creates a real `NSStatusItem`: it records
//! the view App pushes and the popup App asks for, like a headless window. What is driven here is
//! the AppKit -> App path (`PendingInput::StatusItem`, the item's click target) and the popup
//! panel's Metal surface, built without ever ordering the panel on screen.

use std::time::{Duration, Instant};

use objc2::msg_send;
use objc2::runtime::AnyObject;

use noriba_gallery::widgets::WaitKind;
use noriba_gui::attention::{Attention, AttentionSource};
use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::status_item::StatusItemTarget;
use noriba_gui::platform::macos::test_synth::MacHarness;
use noriba_gui::status_item::menu_bar::menu_bar_title;
use noriba_gui::status_item::{PopupKey, StatusItemInput, TrayState};

/// A harness whose App has an inactive terminal waiting on a question, rendered once.
fn waiting_harness() -> MacHarness {
    let h = MacHarness::new();
    h.with_app(|app| {
        let _active = app.test_seed_fake_session();
        let (bg, _fake) = app.test_seed_fake_session_inactive();
        let since = Instant::now()
            .checked_sub(Duration::from_secs(30))
            .expect("the clock is past 30 s");
        app.state_mut().attention.insert(
            bg,
            Attention::Waiting {
                since,
                source: AttentionSource::Title,
                kind: WaitKind::Question,
            },
        );
    });
    h.render();
    h.pump();
    h
}

/// The status item shows `● 1` for one wait; the harness creates no real menu bar item.
pub fn status_item_title_shows_the_count() {
    let h = waiting_harness();
    let window = h.main_window_services();
    let view = window.test_status_item().expect("App pushed a view");
    assert_eq!(view.state, TrayState::Waiting(1));
    assert_eq!(view.tooltip, "noriba — 1 waiting");
    assert_eq!(
        menu_bar_title(view.state, false)
            .map(|(text, _)| text)
            .as_deref(),
        Some("● 1")
    );
    assert!(
        !window.test_status_item_is_live(),
        "a test window never adds an item to the menu bar"
    );
}

/// The popup opens and closes through `PendingInput::StatusItem`, applied by `MacHost`.
pub fn popup_input_reaches_app_through_pending_input() {
    let h = waiting_harness();
    let window = h.main_window_services();
    h.main
        .view
        .test_dispatch(PendingInput::StatusItem(StatusItemInput::IconClicked));
    assert!(window.test_status_popup_open(), "the click opens the popup");
    assert!(
        !window.test_status_popup_panel_exists(),
        "a test window builds no panel by itself"
    );
    h.main
        .view
        .test_dispatch(PendingInput::StatusItem(StatusItemInput::Key(
            PopupKey::Esc,
        )));
    assert!(!window.test_status_popup_open(), "Esc closes it");
    let dispatched = h.take_dispatched();
    assert!(
        dispatched.contains(&PendingInput::StatusItem(StatusItemInput::IconClicked)),
        "{dispatched:?}"
    );
}

/// The item's click target (what the real button's action calls) toggles the popup.
pub fn item_click_target_toggles_the_popup() {
    let h = waiting_harness();
    let window = h.main_window_services();
    let target = StatusItemTarget::new(h.mtm, &h.main.view);
    let receiver: &AnyObject = &target;
    // SAFETY: `statusItemClicked:` is the target's action; it takes the (unused) sender.
    let () = unsafe { msg_send![receiver, statusItemClicked: Option::<&AnyObject>::None] };
    assert!(window.test_status_popup_open(), "the first click opens it");
    // SAFETY: as above.
    let () = unsafe { msg_send![receiver, statusItemClicked: Option::<&AnyObject>::None] };
    assert!(
        !window.test_status_popup_open(),
        "the second click closes it"
    );
}

/// The panel's Metal surface (sharing App's fonts) is drawn by App while open, and it is never
/// ordered on screen in a test.
pub fn popup_panel_draws_through_app() {
    let h = waiting_harness();
    let window = h.main_window_services();
    h.main
        .view
        .test_dispatch(PendingInput::StatusItem(StatusItemInput::IconClicked));
    assert!(
        window.test_create_status_popup_hidden(),
        "the panel, its view and its Metal backend are built"
    );
    h.pump_until("the popup panel presents a frame", |_| {
        window.test_status_popup_present_count().unwrap_or(0) > 0
    });
    assert_eq!(
        window.test_status_popup_panel_visible(),
        Some(false),
        "a test panel is never ordered in"
    );
    let before = window.test_status_popup_present_count().unwrap_or(0);
    h.main
        .view
        .test_dispatch(PendingInput::StatusItem(StatusItemInput::Key(
            PopupKey::Down,
        )));
    assert!(
        window.test_status_popup_present_count().unwrap_or(0) > before,
        "moving the selection redraws the panel"
    );
    window.test_destroy_status_popup();
    assert!(!window.test_status_popup_panel_exists());
}
