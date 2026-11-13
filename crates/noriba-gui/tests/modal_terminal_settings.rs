use std::sync::Arc;

use noriba_config::OptionAsMeta;
use noriba_config::settings::{ClipboardSettings, NotificationSettings, TerminalSettings};
use noriba_config::{BellStyle, SerdeCursorStyle};
use noriba_gallery::primitives::{KeyMods, Rect};
use noriba_gui::state::modal::terminal_settings::BottomLeftPanel;
use noriba_gui::state::modal::terminal_settings::{
    SettingsTab, TerminalSettingsFocus, TerminalSettingsState,
};
use noriba_gui::state::modal::{Modal, ModalForm, ModalKeyAction, handle_modal_key};
use noriba_gui::widget_id::WidgetId;
use noriba_gui::widget_tree::node::ModalFormView;

const VK_ESCAPE: u32 = 0x1B;
const VK_RETURN: u32 = 0x0D;
const VK_TAB: u32 = 0x09;
const VK_SPACE: u32 = 0x20;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_1: u32 = 0x31;
const VK_2: u32 = 0x32;
const VK_3: u32 = 0x33;
const VK_4: u32 = 0x34;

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
    // v0.5.3: Tab walks the current tab only (strip, controls, Cancel, Save).
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());

    assert_eq!(state.focused_control, TerminalSettingsFocus::FontFilter);
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsFontFilter
    );

    let terminal_tab = [
        (
            TerminalSettingsFocus::FontList,
            WidgetId::TerminalSettingsFontItem(state.font_list_selected_row),
        ),
        (
            TerminalSettingsFocus::FontSizeField,
            WidgetId::TerminalSettingsFontSizeField,
        ),
        (
            TerminalSettingsFocus::FontSizeMinus,
            WidgetId::TerminalSettingsFontSizeMinus,
        ),
        (
            TerminalSettingsFocus::FontSizePlus,
            WidgetId::TerminalSettingsFontSizePlus,
        ),
        (
            TerminalSettingsFocus::CursorStyle(0),
            WidgetId::TerminalSettingsCursorStyle(0),
        ),
        (
            TerminalSettingsFocus::CursorBlink,
            WidgetId::TerminalSettingsCursorBlink,
        ),
        (
            TerminalSettingsFocus::ColorSchemeList,
            WidgetId::TerminalSettingsColorSchemeItem(0),
        ),
        (
            TerminalSettingsFocus::WslTranslatePaths,
            WidgetId::TerminalSettingsWslDrop,
        ),
        (
            TerminalSettingsFocus::CopyOnSelect,
            WidgetId::TerminalSettingsCopyOnSelect,
        ),
        (
            TerminalSettingsFocus::RightClickPaste,
            WidgetId::TerminalSettingsRightClickPaste,
        ),
        (
            TerminalSettingsFocus::ClearBrowserData,
            WidgetId::TerminalSettingsClearBrowserData,
        ),
        (
            TerminalSettingsFocus::Cancel,
            WidgetId::TerminalSettingsCancel,
        ),
        (TerminalSettingsFocus::Save, WidgetId::TerminalSettingsSave),
        (
            TerminalSettingsFocus::Tabs,
            WidgetId::TerminalSettingsTab(SettingsTab::Terminal),
        ),
        (
            TerminalSettingsFocus::FontFilter,
            WidgetId::TerminalSettingsFontFilter,
        ),
    ];
    for (focus, widget) in &terminal_tab {
        state.focus_next();
        assert_eq!(state.focused_control, *focus);
        assert_eq!(state.focused_widget_id(), *widget);
    }

    // Shift+Tab wraps back through the strip to Save
    state.focus_prev();
    assert_eq!(state.focused_control, TerminalSettingsFocus::Tabs);
    state.focus_prev();
    assert_eq!(state.focused_control, TerminalSettingsFocus::Save);
    state.focus_prev();
    assert_eq!(state.focused_control, TerminalSettingsFocus::Cancel);
    state.focus_prev();
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::ClearBrowserData
    );
    state.focus_prev();
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::RightClickPaste
    );
    state.focus_prev();
    assert_eq!(state.focused_control, TerminalSettingsFocus::CopyOnSelect);
    state.focus_prev();
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::WslTranslatePaths
    );

    // The Notifications tab: Bell, OS Notifications, Hide Message.
    state.os_notifications = true;
    state.set_tab(SettingsTab::Notifications);
    let notifications_tab = [
        (
            TerminalSettingsFocus::BellMode,
            WidgetId::TerminalSettingsBellMode,
        ),
        (
            TerminalSettingsFocus::OsNotifications,
            WidgetId::TerminalSettingsOsNotifications,
        ),
        (
            TerminalSettingsFocus::HideMessage,
            WidgetId::TerminalSettingsHideMessage,
        ),
        (
            TerminalSettingsFocus::Cancel,
            WidgetId::TerminalSettingsCancel,
        ),
        (TerminalSettingsFocus::Save, WidgetId::TerminalSettingsSave),
        (
            TerminalSettingsFocus::Tabs,
            WidgetId::TerminalSettingsTab(SettingsTab::Notifications),
        ),
    ];
    for (focus, widget) in &notifications_tab {
        state.focus_next();
        assert_eq!(state.focused_control, *focus);
        assert_eq!(state.focused_widget_id(), *widget);
    }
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
        bell: noriba_config::BellStyle::default(),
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
            assert_eq!(settings.font.family, noriba_config::default_font_family());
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
        cmd: false,
    };
    let action = handle_modal_key(&mut modal, VK_TAB, shift_mods, None);
    assert!(matches!(action, ModalKeyAction::FocusPrev));
}

