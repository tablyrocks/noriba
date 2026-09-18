use std::sync::Arc;

use noriba_config::SerdeCursorStyle;
use noriba_config::settings::TerminalSettings;
use noriba_gallery::primitives::KeyMods;
use noriba_gui::state::modal::terminal_settings::{TerminalSettingsFocus, TerminalSettingsState};
use noriba_gui::state::modal::{Modal, ModalKeyAction, handle_modal_key};
use noriba_gui::widget_id::WidgetId;

const VK_ESCAPE: u32 = 0x1B;
const VK_RETURN: u32 = 0x0D;
const VK_TAB: u32 = 0x09;
const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;

fn sample_fonts() -> Arc<Vec<String>> {
    Arc::new(vec![
        "Cascadia Code".into(),
        "Cascadia Mono".into(),
        "Consolas".into(),
        "Courier New".into(),
        "Fira Code".into(),
        "Hack".into(),
        "Inconsolata".into(),
        "JetBrains Mono".into(),
        "Lucida Console".into(),
        "Source Code Pro".into(),
    ])
}

#[test]
fn initial_focus_is_font_filter() {
    let current = TerminalSettings::default();
    let modal = Modal::terminal_settings(&current, false, sample_fonts());
    assert_eq!(modal.initial_focus(), WidgetId::TerminalSettingsFontFilter);
    assert_eq!(
        modal.focused_widget_id(),
        WidgetId::TerminalSettingsFontFilter
    );
}

#[test]
fn tab_cycles_across_all_controls() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());

    assert_eq!(state.focused_control, TerminalSettingsFocus::FontFilter);
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsFontFilter
    );

    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::FontList);
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsFontItem(state.font_list_selected_row)
    );

    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::FontSizeField);
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsFontSizeField
    );

    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::FontSizeMinus);
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsFontSizeMinus
    );

    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::FontSizePlus);
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsFontSizePlus
    );

    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::CursorStyle(0));
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsCursorStyle(0)
    );

    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::CursorBlink);
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsCursorBlink
    );

    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::ColorScheme(0));
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsColorScheme(0)
    );

    state.focus_next();
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::WslTranslatePaths
    );
    assert_eq!(state.focused_widget_id(), WidgetId::TerminalSettingsWslDrop);

    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::Cancel);
    assert_eq!(state.focused_widget_id(), WidgetId::TerminalSettingsCancel);

    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::Save);
    assert_eq!(state.focused_widget_id(), WidgetId::TerminalSettingsSave);

    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::FontFilter);

    // Shift+Tab wraps back to Save
    state.focus_prev();
    assert_eq!(state.focused_control, TerminalSettingsFocus::Save);
}

#[test]
fn typing_in_filter_narrows_candidates() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    assert_eq!(state.filtered_font_indices.len(), 10);

    // Type 'c', 'a', 's'
    state.handle_key(0, KeyMods::default(), Some('c'));
    state.handle_key(0, KeyMods::default(), Some('a'));
    state.handle_key(0, KeyMods::default(), Some('s'));

    assert_eq!(state.font_filter.text, "cas");
    assert_eq!(state.filtered_font_indices.len(), 2);
    assert_eq!(
        state.available_fonts[state.filtered_font_indices[0]],
        "Cascadia Code"
    );
    assert_eq!(
        state.available_fonts[state.filtered_font_indices[1]],
        "Cascadia Mono"
    );
}

#[test]
fn up_down_arrow_moves_candidate_selection_and_scroll_top() {
    let current = TerminalSettings {
        font: noriba_config::settings::FontSettings {
            family: "Cascadia Code".into(),
            size: 14.0,
        },
        cursor: noriba_config::settings::CursorSettings::default(),
        color_scheme: "noriba-dark".into(),
    };
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());

    assert_eq!(state.font_list_selected_row, 0);
    assert_eq!(state.font_list_scroll_top, 0);

    // Press Down 4 times: rows 1, 2, 3, 4
    for i in 1..=4 {
        state.handle_key(VK_DOWN, KeyMods::default(), None);
        assert_eq!(state.font_list_selected_row, i);
    }
    // At row 4, with 4 visible rows (0..4), scroll_top should have scrolled to 1
    assert_eq!(state.font_list_scroll_top, 1);

    // Press Up 4 times
    for _ in 0..4 {
        state.handle_key(VK_UP, KeyMods::default(), None);
    }
    assert_eq!(state.font_list_selected_row, 0);
    assert_eq!(state.font_list_scroll_top, 0);
}

#[test]
fn stepper_plus_minus_changes_font_size() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    assert_eq!(state.font_size, 14.0);
    assert_eq!(state.font_size_field.text, "14.0");

    state.step_font_size(1.0);
    assert_eq!(state.font_size, 15.0);
    assert_eq!(state.font_size_field.text, "15.0");

    state.step_font_size(-2.0);
    assert_eq!(state.font_size, 13.0);
    assert_eq!(state.font_size_field.text, "13.0");

    // Clamp min 6.0
    state.step_font_size(-50.0);
    assert_eq!(state.font_size, 6.0);
    assert_eq!(state.font_size_field.text, "6.0");

    // Clamp max 72.0
    state.step_font_size(100.0);
    assert_eq!(state.font_size, 72.0);
    assert_eq!(state.font_size_field.text, "72.0");
}

#[test]
fn return_emits_terminal_settings_confirm() {
    let current = TerminalSettings::default();
    let mut modal = Modal::terminal_settings(&current, false, sample_fonts());

    // Enter on initial focus (FontFilter) emits TerminalSettingsConfirm
    let action = handle_modal_key(&mut modal, VK_RETURN, KeyMods::default(), None);
    match action {
        ModalKeyAction::TerminalSettingsConfirm(settings, wsl) => {
            assert_eq!(settings.font.family, "Cascadia Mono");
            assert_eq!(settings.font.size, 14.0);
            assert_eq!(settings.cursor.style, SerdeCursorStyle::Block);
            assert!(settings.cursor.blinking);
            assert_eq!(settings.color_scheme, "noriba-dark");
            assert!(!wsl);
        }
        other => panic!("expected TerminalSettingsConfirm, got {other:?}"),
    }
}

#[test]
fn escape_emits_cancel() {
    let current = TerminalSettings::default();
    let mut modal = Modal::terminal_settings(&current, false, sample_fonts());
    let action = handle_modal_key(&mut modal, VK_ESCAPE, KeyMods::default(), None);
    assert!(matches!(action, ModalKeyAction::Cancel));
}

#[test]
fn tab_and_shift_tab_key_actions() {
    let current = TerminalSettings::default();
    let mut modal = Modal::terminal_settings(&current, false, sample_fonts());
    let action = handle_modal_key(&mut modal, VK_TAB, KeyMods::default(), None);
    assert!(matches!(action, ModalKeyAction::FocusNext));

    let shift_mods = KeyMods {
        shift: true,
        ctrl: false,
        alt: false,
    };
    let action = handle_modal_key(&mut modal, VK_TAB, shift_mods, None);
    assert!(matches!(action, ModalKeyAction::FocusPrev));
}
