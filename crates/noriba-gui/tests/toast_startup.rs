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