// ─────────────────────────────────────────────────────────────────────────
// Mouse-click handling on interior controls (v0.4.0 fix).
// The keyboard path already mutates state through `handle_key`; the click
// path must reach the same mutations through `handle_click(widget_id)`.
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn click_font_filter_focuses_filter() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    state.focused_control = TerminalSettingsFocus::CursorBlink;

    state.handle_click(WidgetId::TerminalSettingsFontFilter);
    assert_eq!(state.focused_control, TerminalSettingsFocus::FontFilter);
    assert!(state.font_filter.focused);
    assert!(!state.font_size_field.focused);
}

#[test]
fn click_font_size_field_focuses_it() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());

    state.handle_click(WidgetId::TerminalSettingsFontSizeField);
    assert_eq!(state.focused_control, TerminalSettingsFocus::FontSizeField);
    assert!(!state.font_filter.focused);
    assert!(state.font_size_field.focused);
}

#[test]
fn click_font_item_selects_and_confirms_font() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());

    state.handle_click(WidgetId::TerminalSettingsFontItem(3));
    assert_eq!(state.focused_control, TerminalSettingsFocus::FontList);
    assert_eq!(state.font_list_selected_row, 3);
    assert_eq!(state.selected_font, "Courier New");
}

#[test]
fn click_font_size_minus_decrements() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    assert_eq!(state.font_size, 14.0);

    state.handle_click(WidgetId::TerminalSettingsFontSizeMinus);
    assert_eq!(state.font_size, 13.0);
    assert_eq!(state.font_size_field.text, "13.0");
    assert_eq!(state.focused_control, TerminalSettingsFocus::FontSizeMinus);
}

#[test]
fn click_font_size_plus_increments() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    assert_eq!(state.font_size, 14.0);

    state.handle_click(WidgetId::TerminalSettingsFontSizePlus);
    assert_eq!(state.font_size, 15.0);
    assert_eq!(state.font_size_field.text, "15.0");
    assert_eq!(state.focused_control, TerminalSettingsFocus::FontSizePlus);
}

#[test]
fn click_cursor_style_sets_style() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    assert_eq!(state.cursor_style, SerdeCursorStyle::Block);

    state.handle_click(WidgetId::TerminalSettingsCursorStyle(1));
    assert_eq!(state.cursor_style, SerdeCursorStyle::Underscore);
    assert_eq!(state.focused_control, TerminalSettingsFocus::CursorStyle(1));

    state.handle_click(WidgetId::TerminalSettingsCursorStyle(2));
    assert_eq!(state.cursor_style, SerdeCursorStyle::Bar);
    assert_eq!(state.focused_control, TerminalSettingsFocus::CursorStyle(2));

    state.handle_click(WidgetId::TerminalSettingsCursorStyle(0));
    assert_eq!(state.cursor_style, SerdeCursorStyle::Block);
    assert_eq!(state.focused_control, TerminalSettingsFocus::CursorStyle(0));
}

#[test]
fn click_cursor_blink_toggles() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    let initial = state.cursor_blinking;

    state.handle_click(WidgetId::TerminalSettingsCursorBlink);
    assert_eq!(state.cursor_blinking, !initial);
    assert_eq!(state.focused_control, TerminalSettingsFocus::CursorBlink);

    state.handle_click(WidgetId::TerminalSettingsCursorBlink);
    assert_eq!(state.cursor_blinking, initial);
}

#[test]
fn click_color_scheme_sets_scheme() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    assert_eq!(state.selected_scheme_id, "noriba-dark");

    // Index 1 is noriba-light per BUILTIN_SCHEMES.
    state.handle_click(WidgetId::TerminalSettingsColorSchemeItem(1));
    assert_eq!(state.selected_scheme_id, "noriba-light");
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::ColorSchemeList
    );
    assert_eq!(state.scheme_list_selected_row, 1);
}

