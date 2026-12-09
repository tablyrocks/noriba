#![cfg(target_os = "windows")]
//! v0.5.2: a toast click reaches App through the real wnd_proc
//! (`WM_NORIBA_OS_NOTIFY` -> `DispatchOp::OsNotificationClicked`).

use noriba_config::settings::SettingsState;
use noriba_gui::app::App;
use noriba_gui::window::test_synth::install_handler_for_test;
use noriba_gui::window::{Runner, WM_NORIBA_OS_NOTIFY, Window, test_push_os_notify_click};

#[test]
fn wm_noriba_os_notify_activates_the_clicked_terminal() {
    let window = Window::create_test_with_real_proc().expect("real-proc test window");
    let mut app =
        App::new_test_app_on(window, SettingsState::default(), Vec::new()).expect("test app");
    let _active = app.test_seed_fake_session();
    let (bg, _fake) = app.test_seed_fake_session_inactive();
    let mut h = install_handler_for_test(window, Runner::new(app));

    test_push_os_notify_click(&bg.into_uuid().to_string());
    h.send(WM_NORIBA_OS_NOTIFY, 0, 0);
    assert_eq!(h.handler().app().state().active_terminal, Some(bg));
    assert_eq!(h.handler().app().window().test_bring_to_front_requests(), 1);

    // #357: a project-scoped identifier brings the window forward and never activates a terminal, even when
    // its UUID is a live terminal's.
    let (other, _fake2) = h.handler_mut().app_mut().test_seed_fake_session_inactive();
    let before = h.handler().app().window().test_bring_to_front_requests();
    test_push_os_notify_click(&format!("pm:{}", other.into_uuid()));
    h.send(WM_NORIBA_OS_NOTIFY, 0, 0);
    assert_eq!(h.handler().app().state().active_terminal, Some(bg));
    assert_eq!(
        h.handler().app().window().test_bring_to_front_requests(),
        before + 1
    );

    test_push_os_notify_click("not-a-uuid");
    h.send(WM_NORIBA_OS_NOTIFY, 0, 0);
    assert_eq!(
        h.handler().app().state().active_terminal,
        Some(bg),
        "a bad id is ignored"
    );
    assert_eq!(
        h.handler().app().window().test_bring_to_front_requests(),
        before + 1,
        "a bad id never brings noriba forward"
    );
}
