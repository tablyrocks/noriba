//! #169 Task 11b: the Settings modal's Web Browser tab ("Open links in" and
//! the "Clear browser data" button), and the Terminal tab without a Browser row.

use std::sync::Arc;

use noriba_config::OpenLinksIn;
use noriba_config::settings::TerminalSettings;
use noriba_gallery::primitives::{KeyMods, Rect};
use noriba_gui::state::modal::terminal_settings::{
    SettingsTab, TerminalSettingsFocus as F, TerminalSettingsState,
};
use noriba_gui::state::modal::{Modal, ModalForm, ModalKeyAction, handle_modal_key};
use noriba_gui::widget_id::WidgetId;
use noriba_gui::widget_tree::node::ModalFormView;

const VK_RETURN: u32 = 0x0D;
const VK_SPACE: u32 = 0x20;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VIEWPORT: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 1280.0,
    height: 800.0,
};

fn sample_fonts() -> Arc<Vec<String>> {
    Arc::new(vec!["Cascadia Mono".into(), "Consolas".into()])
}

fn state_on_web_browser_tab() -> TerminalSettingsState {
    let mut state = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts());
    state.set_tab(SettingsTab::WebBrowser);
    state
}

fn modal_on_web_browser_tab() -> Modal {
    let mut modal = Modal::terminal_settings(&TerminalSettings::default(), false, sample_fonts());
    if let ModalForm::TerminalSettings(state) = &mut modal.form {
        state.set_tab(SettingsTab::WebBrowser);
    }
    modal
}

fn view_of(modal: &mut Modal) -> Box<noriba_gui::widget_tree::node::TerminalSettingsView> {
    let ModalFormView::TerminalSettings(view) = modal.build_form_view(&[], VIEWPORT) else {
        panic!("TerminalSettings view expected");
    };
    view
}

#[test]
fn five_tabs_cycle_in_order_ending_with_network() {
    assert_eq!(
        SettingsTab::ALL,
        [
            SettingsTab::Terminal,
            SettingsTab::Appearance,
            SettingsTab::Notifications,
            SettingsTab::WebBrowser,
            SettingsTab::Network,
        ]
    );
    assert_eq!(SettingsTab::WebBrowser.label(), "Web Browser");
    assert_eq!(SettingsTab::Notifications.next(), SettingsTab::WebBrowser);
    assert_eq!(SettingsTab::WebBrowser.next(), SettingsTab::Network);
    assert_eq!(SettingsTab::Network.next(), SettingsTab::Terminal);
    assert_eq!(SettingsTab::Terminal.prev(), SettingsTab::Network);
}

#[test]
fn the_terminal_tab_has_no_browser_row() {
    let state = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts());
    assert!(!state.focus_order().contains(&F::ClearBrowserData));
    assert!(!state.focus_order().contains(&F::OpenLinksIn));
}

#[test]
fn the_web_browser_tab_focus_order_is_the_switch_then_the_clear_button() {
    let state = state_on_web_browser_tab();
    assert_eq!(
        state.focus_order(),
        vec![
            F::Tabs,
            F::OpenLinksIn,
            F::ClearBrowserData,
            F::Cancel,
            F::Save
        ]
    );
}

#[test]
fn the_web_browser_tab_view_matches_the_approved_gallery_layout() {
    let mut modal = modal_on_web_browser_tab();
    let view = view_of(&mut modal);
    assert_eq!(view.tab, SettingsTab::WebBrowser);
    let labels: Vec<&str> = view.tabs.iter().map(|t| t.1).collect();
    assert_eq!(
        labels,
        [
            "Terminal",
            "Appearance",
            "Notifications",
            "Web Browser",
            "Network"
        ]
    );
    let [noriba, system] = &view.open_links_in;
    assert_eq!(noriba.1, "noriba's browser");
    assert_eq!(system.1, "System browser");
    assert_eq!(
        noriba.4,
        WidgetId::TerminalSettingsOpenLinksIn(OpenLinksIn::Noriba)
    );
    assert_eq!(
        system.4,
        WidgetId::TerminalSettingsOpenLinksIn(OpenLinksIn::System)
    );
    assert!(noriba.2 && !system.2, "noriba's browser is the default");
    assert_eq!((noriba.0.width, noriba.0.height), (144.0, 28.0));
    let (rect, label, active, focused, id) = &view.clear_browser_data;
    assert_eq!(label, "Clear browser data...");
    assert_eq!(id, &WidgetId::TerminalSettingsClearBrowserData);
    assert!(!*active && !*focused, "an action is never on");
    assert_eq!((rect.width, rect.height), (180.0, 28.0));
    assert!(rect.y > system.0.bottom());
    assert!(rect.bottom() < view.save_button.rect.y);
}