#[test]
fn click_wsl_drop_toggles_wsl_translation() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    assert!(!state.wsl_translate_paths);

    state.handle_click(WidgetId::TerminalSettingsWslDrop);
    assert!(state.wsl_translate_paths);
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::WslTranslatePaths
    );

    state.handle_click(WidgetId::TerminalSettingsWslDrop);
    assert!(!state.wsl_translate_paths);
}

#[test]
fn click_unrelated_widget_is_ignored() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    let snapshot = (
        state.selected_font.clone(),
        state.font_size,
        state.cursor_style,
        state.cursor_blinking,
        state.selected_scheme_id.clone(),
        state.wsl_translate_paths,
        state.focused_control,
    );

    // Save/Cancel go through the ModalPrimary/ModalCancel path in App::dispatch,
    // not through TerminalSettingsState::handle_click; feeding them here must
    // leave state untouched.
    state.handle_click(WidgetId::TerminalSettingsSave);
    state.handle_click(WidgetId::TerminalSettingsCancel);
    state.handle_click(WidgetId::MainTerminal);

    assert_eq!(
        (
            state.selected_font.clone(),
            state.font_size,
            state.cursor_style,
            state.cursor_blinking,
            state.selected_scheme_id.clone(),
            state.wsl_translate_paths,
            state.focused_control,
        ),
        snapshot
    );
}

#[test]
fn scroll_font_list_scrolls_viewport_without_changing_selection() {
    let mut current = TerminalSettings::default();
    current.font.family = "Cascadia Code".into();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());

    assert_eq!(state.font_list_selected_row, 0);
    assert_eq!(state.font_list_scroll_top, 0);
    assert_eq!(state.selected_font, "Cascadia Code");

    // Scroll down 1 row.
    state.scroll_font_list(1);
    assert_eq!(state.font_list_scroll_top, 1);
    assert_eq!(state.font_list_selected_row, 0);
    assert_eq!(state.selected_font, "Cascadia Code");

    // Scroll down to the maximum scroll top (10 items - 4 visible = 6).
    state.scroll_font_list(5);
    assert_eq!(state.font_list_scroll_top, 6);

    // Scrolling past max clamps at max.
    state.scroll_font_list(2);
    assert_eq!(state.font_list_scroll_top, 6);

    // Scroll up by 2.
    state.scroll_font_list(-2);
    assert_eq!(state.font_list_scroll_top, 4);

    // Scrolling past top clamps at 0.
    state.scroll_font_list(-10);
    assert_eq!(state.font_list_scroll_top, 0);
    assert_eq!(state.font_list_selected_row, 0);
}

#[test]
fn font_scrollbar_drag_updates_scroll_top() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());

    // Simulated track geometry: y=100, height=84.
    state.scroll_track_rect = Rect::new(300.0, 100.0, 4.0, 84.0);

    assert_eq!(state.font_list_scroll_top, 0);
    assert!(!state.is_scrollbar_dragging());

    // Click at y = 100.0 (top of thumb).
    state.start_scrollbar_drag(100.0);
    assert!(state.is_scrollbar_dragging());

    // Drag to bottom of usable track: track_h = 84, thumb_h = 33.6, usable = 50.4.
    // When y = 100.0 + 50.4 = 150.4, scroll_top should reach max (6).
    state.drag_scrollbar_to(150.4);
    assert_eq!(state.font_list_scroll_top, 6);

    // Drag past bottom clamps at max.
    state.drag_scrollbar_to(200.0);
    assert_eq!(state.font_list_scroll_top, 6);

    // Drag back to top.
    state.drag_scrollbar_to(100.0);
    assert_eq!(state.font_list_scroll_top, 0);

    // Drag past top clamps at 0.
    state.drag_scrollbar_to(50.0);
    assert_eq!(state.font_list_scroll_top, 0);

    // End drag resets dragging flag.
    state.end_scrollbar_drag();
    assert!(!state.is_scrollbar_dragging());
}

#[test]
fn font_scrollbar_drag_on_track_jumps_and_drags() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());

    // Simulated track geometry: y=100, height=84.
    state.scroll_track_rect = Rect::new(300.0, 100.0, 4.0, 84.0);

    // Initial thumb is at 100.0..133.6. Click below thumb at y = 140.0.
    state.start_scrollbar_drag(140.0);
    assert!(state.is_scrollbar_dragging());
    // Clicking below thumb jumps center of thumb to click position.
    assert!(state.font_list_scroll_top > 0);

    state.end_scrollbar_drag();
    assert!(!state.is_scrollbar_dragging());
}

