#![cfg(target_os = "windows")]

use noriba_gallery::primitives::KeyMods;
use noriba_gui::app::App;
use noriba_gui::dispatch::{ClickCtx, MouseButton, WidgetAction, widget_id_to_action};
use noriba_gui::shortcut::{ShortcutAction, ShortcutScheme, key_to_shortcut};
use noriba_gui::state::modal::{Modal, ModalForm};
use noriba_gui::widget_id::WidgetId;

const VK_OEM_COMMA: u32 = 0xBC;

fn ctrl_only() -> KeyMods {
    KeyMods {
        shift: false,
        ctrl: true,
        alt: false,
        cmd: false,
    }
}

fn ctx() -> ClickCtx {
    ClickCtx {
        button: MouseButton::Left,
        click_count: 1,
        mods: 0,
    }
}

#[test]
fn ctrl_comma_resolves_to_open_terminal_settings_shortcut() {
    let action = key_to_shortcut(VK_OEM_COMMA, ctrl_only(), ShortcutScheme::Windows);
    assert_eq!(action, Some(ShortcutAction::OpenTerminalSettings));

    // Ctrl+Shift+, should not trigger
    let with_shift = KeyMods {
        shift: true,
        ctrl: true,
        alt: false,
        cmd: false,
    };
    assert_eq!(
        key_to_shortcut(VK_OEM_COMMA, with_shift, ShortcutScheme::Windows),
        None
    );

    // Ctrl+Alt+, should not trigger
    let with_alt = KeyMods {
        shift: false,
        ctrl: true,
        alt: true,
        cmd: false,
    };
    assert_eq!(
        key_to_shortcut(VK_OEM_COMMA, with_alt, ShortcutScheme::Windows),
        None
    );

    // Comma alone should not trigger
    let no_mods = KeyMods::default();
    assert_eq!(
        key_to_shortcut(VK_OEM_COMMA, no_mods, ShortcutScheme::Windows),
        None
    );
}

#[test]
fn sidebar_settings_button_widget_id_maps_to_open_terminal_settings_action() {
    let action = widget_id_to_action(WidgetId::SidebarSettingsButton, 0.0, 0.0, None, &ctx());
    assert_eq!(action, Some(WidgetAction::OpenTerminalSettings));
}

#[test]
fn ctrl_comma_opens_terminal_settings_modal_on_app() {
    let mut app = App::new_test_app().expect("App::new_test_app should succeed");
    assert!(app.modal_stack().is_empty());

    // Dispatch Ctrl+, shortcut
    let handled = app.handle_key_shortcut(VK_OEM_COMMA, ctrl_only());
    assert!(handled, "Ctrl+, shortcut should be handled");

    // Verify modal_stack has exactly one TerminalSettings modal
    assert_eq!(app.modal_stack().len(), 1);
    assert!(
        matches!(app.modal_stack()[0].form, ModalForm::TerminalSettings(_)),
        "Top modal should be TerminalSettings"
    );

    // Verify cached_system_fonts is populated
    assert!(app.cached_system_fonts.is_some());
    let fonts = app.cached_system_fonts.as_ref().unwrap();
    assert!(!fonts.is_empty(), "Cached system fonts should not be empty");
}

#[test]
fn ctrl_comma_is_ignored_when_modal_already_active() {
    let mut app = App::new_test_app().expect("App::new_test_app should succeed");

    // Push an initial modal (NewProject)
    app.push_modal(Modal::new_project());
    assert_eq!(app.modal_stack().len(), 1);

    // Pressing Ctrl+, when modal is active should be ignored
    let handled = app.handle_key_shortcut(VK_OEM_COMMA, ctrl_only());
    assert!(!handled, "Ctrl+, should be ignored when a modal is active");
    assert_eq!(app.modal_stack().len(), 1);

    // Directly invoking open_terminal_settings_modal should also be a no-op
    app.open_terminal_settings_modal();
    assert_eq!(app.modal_stack().len(), 1);
    assert!(
        matches!(app.modal_stack()[0].form, ModalForm::NewProject { .. }),
        "Original modal should remain on top"
    );
}

#[test]
fn sidebar_settings_button_click_opens_terminal_settings_modal() {
    let mut app = App::new_test_app().expect("App::new_test_app should succeed");
    assert!(app.modal_stack().is_empty());

    // Dispatch click on SidebarSettingsButton
    app.dispatch(WidgetAction::OpenTerminalSettings);

    assert_eq!(app.modal_stack().len(), 1);
    assert!(
        matches!(app.modal_stack()[0].form, ModalForm::TerminalSettings(_)),
        "Clicking settings button should open TerminalSettings modal"
    );
}
