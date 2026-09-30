//! Saving the Terminal Settings modal commits `[keyboard] option_as_meta`
//! only when the modal shows the Option-as-Meta panel (mac.4 §1-5).

use std::sync::Arc;

use tempfile::TempDir;

use noriba_config::settings::SettingsState;
use noriba_config::{OptionAsMeta, settings_io};
use noriba_gui::app::App;
use noriba_gui::state::modal::terminal_settings::BottomLeftPanel;
use noriba_gui::state::modal::{Modal, ModalForm};
use noriba_gui::state::persist::SaveHandle;
use noriba_gui::widget_id::WidgetId;

fn fonts() -> Arc<Vec<String>> {
    Arc::new(vec!["Menlo".into(), "Cascadia Mono".into()])
}

fn save_top_modal(app: &mut App, modal: Modal) {
    let (settings, wsl) = match &modal.form {
        ModalForm::TerminalSettings(state) => state.to_settings(),
        _ => unreachable!("terminal settings modal"),
    };
    app.push_modal(modal);
    app.confirm_terminal_settings(settings, wsl);
}

#[test]
fn saving_the_option_panel_commits_option_as_meta() {
    let mut app = App::new_test_app().expect("test app");
    let terminal = app.settings().terminal.clone();
    let mut modal = Modal::terminal_settings_for(
        &terminal,
        false,
        OptionAsMeta::Left,
        BottomLeftPanel::OptionAsMeta,
        fonts(),
    );
    if let ModalForm::TerminalSettings(state) = &mut modal.form {
        state.handle_click(WidgetId::TerminalSettingsOptionAsMeta); // Left → Both
    }
    save_top_modal(&mut app, modal);
    assert_eq!(app.settings().keyboard.option_as_meta, OptionAsMeta::Both);
}

#[test]
fn saving_the_wsl_panel_leaves_option_as_meta_untouched() {
    let mut app = App::new_test_app().expect("test app");
    let terminal = app.settings().terminal.clone();
    save_top_modal(&mut app, Modal::terminal_settings(&terminal, true, fonts()));
    assert_eq!(app.settings().keyboard.option_as_meta, OptionAsMeta::Left);
    assert!(app.settings().drag_drop.wsl_translate_paths);
}

#[test]
fn saving_commits_the_clipboard_toggles() {
    let mut app = App::new_test_app().expect("test app");
    let terminal = app.settings().terminal.clone();
    let mut modal = Modal::terminal_settings(&terminal, false, fonts())
        .with_clipboard(app.clipboard_settings());
    if let ModalForm::TerminalSettings(state) = &mut modal.form {
        state.handle_click(WidgetId::TerminalSettingsRightClickPaste); // off -> on
    }
    save_top_modal(&mut app, modal);
    assert!(!app.clipboard_settings().copy_on_select);
    assert!(app.clipboard_settings().right_click_paste);
}

/// QA KEY-010: Save writes `[keyboard] option_as_meta` to settings.toml
/// (into a `TempDir`, never the real file).
#[test]
fn saving_the_option_panel_writes_option_as_meta_to_settings_toml() {
    let mut app = App::new_test_app().expect("test app");
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("settings.toml");
    app.settings_save = Some(SaveHandle::<SettingsState>::spawn(path.clone()));

    let terminal = app.settings().terminal.clone();
    let mut modal = Modal::terminal_settings_for(
        &terminal,
        false,
        OptionAsMeta::Left,
        BottomLeftPanel::OptionAsMeta,
        fonts(),
    );
    if let ModalForm::TerminalSettings(state) = &mut modal.form {
        state.handle_click(WidgetId::TerminalSettingsOptionAsMeta); // Left -> Both
    }
    save_top_modal(&mut app, modal);
    app.settings_save.take().unwrap().flush_and_join();

    let text = std::fs::read_to_string(&path).expect("settings.toml was written");
    assert!(
        text.contains("[keyboard]") && text.contains("option_as_meta = \"both\""),
        "settings.toml was:\n{text}"
    );
    assert_eq!(
        settings_io::load(&path).unwrap().keyboard.option_as_meta,
        OptionAsMeta::Both
    );
}

/// QA CLIP-024 (macOS): Save writes `[clipboard]` to settings.toml (into a
/// `TempDir`, never the real file), so the toggles come back after a restart.
#[test]
fn saving_the_clipboard_toggles_writes_them_to_settings_toml() {
    let mut app = App::new_test_app().expect("test app");
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("settings.toml");
    app.settings_save = Some(SaveHandle::<SettingsState>::spawn(path.clone()));

    let terminal = app.settings().terminal.clone();
    let mut modal = Modal::terminal_settings(&terminal, false, fonts())
        .with_clipboard(app.clipboard_settings());
    if let ModalForm::TerminalSettings(state) = &mut modal.form {
        state.handle_click(WidgetId::TerminalSettingsCopyOnSelect); // off -> on
    }
    save_top_modal(&mut app, modal);

    app.settings_save.take().unwrap().flush_and_join();
    let loaded = settings_io::load(&path).expect("settings saved");
    assert_eq!(
        loaded.clipboard,
        noriba_config::settings::ClipboardSettings {
            copy_on_select: true,
            right_click_paste: false,
        }
    );
}