#[test]
fn scheme_list_keyboard_navigation() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    assert_eq!(state.selected_scheme_id, "noriba-dark");
    assert_eq!(state.scheme_list_selected_row, 0);

    // Focus color scheme list
    state.focused_control = TerminalSettingsFocus::ColorSchemeList;

    // VK_DOWN moves to next scheme (1: noriba-light)
    state.handle_key(VK_DOWN, KeyMods::default(), None);
    assert_eq!(state.scheme_list_selected_row, 1);
    assert_eq!(state.selected_scheme_id, "noriba-light");

    // Move down past visible row 3 to check scroll_top follow
    state.handle_key(VK_DOWN, KeyMods::default(), None); // row 2: campbell
    state.handle_key(VK_DOWN, KeyMods::default(), None); // row 3: campbell-powershell
    assert_eq!(state.scheme_list_scroll_top, 0);
    state.handle_key(VK_DOWN, KeyMods::default(), None); // row 4: one-half-dark
    assert_eq!(state.scheme_list_selected_row, 4);
    assert_eq!(state.scheme_list_scroll_top, 1);

    // VK_UP moves back to previous scheme
    state.handle_key(VK_UP, KeyMods::default(), None); // row 3
    assert_eq!(state.scheme_list_selected_row, 3);
    assert_eq!(state.selected_scheme_id, "campbell-powershell");
}

#[test]
fn mouse_wheel_scrolls_scheme_list() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    assert_eq!(state.scheme_list_scroll_top, 0);

    // Scroll down 1 row.
    state.scroll_scheme_list(1);
    assert_eq!(state.scheme_list_scroll_top, 1);
    assert_eq!(state.scheme_list_selected_row, 0);
    assert_eq!(state.selected_scheme_id, "noriba-dark");

    // 27 schemes - 4 visible = 23 max scroll.
    state.scroll_scheme_list(20);
    assert_eq!(state.scheme_list_scroll_top, 21);

    // Scroll up by 2.
    state.scroll_scheme_list(-2);
    assert_eq!(state.scheme_list_scroll_top, 19);

    // Scrolling past bottom clamps at 23.
    state.scroll_scheme_list(10);
    assert_eq!(state.scheme_list_scroll_top, 23);

    // Scrolling past top clamps at 0.
    state.scroll_scheme_list(-30);
    assert_eq!(state.scheme_list_scroll_top, 0);
}

#[test]
fn scheme_scrollbar_drag_updates_scroll_top() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());

    state.scheme_scroll_track_rect = Rect::new(300.0, 200.0, 4.0, 84.0);

    assert_eq!(state.scheme_list_scroll_top, 0);
    assert!(!state.is_scheme_scrollbar_dragging());

    // Click at y = 200.0 (top of thumb).
    state.start_scheme_scrollbar_drag(200.0);
    assert!(state.is_scheme_scrollbar_dragging());

    // Drag to bottom of usable track
    state.drag_scheme_scrollbar_to(270.0);
    assert_eq!(state.scheme_list_scroll_top, 23);

    // Drag back to top.
    state.drag_scheme_scrollbar_to(200.0);
    assert_eq!(state.scheme_list_scroll_top, 0);

    state.end_scheme_scrollbar_drag();
    assert!(!state.is_scheme_scrollbar_dragging());
}

#[test]
fn scheme_scrollbar_drag_on_track_jumps_and_drags() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());

    state.scheme_scroll_track_rect = Rect::new(300.0, 200.0, 4.0, 84.0);

    state.start_scheme_scrollbar_drag(240.0);
    assert!(state.is_scheme_scrollbar_dragging());
    assert!(state.scheme_list_scroll_top > 0);

    state.end_scheme_scrollbar_drag();
    assert!(!state.is_scheme_scrollbar_dragging());
}

#[test]
fn click_bell_mode_cycles_bell_mode() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    assert_eq!(state.bell_mode, BellStyle::All);

    state.handle_click(WidgetId::TerminalSettingsBellMode);
    assert_eq!(state.bell_mode, BellStyle::Audible);
    assert_eq!(state.focused_control, TerminalSettingsFocus::BellMode);

    state.handle_click(WidgetId::TerminalSettingsBellMode);
    assert_eq!(state.bell_mode, BellStyle::Visual);
    assert_eq!(state.focused_control, TerminalSettingsFocus::BellMode);

    state.handle_click(WidgetId::TerminalSettingsBellMode);
    assert_eq!(state.bell_mode, BellStyle::Off);
    assert_eq!(state.focused_control, TerminalSettingsFocus::BellMode);

    state.handle_click(WidgetId::TerminalSettingsBellMode);
    assert_eq!(state.bell_mode, BellStyle::All);
    assert_eq!(state.focused_control, TerminalSettingsFocus::BellMode);
}

