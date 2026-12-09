#![cfg(target_os = "windows")]

#[test]
fn previous_crashes_post_one_os_notification() {
    use noriba_config::settings::SettingsState;
    use noriba_gui::app::App;
    use noriba_gui::crash::PreviousCrash;
    use noriba_gui::os_notify::{CRASH_REPORT_TID, NotifyKey, OsNotifyCommand};
    use noriba_gui::window::Window;

    let crashes = (0..5)
        .map(|i| PreviousCrash {
            report_filename: format!("crash-{i}.json"),
            summary: "boom".into(),
            timestamp: "2026-10-01T00:00:00Z".into(),
        })
        .collect();
    let window = Window::create_test().expect("test window");
    let mut app =
        App::new_test_app_on(window, SettingsState::default(), crashes).expect("test app");
    let _ = app.window().test_os_notify_commands();
    app.test_run_notification_syncs();
    let posts: Vec<_> = app
        .window()
        .test_os_notify_commands()
        .into_iter()
        .filter(|c| matches!(c, OsNotifyCommand::Post { key, .. } if *key == NotifyKey::Terminal(CRASH_REPORT_TID)))
        .collect();
    assert_eq!(posts.len(), 1, "exactly one crash notification");

    // Posted once per launch.
    app.test_run_notification_syncs();
    assert!(app.window().test_os_notify_commands().is_empty());

    app.on_os_notification_clicked(CRASH_REPORT_TID);
    assert_eq!(
        app.window().test_opened_folders(),
        vec![noriba_gui::crash::default_reports_dir()]
    );
}