#[test]
fn the_modal_is_600_tall_again() {
    let modal = Modal::terminal_settings(&TerminalSettings::default(), false, sample_fonts());
    assert_eq!(modal.desired_size(), (540.0, 600.0));
}

#[test]
fn clicking_a_choice_selects_it_and_focuses_the_switch() {
    let mut state = state_on_web_browser_tab();
    assert_eq!(state.open_links_in, OpenLinksIn::Noriba);
    state.handle_click(WidgetId::TerminalSettingsOpenLinksIn(OpenLinksIn::System));
    assert_eq!(state.open_links_in, OpenLinksIn::System);
    assert_eq!(state.focused_control, F::OpenLinksIn);
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsOpenLinksIn(OpenLinksIn::System)
    );
    state.handle_click(WidgetId::TerminalSettingsOpenLinksIn(OpenLinksIn::Noriba));
    assert_eq!(state.open_links_in_to_commit(), OpenLinksIn::Noriba);
}

#[test]
fn arrows_enter_and_space_flip_the_switch() {
    for vk in [VK_LEFT, VK_RIGHT, VK_RETURN, VK_SPACE] {
        let mut state = state_on_web_browser_tab();
        state.focused_control = F::OpenLinksIn;
        let action = state.handle_key(vk, KeyMods::default(), None);
        assert!(
            matches!(action, ModalKeyAction::Ignore),
            "{vk:#x}: {action:?}"
        );
        assert_eq!(state.open_links_in, OpenLinksIn::System, "{vk:#x}");
        state.handle_key(vk, KeyMods::default(), None);
        assert_eq!(state.open_links_in, OpenLinksIn::Noriba, "{vk:#x} back");
    }
}

#[test]
fn the_switch_starts_from_the_stored_setting() {
    let modal = Modal::terminal_settings(&TerminalSettings::default(), false, sample_fonts())
        .with_open_links_in(OpenLinksIn::System);
    let ModalForm::TerminalSettings(state) = &modal.form else {
        panic!("settings modal");
    };
    assert_eq!(state.open_links_in_to_commit(), OpenLinksIn::System);
}

#[test]
fn enter_and_space_on_the_clear_button_ask_to_clear_instead_of_saving() {
    for vk in [VK_RETURN, VK_SPACE] {
        let mut modal = modal_on_web_browser_tab();
        if let ModalForm::TerminalSettings(state) = &mut modal.form {
            state.focused_control = F::ClearBrowserData;
        }
        let action = handle_modal_key(&mut modal, vk, KeyMods::default(), None);
        assert!(
            matches!(action, ModalKeyAction::ClearBrowserData),
            "{vk:#x}: {action:?}"
        );
    }
}

#[test]
fn clicking_the_clear_button_focuses_it_and_changes_nothing_else() {
    let mut state = state_on_web_browser_tab();
    state.handle_click(WidgetId::TerminalSettingsClearBrowserData);
    assert_eq!(state.focused_control, F::ClearBrowserData);
    assert_eq!(state.open_links_in, OpenLinksIn::Noriba);
}

/// The button asks first and only a confirmation clears the data, with no
/// terminal and no web view (Windows full gate; the OS-neutral twin is
/// `app::tests::browser_modals`).
#[cfg(target_os = "windows")]
#[test]
fn clear_browser_data_asks_then_sends_clear_data() {
    use noriba_gui::app::App;
    use noriba_gui::dispatch::WidgetAction;
    let mut app = App::new_test_app().expect("test app");
    app.push_modal(modal_on_web_browser_tab());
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
    // Confirming sends the request.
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