#[test]
fn bell_mode_arrow_keys_cycle_mode() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    state.focused_control = TerminalSettingsFocus::BellMode;
    assert_eq!(state.bell_mode, BellStyle::All);

    // Right arrow cycles forward: All -> Audible -> Visual -> Off -> All
    state.handle_key(VK_RIGHT, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::Audible);

    state.handle_key(VK_RIGHT, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::Visual);

    state.handle_key(VK_RIGHT, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::Off);

    state.handle_key(VK_RIGHT, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::All);

    // Left arrow cycles backward: All -> Off -> Visual -> Audible -> All
    state.handle_key(VK_LEFT, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::Off);

    state.handle_key(VK_LEFT, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::Visual);

    state.handle_key(VK_LEFT, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::Audible);

    state.handle_key(VK_LEFT, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::All);
}

#[test]
fn bell_mode_digit_keys_directly_select_mode() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    state.focused_control = TerminalSettingsFocus::BellMode;
    assert_eq!(state.bell_mode, BellStyle::All);

    state.handle_key(VK_4, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::Off);

    state.handle_key(VK_2, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::Audible);

    state.handle_key(VK_3, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::Visual);

    state.handle_key(VK_1, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::All);
}

#[test]
fn bell_mode_space_and_enter_cycle_mode() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    state.focused_control = TerminalSettingsFocus::BellMode;
    assert_eq!(state.bell_mode, BellStyle::All);

    state.handle_key(VK_SPACE, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::Audible);

    state.handle_key(VK_RETURN, KeyMods::default(), None);
    assert_eq!(state.bell_mode, BellStyle::Visual);
}

#[test]
fn saving_commits_bell_mode() {
    let current = TerminalSettings {
        bell: BellStyle::Visual,
        ..Default::default()
    };
    let mut modal = Modal::terminal_settings(&current, false, sample_fonts());

    if let ModalForm::TerminalSettings(state) = &mut modal.form {
        assert_eq!(state.bell_mode, BellStyle::Visual);
        state.handle_click(WidgetId::TerminalSettingsBellMode);
        assert_eq!(state.bell_mode, BellStyle::Off);
        state.focused_control = TerminalSettingsFocus::Save;
    }

    let action = handle_modal_key(&mut modal, VK_RETURN, KeyMods::default(), None);
    match action {
        ModalKeyAction::TerminalSettingsConfirm(settings, _wsl) => {
            assert_eq!(settings.bell, BellStyle::Off);
        }
        other => panic!("expected TerminalSettingsConfirm, got {other:?}"),
    }
}

fn option_panel_state(setting: OptionAsMeta) -> TerminalSettingsState {
    TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts())
        .with_option_as_meta_panel(setting)
}

#[test]
fn bottom_left_panel_follows_the_build_target() {
    let expected = if cfg!(target_os = "macos") {
        BottomLeftPanel::OptionAsMeta
    } else {
        BottomLeftPanel::WslTranslatePaths
    };
    assert_eq!(BottomLeftPanel::current(), expected);
}

#[test]
fn option_panel_takes_the_wsl_slot_in_tab_order() {
    let mut state = option_panel_state(OptionAsMeta::Left);
    assert_eq!(
        state.bottom_left_focus(),
        TerminalSettingsFocus::OptionAsMeta
    );
    let order = state.focus_order();
    assert!(order.contains(&TerminalSettingsFocus::OptionAsMeta));
    assert!(!order.contains(&TerminalSettingsFocus::WslTranslatePaths));
    state.focused_control = TerminalSettingsFocus::ColorSchemeList;
    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::OptionAsMeta);
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsOptionAsMeta
    );
    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::CopyOnSelect);
    state.focus_prev();
    assert_eq!(state.focused_control, TerminalSettingsFocus::OptionAsMeta);
    state.focus_prev();
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::ColorSchemeList
    );
}

#[test]
fn click_option_as_meta_cycles_off_left_both() {
    let mut state = option_panel_state(OptionAsMeta::Left);
    state.handle_click(WidgetId::TerminalSettingsOptionAsMeta);
    assert_eq!(state.option_as_meta, OptionAsMeta::Both);
    assert_eq!(state.focused_control, TerminalSettingsFocus::OptionAsMeta);
    state.handle_click(WidgetId::TerminalSettingsOptionAsMeta);
    assert_eq!(state.option_as_meta, OptionAsMeta::Off);
    state.handle_click(WidgetId::TerminalSettingsOptionAsMeta);
    assert_eq!(state.option_as_meta, OptionAsMeta::Left);
}

