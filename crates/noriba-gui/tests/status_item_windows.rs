#![cfg(target_os = "windows")]
//! #144 (spec §5.1): the notification-area icon's callback reaches App through the real
//! wnd_proc (`WM_NORIBA_TRAY` -> `DispatchOp::StatusItem`), and test windows never call the shell.

use std::time::{Duration, Instant};

use noriba_config::settings::SettingsState;
use noriba_gallery::widgets::WaitKind;
use noriba_gui::app::App;
use noriba_gui::attention::{Attention, AttentionSource};
use noriba_gui::status_item::TrayState;
use noriba_gui::window::test_synth::install_handler_for_test;
use noriba_gui::window::{Runner, WM_NORIBA_TRAY, Window, test_status_item_shell_calls};
use windows::Win32::UI::Shell::{NIN_SELECT, NINF_KEY};
use windows::Win32::UI::WindowsAndMessaging::{RegisterWindowMessageW, WM_CONTEXTMENU};
use windows::core::w;

/// A real-proc test window whose App has an inactive terminal waiting on a permission question.
fn waiting_app() -> (Window, App) {
    let window = Window::create_test_with_real_proc().expect("real-proc test window");
    let mut app =
        App::new_test_app_on(window, SettingsState::default(), Vec::new()).expect("test app");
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
            kind: WaitKind::Permission,
        },
    );
    app.render().expect("render");
    (window, app)
}

#[test]
fn tray_callback_opens_the_popup() {
    let (window, app) = waiting_app();
    let mut h = install_handler_for_test(window, Runner::new(app));
    assert_eq!(
        h.handler().app().window().test_status_item().unwrap().state,
        TrayState::NeedsYou(1)
    );

    h.send(WM_NORIBA_TRAY, 0, NIN_SELECT as isize);
    assert!(h.handler().app().window().test_status_popup_open());

    // A second click closes it; the keyboard and the context-menu events also toggle it.
    h.send(WM_NORIBA_TRAY, 0, NIN_SELECT as isize);
    assert!(!h.handler().app().window().test_status_popup_open());
    h.send(WM_NORIBA_TRAY, 0, (NIN_SELECT | NINF_KEY) as isize);
    assert!(h.handler().app().window().test_status_popup_open());
    h.send(WM_NORIBA_TRAY, 0, WM_CONTEXTMENU as isize);
    assert!(!h.handler().app().window().test_status_popup_open());

    // Other notifications (pointer moves, balloon events) are ignored.
    h.send(WM_NORIBA_TRAY, 0, 0x0200 /* WM_MOUSEMOVE */);
    assert!(!h.handler().app().window().test_status_popup_open());
}

#[test]
fn test_windows_never_touch_the_shell() {
    let (window, app) = waiting_app();
    let mut h = install_handler_for_test(window, Runner::new(app));
    assert!(h.handler().app().window().test_status_item_pushes() >= 1);

    h.send(WM_NORIBA_TRAY, 0, NIN_SELECT as isize);
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    assert_ne!(taskbar_created, 0);
    h.send(taskbar_created, 0, 0);
    h.handler_mut().app_mut().render().expect("render");

    assert_eq!(
        test_status_item_shell_calls(),
        0,
        "a test window only records the tray"
    );
}
