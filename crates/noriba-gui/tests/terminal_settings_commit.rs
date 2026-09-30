#![cfg(target_os = "windows")]

use tempfile::TempDir;

use noriba_config::SerdeCursorStyle;
use noriba_config::settings::{
    ClipboardSettings, CursorSettings, DragDropSettings, FontSettings, SettingsState,
    TerminalSettings,
};
use noriba_config::settings_io;
use noriba_gallery::primitives::KeyMods;
use noriba_gui::app::App;
use noriba_gui::dispatch::{ClickCtx, MouseButton, WidgetAction, widget_id_to_action};
use noriba_gui::state::modal::{ModalAnimation, ModalForm};
use noriba_gui::state::persist::SaveHandle;
use noriba_gui::widget_id::WidgetId;
use noriba_terminal::CursorStyle;

#[test]
fn confirm_terminal_settings_updates_app_state_and_appearance() {
    let mut app = App::new_test_app().expect("App::new_test_app should succeed");

    let initial_cell_size = app.painter.cell_size();

    let new_settings = TerminalSettings {
        font: FontSettings {
            family: "Consolas".into(),
            size: 20.0,
        },
        cursor: CursorSettings {
            style: SerdeCursorStyle::Bar,
            blinking: false,
        },
        color_scheme: "solarized-dark".into(),
        bell: noriba_config::BellStyle::default(),
    };
    let wsl_paths = true;

    app.confirm_terminal_settings(new_settings.clone(), wsl_paths);

    // 1. Updates app.settings.terminal and drag_drop.wsl_translate_paths.
    assert_eq!(app.settings.terminal, new_settings);
    assert!(app.settings.drag_drop.wsl_translate_paths);

    // 2. Updates app.cursor_style and app.cursor_blinking.
    assert_eq!(app.cursor_style, CursorStyle::Bar);
    assert!(!app.cursor_blinking);
    assert_eq!(app.terminal_defaults.cursor_style, CursorStyle::Bar);
    assert!(!app.terminal_defaults.cursor_blinking);

    // 3. Calling it with a new font size changes app.painter.cell_size().
    let new_cell_size = app.painter.cell_size();
    assert_ne!(new_cell_size, initial_cell_size);
    assert!(new_cell_size.0 > initial_cell_size.0);
    assert!(new_cell_size.1 > initial_cell_size.1);
}

#[test]
fn confirm_terminal_settings_persists_via_settings_save() {
    let mut app = App::new_test_app().expect("App::new_test_app should succeed");

    let dir = TempDir::new().unwrap();
    let path = dir.path().join("settings.toml");
    let handle = SaveHandle::<SettingsState>::spawn(path.clone());
    app.settings_save = Some(handle);

    let new_settings = TerminalSettings {
        font: FontSettings {
            family: "Cascadia Code".into(),
            size: 16.0,
        },
        cursor: CursorSettings {
            style: SerdeCursorStyle::Underscore,
            blinking: true,
        },
        color_scheme: "monokai".into(),
        bell: noriba_config::BellStyle::default(),
    };
    app.confirm_terminal_settings(new_settings.clone(), true);

    // Flush and join settings save thread to ensure write completed.
    let handle = app.settings_save.take().unwrap();
    handle.flush_and_join();

    let loaded = settings_io::load(&path).expect("settings should be saved to file");
    assert_eq!(loaded.terminal, new_settings);
    assert!(loaded.drag_drop.wsl_translate_paths);
}

#[test]
fn app_startup_with_custom_terminal_settings_restores_appearance() {
    let initial_app = App::new_test_app().expect("App::new_test_app should succeed");
    let default_cell_size = initial_app.painter.cell_size();

    let custom_settings = SettingsState {
        terminal: TerminalSettings {
            font: FontSettings {
                family: "Consolas".into(),
                size: 24.0,
            },
            cursor: CursorSettings {
                style: SerdeCursorStyle::Underscore,
                blinking: false,
            },
            color_scheme: "nord".into(),
            bell: noriba_config::BellStyle::default(),
        },
        drag_drop: DragDropSettings {
            wsl_translate_paths: true,
        },
        ..Default::default()
    };

    let app = App::new_test_app_with_settings(custom_settings.clone())
        .expect("App::new_test_app_with_settings should succeed");

    assert_eq!(app.settings.terminal.font.family, "Consolas");
    assert_eq!(app.settings.terminal.font.size, 24.0);
    assert_eq!(app.cursor_style, CursorStyle::Underscore);
    assert!(!app.cursor_blinking);
    assert_eq!(app.terminal_defaults.cursor_style, CursorStyle::Underscore);
    assert!(!app.terminal_defaults.cursor_blinking);

    let custom_cell_size = app.painter.cell_size();
    assert_ne!(custom_cell_size, default_cell_size);
    assert!(custom_cell_size.1 > default_cell_size.1);
}