#[test]
fn option_as_meta_keys_work_like_the_bell_selector() {
    let mut state = option_panel_state(OptionAsMeta::Left);
    state.focused_control = TerminalSettingsFocus::OptionAsMeta;
    state.handle_key(VK_RIGHT, KeyMods::default(), None);
    assert_eq!(state.option_as_meta, OptionAsMeta::Both);
    state.handle_key(VK_LEFT, KeyMods::default(), None);
    assert_eq!(state.option_as_meta, OptionAsMeta::Left);
    state.handle_key(VK_LEFT, KeyMods::default(), None);
    assert_eq!(state.option_as_meta, OptionAsMeta::Off);
    state.handle_key(VK_3, KeyMods::default(), None);
    assert_eq!(state.option_as_meta, OptionAsMeta::Both);
    state.handle_key(VK_2, KeyMods::default(), None);
    assert_eq!(state.option_as_meta, OptionAsMeta::Left);
    state.handle_key(VK_1, KeyMods::default(), None);
    assert_eq!(state.option_as_meta, OptionAsMeta::Off);
    state.handle_key(VK_SPACE, KeyMods::default(), None);
    assert_eq!(state.option_as_meta, OptionAsMeta::Left);
    state.handle_key(VK_RETURN, KeyMods::default(), None);
    assert_eq!(state.option_as_meta, OptionAsMeta::Both);
}

#[test]
fn only_the_option_panel_commits_option_as_meta() {
    let wsl = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts());
    assert_eq!(wsl.option_as_meta_to_commit(), None);
    assert_eq!(
        option_panel_state(OptionAsMeta::Off).option_as_meta_to_commit(),
        Some(OptionAsMeta::Off)
    );
}

const VIEWPORT: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 1280.0,
    height: 800.0,
};

#[test]
fn clipboard_row_sits_below_the_bottom_row_and_above_the_footer() {
    let current = TerminalSettings::default();
    let mut modal = Modal::terminal_settings(&current, false, sample_fonts());
    let ModalFormView::TerminalSettings(view) = modal.build_form_view(&[], VIEWPORT) else {
        panic!("TerminalSettings view expected");
    };
    let (copy_rect, copy_label, copy_on, _, copy_id) = &view.copy_on_select;
    let (paste_rect, paste_label, paste_on, _, paste_id) = &view.right_click_paste;
    assert_eq!(copy_label, "Copy on Select: Enabled");
    assert_eq!(paste_label, "Right-Click Paste: Enabled");
    assert!(*copy_on && *paste_on);
    assert_eq!(copy_id, &WidgetId::TerminalSettingsCopyOnSelect);
    assert_eq!(paste_id, &WidgetId::TerminalSettingsRightClickPaste);
    // The bottom-left column and the one 250 DIP right of it, 60 DIP below
    // the bottom-left row (v0.5.3: Bell moved to the Notifications tab).
    assert_eq!(copy_rect.x, view.bottom_left.0.x);
    assert_eq!(paste_rect.x, view.bottom_left.0.x + 250.0);
    assert_eq!(copy_rect.y, view.bottom_left.0.y + 60.0);
    assert_eq!((copy_rect.width, copy_rect.height), (230.0, 28.0));
    assert_eq!(paste_rect.y, copy_rect.y);
    // Clear of the footer buttons.
    assert!(copy_rect.bottom() < view.save_button.rect.y);
}

#[test]
fn terminal_settings_modal_is_660_tall_in_a_roomy_viewport() {
    let current = TerminalSettings::default();
    let mut modal = Modal::terminal_settings(&current, false, sample_fonts());
    let frame = modal.frame_rect(VIEWPORT);
    assert_eq!((frame.width, frame.height), (540.0, 660.0));
    // The size is fixed: switching tabs does not change it.
    for tab in SettingsTab::ALL {
        if let ModalForm::TerminalSettings(state) = &mut modal.form {
            state.set_tab(tab);
        }
        assert_eq!(modal.frame_rect(VIEWPORT), frame, "{tab:?}");
    }
}

#[test]
fn clipboard_labels_follow_the_toggles_and_focus() {
    let current = TerminalSettings::default();
    let mut modal = Modal::terminal_settings(&current, false, sample_fonts()).with_clipboard(
        ClipboardSettings {
            copy_on_select: false,
            right_click_paste: true,
        },
    );
    if let ModalForm::TerminalSettings(state) = &mut modal.form {
        state.focused_control = TerminalSettingsFocus::RightClickPaste;
    }
    let ModalFormView::TerminalSettings(view) = modal.build_form_view(&[], VIEWPORT) else {
        panic!("TerminalSettings view expected");
    };
    assert_eq!(view.copy_on_select.1, "Copy on Select: Disabled");
    assert!(!view.copy_on_select.2);
    assert!(!view.copy_on_select.3);
    assert!(view.right_click_paste.3, "focused toggle");
}

