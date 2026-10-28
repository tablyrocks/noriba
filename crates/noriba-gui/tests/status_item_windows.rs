#![cfg(target_os = "windows")]
//! #144 (spec §5.1): the notification-area icon's callback reaches App through the real
//! wnd_proc (`WM_NORIBA_TRAY` -> `DispatchOp::StatusItem`), and test windows never call the shell.
//! The popup window is unowned, paints through App and closes when it loses activation.

use std::time::{Duration, Instant};

use noriba_config::settings::SettingsState;
use noriba_gallery::widgets::WaitKind;
use noriba_gui::app::App;
use noriba_gui::attention::{Attention, AttentionSource};
use noriba_gui::status_item::TrayState;
use noriba_gui::window::test_synth::install_handler_for_test;
use noriba_gui::window::{Runner, WM_NORIBA_TRAY, Window, test_status_item_shell_calls};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::Shell::{NIN_SELECT, NINF_KEY};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, IsWindow, RegisterWindowMessageW,
    WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WM_CONTEXTMENU, WM_KEYDOWN, WM_PAINT, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST,
};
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

/// The real popup window of a real-proc test window, created hidden.
fn hidden_popup(window: Window) -> HWND {
    let raw = window
        .test_create_status_popup_hidden()
        .expect("the popup window is created");
    HWND(raw as *mut core::ffi::c_void)
}

#[test]
fn popup_window_has_no_owner_and_is_a_tool_window() {
    let (window, _app) = waiting_app();
    let popup = hidden_popup(window);

    // Owned by nothing, so it opens on the current virtual desktop and never counts as one of
    // noriba's own windows for focus (spec §5.1, §8-3).
    let owner = unsafe { GetWindow(popup, GW_OWNER) }.unwrap_or_default();
    assert!(owner.0.is_null(), "the popup has no owner");
    let ex = unsafe { GetWindowLongPtrW(popup, GWL_EXSTYLE) } as u32;
    assert_eq!(ex & WS_EX_TOOLWINDOW.0, WS_EX_TOOLWINDOW.0);
    assert_eq!(ex & WS_EX_TOPMOST.0, WS_EX_TOPMOST.0);
}

#[test]
fn popup_paint_draws_through_app() {
    let (window, app) = waiting_app();
    let popup = hidden_popup(window);
    let mut h = install_handler_for_test(window, Runner::new(app));
    h.send(WM_NORIBA_TRAY, 0, NIN_SELECT as isize);
    assert!(h.handler().app().window().test_status_popup_open());

    let before = window.test_status_popup_present_count().expect("a surface");
    h.send_to(popup, WM_PAINT, 0, 0);
    let after = window.test_status_popup_present_count().expect("a surface");
    assert!(
        after > before,
        "WM_PAINT presents a frame ({before} -> {after})"
    );
}

#[test]
fn popup_deactivation_dismisses() {
    let (window, app) = waiting_app();
    let popup = hidden_popup(window);
    let mut h = install_handler_for_test(window, Runner::new(app));
    h.send(WM_NORIBA_TRAY, 0, NIN_SELECT as isize);
    assert!(h.handler().app().window().test_status_popup_open());

    h.send_to(popup, WM_ACTIVATE, WA_INACTIVE as usize, 0);
    assert!(!h.handler().app().window().test_status_popup_open());

    // The icon click that caused the deactivation does not open it again at once.
    h.send(WM_NORIBA_TRAY, 0, NIN_SELECT as isize);
    assert!(!h.handler().app().window().test_status_popup_open());
}

#[test]
fn popup_escape_and_close_close_it() {
    let (window, app) = waiting_app();
    let popup = hidden_popup(window);
    let mut h = install_handler_for_test(window, Runner::new(app));
    h.send(WM_NORIBA_TRAY, 0, NIN_SELECT as isize);
    assert!(h.handler().app().window().test_status_popup_open());

    h.send_to(popup, WM_KEYDOWN, VK_ESCAPE.0 as usize, 0);
    assert!(!h.handler().app().window().test_status_popup_open());

    // Alt+F4 (`WM_CLOSE`) closes it through App too, and the window survives for the next open.
    h.send(WM_NORIBA_TRAY, 0, NIN_SELECT as isize);
    h.send_to(popup, WM_CLOSE, 0, 0);
    assert!(!h.handler().app().window().test_status_popup_open());
    assert!(unsafe { IsWindow(Some(popup)) }.as_bool());
}
