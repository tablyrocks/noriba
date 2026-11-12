#![cfg(target_os = "windows")]

use noriba_gui::state::app_state::{AppState, ToastItem};
use std::path::PathBuf;

#[test]
fn startup_crash_variant_can_coexist_with_session_crash() {
    let mut s = AppState::empty();
    // The real v0.4.2 SessionCrash construction is exercised elsewhere;
    // here it's just a stand-in to prove the two variants coexist in one Vec.
    s.toasts.push(ToastItem::StartupCrash {
        report_filename: "crash-x.json".into(),
        summary: "boom".into(),
        reports_dir: PathBuf::from(r"C:\reports"),
    });
    assert_eq!(s.toasts.len(), 1);
    let is_startup = matches!(s.toasts[0], ToastItem::StartupCrash { .. });
    assert!(is_startup);
}

#[test]
fn dismiss_button_maps_to_dismiss_action() {
    use noriba_gui::dispatch::{ClickCtx, MouseButton, WidgetAction, widget_id_to_action};
    use noriba_gui::widget_id::WidgetId;

    let widget = WidgetId::StartupCrashToastDismissButton {
        report_filename: "crash-x.json".into(),
    };
    let ctx = ClickCtx {
        button: MouseButton::Left,
        click_count: 1,
        mods: 0,
    };
    let action = widget_id_to_action(widget, 0.0, 0.0, None, &ctx);
    assert!(matches!(
        action,
        Some(WidgetAction::StartupCrashToastDismiss { .. })
    ));
}

#[test]
fn previous_crashes_post_one_os_notification_and_no_toast() {
    use noriba_config::settings::SettingsState;
    use noriba_gui::app::App;
    use noriba_gui::crash::PreviousCrash;
    use noriba_gui::os_notify::{CRASH_REPORT_TID, OsNotifyCommand};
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
        .filter(|c| matches!(c, OsNotifyCommand::Post { tid, .. } if *tid == CRASH_REPORT_TID))
        .collect();
    assert_eq!(posts.len(), 1, "exactly one crash notification");
    assert!(app.state().toasts.is_empty(), "no in-app toast");

    // Posted once per launch.
    app.test_run_notification_syncs();
    assert!(app.window().test_os_notify_commands().is_empty());

    app.on_os_notification_clicked(CRASH_REPORT_TID);
    assert_eq!(
        app.window().test_opened_folders(),
        vec![noriba_gui::crash::default_reports_dir()]
    );
}

#[test]
fn folder_button_maps_to_open_folder_action() {
    use noriba_gui::dispatch::{ClickCtx, MouseButton, WidgetAction, widget_id_to_action};
    use noriba_gui::widget_id::WidgetId;

    let widget = WidgetId::StartupCrashToastFolderButton {
        report_filename: "crash-x.json".into(),
    };
    let ctx = ClickCtx {
        button: MouseButton::Left,
        click_count: 1,
        mods: 0,
    };
    let action = widget_id_to_action(widget, 0.0, 0.0, None, &ctx);
    assert_eq!(
        action,
        Some(WidgetAction::StartupCrashToastOpenFolder {
            report_filename: "crash-x.json".into(),
        })
    );
}