#[test]
fn view_shows_the_selected_bottom_left_panel() {
    let current = TerminalSettings::default();
    let mut mac = Modal::terminal_settings_for(
        &current,
        false,
        OptionAsMeta::Left,
        BottomLeftPanel::OptionAsMeta,
        sample_fonts(),
    );
    let ModalFormView::TerminalSettings(view) = mac.build_form_view(&[], VIEWPORT) else {
        panic!("TerminalSettings view expected");
    };
    assert_eq!(view.bottom_left_heading, "Keyboard");
    assert_eq!(view.bottom_left.1, "Option as Meta: Left");
    assert_eq!(view.bottom_left.4, WidgetId::TerminalSettingsOptionAsMeta);
    let bell_rect = view.bell_mode.0;

    let mut win = Modal::terminal_settings(&current, false, sample_fonts());
    let ModalFormView::TerminalSettings(view) = win.build_form_view(&[], VIEWPORT) else {
        panic!("TerminalSettings view expected");
    };
    assert_eq!(view.bottom_left_heading, "Drag & Drop");
    assert_eq!(view.bottom_left.1, "WSL Path Translation: Disabled");
    assert_eq!(view.bottom_left.4, WidgetId::TerminalSettingsWslDrop);
    // the bottom row geometry is the same on both panels
    assert_eq!(view.bell_mode.0, bell_rect);
}

#[test]
fn clipboard_toggles_start_enabled_and_follow_with_clipboard() {
    let current = TerminalSettings::default();
    let state = TerminalSettingsState::new(&current, false, sample_fonts());
    assert!(state.copy_on_select);
    assert!(state.right_click_paste);

    let off = ClipboardSettings {
        copy_on_select: false,
        right_click_paste: true,
    };
    let modal = Modal::terminal_settings(&current, false, sample_fonts()).with_clipboard(off);
    let ModalForm::TerminalSettings(state) = &modal.form else {
        panic!("terminal settings modal");
    };
    assert_eq!(state.clipboard_to_commit(), off);
}

#[test]
fn tab_order_visits_the_clipboard_toggles_after_the_bottom_left_panel() {
    // v0.5.3: Bell moved to the Notifications tab, so the Clipboard toggles
    // follow the bottom-left panel and lead to Cancel.
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    state.focused_control = TerminalSettingsFocus::WslTranslatePaths;
    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::CopyOnSelect);
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsCopyOnSelect
    );
    state.focus_next();
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::RightClickPaste
    );
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsRightClickPaste
    );
    state.focus_next();
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::ClearBrowserData
    );
    assert_eq!(
        state.focused_widget_id(),
        WidgetId::TerminalSettingsClearBrowserData
    );
    state.focus_next();
    assert_eq!(state.focused_control, TerminalSettingsFocus::Cancel);

    state.focus_prev();
    state.focus_prev();
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::RightClickPaste
    );
    state.focus_prev();
    assert_eq!(state.focused_control, TerminalSettingsFocus::CopyOnSelect);
    state.focus_prev();
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::WslTranslatePaths
    );
}

#[test]
fn clicking_a_clipboard_toggle_flips_it_and_focuses_it() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    state.handle_click(WidgetId::TerminalSettingsCopyOnSelect);
    assert!(!state.copy_on_select);
    assert_eq!(state.focused_control, TerminalSettingsFocus::CopyOnSelect);
    state.handle_click(WidgetId::TerminalSettingsRightClickPaste);
    assert!(!state.right_click_paste);
    assert_eq!(
        state.focused_control,
        TerminalSettingsFocus::RightClickPaste
    );
    state.handle_click(WidgetId::TerminalSettingsCopyOnSelect);
    assert!(state.copy_on_select);
}

#[test]
fn space_and_enter_flip_the_focused_clipboard_toggle() {
    let current = TerminalSettings::default();
    let mut state = TerminalSettingsState::new(&current, false, sample_fonts());
    state.focused_control = TerminalSettingsFocus::CopyOnSelect;
    assert!(matches!(
        state.handle_key(VK_SPACE, KeyMods::default(), Some(' ')),
        ModalKeyAction::Ignore
    ));
    assert!(!state.copy_on_select);
    state.focused_control = TerminalSettingsFocus::RightClickPaste;
    assert!(matches!(
        state.handle_key(VK_RETURN, KeyMods::default(), None),
        ModalKeyAction::Ignore
    ));
    assert!(!state.right_click_paste);
}

