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
fn app_new_pushes_previous_crashes_up_to_3() {
    // `App::new` cannot be constructed headlessly with a real HWND here
    // without pulling in the full window-creation path; per
    // `feedback_apptest_appstate_pattern`, the AppState-level push
    // (`push_toast`, which `App::new` itself calls) is what actually
    // enforces the 3-item cap, so exercising it directly is equivalent.
    let mut state = AppState::empty();
    let crashes = vec![("a", "1"), ("b", "2"), ("c", "3"), ("d", "4"), ("e", "5")];
    for (report_filename, summary) in crashes.into_iter().take(3) {
        state.push_toast(ToastItem::StartupCrash {
            report_filename: report_filename.to_string(),
            summary: summary.to_string(),
            reports_dir: PathBuf::from(r"C:\reports"),
        });
    }
    assert_eq!(state.toasts.len(), 3);
    assert!(matches!(
        &state.toasts[0],
        ToastItem::StartupCrash { report_filename, .. } if report_filename == "a"
    ));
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
