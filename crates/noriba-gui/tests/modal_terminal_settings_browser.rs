//! #169 Task 11: the Terminal tab's Browser row (the Clear browser data button).

use std::sync::Arc;

use noriba_config::settings::TerminalSettings;
use noriba_gallery::primitives::{KeyMods, Rect};
use noriba_gui::state::modal::terminal_settings::{TerminalSettingsFocus, TerminalSettingsState};
use noriba_gui::state::modal::{Modal, ModalForm, ModalKeyAction, handle_modal_key};
use noriba_gui::widget_id::WidgetId;
use noriba_gui::widget_tree::node::ModalFormView;

const VK_RETURN: u32 = 0x0D;
const VK_SPACE: u32 = 0x20;
const VIEWPORT: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 1280.0,
    height: 800.0,
};

fn sample_fonts() -> Arc<Vec<String>> {
    Arc::new(vec!["Cascadia Mono".into(), "Consolas".into()])
}

#[test]
fn the_terminal_tab_ends_with_a_browser_row_and_its_clear_data_button() {
    let current = TerminalSettings::default();
    let mut modal = Modal::terminal_settings(&current, false, sample_fonts());
    let ModalFormView::TerminalSettings(view) = modal.build_form_view(&[], VIEWPORT) else {
        panic!("TerminalSettings view expected");
    };
    let (rect, label, active, focused, id) = &view.clear_browser_data;
    assert_eq!(label, "Clear browser data");
    assert_eq!(id, &WidgetId::TerminalSettingsClearBrowserData);
    // It is an action, never "on", and not focused to begin with.
    assert!(!*active && !*focused);
    // Under the Clipboard row, same column, clear of the footer.
    let copy = &view.copy_on_select.0;
    assert_eq!((rect.x, rect.y), (copy.x, copy.y + 60.0));
    assert_eq!((rect.width, rect.height), (230.0, 28.0));
    assert!(rect.bottom() < view.save_button.rect.y);
}

#[test]
fn enter_and_space_on_the_browser_button_ask_to_clear_instead_of_saving() {
    for vk in [VK_RETURN, VK_SPACE] {
        let current = TerminalSettings::default();
        let mut modal = Modal::terminal_settings(&current, false, sample_fonts());
        if let ModalForm::TerminalSettings(state) = &mut modal.form {
            state.focused_control = TerminalSettingsFocus::ClearBrowserData;
        }
        let action = handle_modal_key(&mut modal, vk, KeyMods::default(), None);
        assert!(
            matches!(action, ModalKeyAction::ClearBrowserData),
            "{vk:#x}: {action:?}"
        );
    }
}

#[test]
fn clicking_the_browser_button_focuses_it_and_changes_nothing_else() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    state.handle_click(WidgetId::TerminalSettingsClearBrowserData);
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::ClearBrowserData
    );
}

/// The Browser button asks first and only a confirmation clears the data
/// (Windows full gate; the macOS twin is Task 15's `macos_events`).
#[cfg(target_os = "windows")]
#[test]
fn clear_browser_data_asks_then_sends_clear_data() {
    use noriba_gui::app::App;
    use noriba_gui::dispatch::WidgetAction;
    let mut app = App::new_test_app().expect("test app");
    app.push_modal(Modal::terminal_settings(
        &TerminalSettings::default(),
        false,
        sample_fonts(),
    ));
    let click = |app: &mut App| {
        app.dispatch(WidgetAction::TerminalSettingsClick(
            WidgetId::TerminalSettingsClearBrowserData,
        ));
    };
    // Clicking asks (a confirmation over the settings) and clears nothing.
    click(&mut app);
    assert_eq!(app.modal_stack().len(), 2);
    assert!(matches!(
        app.modal_stack().last().unwrap().form,
        ModalForm::ClearBrowserData
    ));
    assert_eq!(app.window().test_browser_clear_data_requests(), 0);
    app.close_top_modal_cancel();
    for _ in 0..200 {
        app.drive_modal_animation();
        if app.modal_stack().len() == 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(app.modal_stack().len(), 1);
    assert_eq!(app.window().test_browser_clear_data_requests(), 0);
    // Confirming sends the request, with no terminal and no web view.
    click(&mut app);
    app.dispatch(WidgetAction::ModalDestructive);
    for _ in 0..200 {
        app.drive_modal_animation();
        if app.modal_stack().len() == 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(app.window().test_browser_clear_data_requests(), 1);
}