#[test]
fn modal_return_key_confirms_terminal_settings() {
    let mut app = App::new_test_app().expect("App::new_test_app should succeed");
    app.open_terminal_settings_modal();
    assert_eq!(app.modal_stack().len(), 1);

    if let ModalForm::TerminalSettings(state) = &mut app.modal_stack_mut()[0].form {
        state.cursor_style = SerdeCursorStyle::Bar;
        state.cursor_blinking = false;
        state.font_size = 18.0;
        state.wsl_translate_paths = true;
    }

    const VK_RETURN: u32 = 0x0D;
    let handled = app.dispatch_key_maybe_modal(VK_RETURN, KeyMods::default(), None);
    assert!(handled, "Enter key should be handled by modal");

    assert_eq!(app.cursor_style, CursorStyle::Bar);
    assert!(!app.cursor_blinking);
    assert!(app.settings.drag_drop.wsl_translate_paths);
    assert_eq!(app.settings.terminal.font.size, 18.0);

    // Modal should be in Closing state.
    assert!(matches!(
        app.modal_stack()[0].animation,
        ModalAnimation::Closing { .. }
    ));
}

#[test]
fn save_button_click_confirms_terminal_settings() {
    let mut app = App::new_test_app().expect("App::new_test_app should succeed");
    app.open_terminal_settings_modal();
    assert_eq!(app.modal_stack().len(), 1);

    if let ModalForm::TerminalSettings(state) = &mut app.modal_stack_mut()[0].form {
        state.cursor_style = SerdeCursorStyle::Underscore;
        state.font_size = 22.0;
    }

    let click = ClickCtx {
        button: MouseButton::Left,
        click_count: 1,
        mods: 0,
    };
    let action = widget_id_to_action(WidgetId::TerminalSettingsSave, 0.0, 0.0, None, &click);
    assert_eq!(action, Some(WidgetAction::ModalPrimary));

    app.dispatch(action.unwrap());

    assert_eq!(app.cursor_style, CursorStyle::Underscore);
    assert_eq!(app.settings.terminal.font.size, 22.0);
    assert!(matches!(
        app.modal_stack()[0].animation,
        ModalAnimation::Closing { .. }
    ));
}

#[test]
fn saving_the_clipboard_toggles_commits_them() {
    let mut app = App::new_test_app().expect("App::new_test_app should succeed");
    app.open_terminal_settings_modal();
    if let ModalForm::TerminalSettings(state) = &mut app.modal_stack_mut()[0].form {
        // The test app starts with both off; turn both on.
        state.handle_click(WidgetId::TerminalSettingsCopyOnSelect);
        state.handle_click(WidgetId::TerminalSettingsRightClickPaste);
    }
    const VK_RETURN: u32 = 0x0D;
    if let ModalForm::TerminalSettings(state) = &mut app.modal_stack_mut()[0].form {
        state.focused_control =
            noriba_gui::state::modal::terminal_settings::TerminalSettingsFocus::Save;
    }
    assert!(app.dispatch_key_maybe_modal(VK_RETURN, KeyMods::default(), None));
    assert_eq!(
        app.clipboard_settings(),
        ClipboardSettings {
            copy_on_select: true,
            right_click_paste: true,
        }
    );
}

#[test]
fn saving_an_untouched_modal_keeps_the_stored_clipboard_settings() {
    // Review Focus 3: the modal must start from the stored values, not
    // from `ClipboardSettings::default()`.
    let mut app = App::new_test_app().expect("App::new_test_app should succeed");
    let stored = ClipboardSettings {
        copy_on_select: false,
        right_click_paste: true,
    };
    app.set_clipboard_settings(stored);
    app.open_terminal_settings_modal();
    const VK_RETURN: u32 = 0x0D;
    if let ModalForm::TerminalSettings(state) = &mut app.modal_stack_mut()[0].form {
        state.focused_control =
            noriba_gui::state::modal::terminal_settings::TerminalSettingsFocus::Save;
    }
    assert!(app.dispatch_key_maybe_modal(VK_RETURN, KeyMods::default(), None));
    assert_eq!(app.clipboard_settings(), stored);
}

#[test]
fn saving_the_clipboard_toggles_persists_them_to_settings_toml() {
    // Review Focus 4: `mark_settings_dirty` rebuilds `SettingsState` field
    // by field, so `clipboard` must be carried over.
    let mut app = App::new_test_app().expect("App::new_test_app should succeed");
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("settings.toml");
    app.settings_save = Some(SaveHandle::<SettingsState>::spawn(path.clone()));

    app.open_terminal_settings_modal();
    if let ModalForm::TerminalSettings(state) = &mut app.modal_stack_mut()[0].form {
        state.handle_click(WidgetId::TerminalSettingsCopyOnSelect); // off -> on
    }
    let (settings, wsl) = match &app.modal_stack()[0].form {
        ModalForm::TerminalSettings(state) => state.to_settings(),
        _ => unreachable!("terminal settings modal"),
    };
    app.confirm_terminal_settings(settings, wsl);

    app.settings_save.take().unwrap().flush_and_join();
    let loaded = settings_io::load(&path).expect("settings saved");
    assert_eq!(
        loaded.clipboard,
        ClipboardSettings {
            copy_on_select: true,
            right_click_paste: false,
        }
    );
}