#[test]
fn every_control_fits_inside_the_frame_in_a_700_dip_window() {
    // v0.4.15 W-18 (height 580 -> 660 in v0.5.2, 600 with the v0.5.3 tabs):
    // in a ~700 DIP tall window the modal keeps its 600 DIP height, so every
    // control of each tab (the Terminal tab's Clipboard row; the
    // Notifications tab's Bell and OS rows and the hint) and Save / Cancel
    // must be on screen and must not overlap each other. (Rows overlapping
    // the footer in a window too short for the 600 DIP modal is a known gap
    // tracked in roadmap §5.3 and deliberately not asserted.)
    let viewport = Rect {
        x: 0.0,
        y: 0.0,
        width: 1280.0,
        height: 700.0,
    };
    let current = TerminalSettings::default();
    let mut modal = Modal::terminal_settings(&current, false, sample_fonts())
        .with_os_notify(&NotificationSettings::default(), Some("hint"));
    let frame = modal.frame_rect(viewport);
    assert_eq!((frame.width, frame.height), (540.0, 660.0));
    assert!(Rect::contains_rect(&viewport, &frame), "frame on screen");

    let check = |rows: &[(&str, Rect)]| {
        for (name, rect) in rows {
            assert!(
                frame.contains_rect(rect),
                "{name} {rect:?} lies outside the frame {frame:?}"
            );
        }
        for (i, (name_a, a)) in rows.iter().enumerate() {
            for (name_b, b) in &rows[i + 1..] {
                let overlap =
                    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom();
                assert!(!overlap, "{name_a} {a:?} overlaps {name_b} {b:?}");
            }
        }
    };

    let ModalFormView::TerminalSettings(view) = modal.build_form_view(&[], viewport) else {
        panic!("TerminalSettings view expected");
    };
    let tabs: Vec<(&str, Rect)> = view.tabs.iter().map(|t| (t.1, t.0)).collect();
    let mut terminal = tabs.clone();
    terminal.extend([
        ("font_filter", view.font_filter.rect),
        ("cursor_blink", view.cursor_blink.0),
        ("scheme_list", view.scheme_list_rect),
        ("scheme_preview", view.scheme_preview_box_rect),
        ("bottom_left", view.bottom_left.0),
        ("copy_on_select", view.copy_on_select.0),
        ("right_click_paste", view.right_click_paste.0),
        ("clear_browser_data", view.clear_browser_data.0),
        ("cancel", view.cancel_button.rect),
        ("save", view.save_button.rect),
    ]);
    check(&terminal);

    if let ModalForm::TerminalSettings(state) = &mut modal.form {
        state.set_tab(SettingsTab::Notifications);
    }
    let ModalFormView::TerminalSettings(view) = modal.build_form_view(&[], viewport) else {
        panic!("TerminalSettings view expected");
    };
    let mut notifications = tabs;
    notifications.extend([
        ("bell_mode", view.bell_mode.0),
        ("os_notifications", view.os_notifications.0),
        ("hide_message", view.hide_message.0),
        ("os_notify_hint", view.os_notify_hint.as_ref().unwrap().0),
        ("cancel", view.cancel_button.rect),
        ("save", view.save_button.rect),
    ]);
    check(&notifications);
}

#[test]
fn os_notification_buttons_toggle_and_hide_message_follows_the_master() {
    let mut s = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts());
    s.os_notifications = true;
    s.hide_message = false;
    s.handle_click(WidgetId::TerminalSettingsHideMessage);
    assert!(s.hide_message);
    s.handle_click(WidgetId::TerminalSettingsOsNotifications);
    assert!(!s.os_notifications);
    s.handle_click(WidgetId::TerminalSettingsHideMessage);
    assert!(
        s.hide_message,
        "Hide Message cannot change while OS Notifications is off"
    );
    assert_eq!(s.os_notify_to_commit(), (false, true));
}

#[test]
fn focus_order_visits_the_os_notification_buttons_and_skips_a_disabled_hide_message() {
    let mut s = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts());
    s.os_notifications = true;
    s.set_tab(SettingsTab::Notifications);
    s.focused_control = TerminalSettingsFocus::BellMode;
    s.focus_next();
    assert_eq!(s.focused_control, TerminalSettingsFocus::OsNotifications);
    s.focus_next();
    assert_eq!(s.focused_control, TerminalSettingsFocus::HideMessage);
    s.focus_next();
    assert_eq!(s.focused_control, TerminalSettingsFocus::Cancel);
    s.os_notifications = false;
    s.focus_prev();
    assert_eq!(s.focused_control, TerminalSettingsFocus::OsNotifications);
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
