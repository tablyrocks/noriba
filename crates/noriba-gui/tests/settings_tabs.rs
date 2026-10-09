//! v0.5.3: the Settings modal's tabs (Terminal / Appearance / Notifications,
//! spec §4). OS-neutral: state-level key / click handling, the per-tab focus
//! order, the view, the drawn and hit-testable controls of each tab, and
//! Ctrl+Tab through the shared `InputRouter`.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use noriba_config::settings::TerminalSettings;
use noriba_gallery::primitives::{KeyMods, Rect};
use noriba_gallery::tokens::Palette;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_gui::app::{App, CursorShape, InputHost, InputRouter};
use noriba_gui::hit_test::HitTestMap;
use noriba_gui::shortcut::ShortcutScheme;
use noriba_gui::state::modal::terminal_settings::{
    SettingsTab, TerminalSettingsFocus, TerminalSettingsState,
};
use noriba_gui::state::modal::{Modal, ModalForm, ModalKeyAction, handle_modal_key};
use noriba_gui::widget_id::WidgetId;
use noriba_gui::widget_tree::draw::draw_modal_window;
use noriba_gui::widget_tree::node::ModalFormView;
use noriba_gui::window::{MOD_CTRL, MOD_SHIFT};
use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};

const VK_RETURN: u32 = 0x0D;
const VK_TAB: u32 = 0x09;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;

fn sample_fonts() -> Arc<Vec<String>> {
    Arc::new(vec![
        "Cascadia Code".into(),
        "Cascadia Mono".into(),
        "Consolas".into(),
    ])
}

fn tab_mods(shift: bool) -> KeyMods {
    KeyMods {
        ctrl: true,
        shift,
        ..KeyMods::default()
    }
}

fn settings_modal() -> Modal {
    Modal::terminal_settings(&TerminalSettings::default(), false, sample_fonts())
}

/// Draw `modal` as its native window would; returns the drawn strings and
/// the hit map (the same `push_modal_hits` the inline modal uses).
fn draw_native(modal: &mut Modal) -> (Vec<String>, HitTestMap) {
    let size = modal.desired_size();
    let view = modal.build_form_view(&[], Rect::new(0.0, 0.0, size.0, size.1));
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("fake fonts");
    let mut canvas = RecordingCanvas::new(1.0);
    let mut hits = HitTestMap::new();
    draw_modal_window(
        &mut canvas,
        &fonts,
        &Palette::mint_and_sky_studio_light(),
        &view,
        size,
        &mut hits,
    );
    let texts = canvas
        .cmds
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    (texts, hits)
}

fn set_tab(modal: &mut Modal, tab: SettingsTab) {
    if let ModalForm::TerminalSettings(s) = &mut modal.form {
        s.set_tab(tab);
    }
}

#[test]
fn settings_opens_on_the_terminal_tab_titled_settings() {
    let mut modal = settings_modal();
    let viewport = Rect::new(0.0, 0.0, 1280.0, 900.0);
    assert_eq!(modal.desired_size(), (540.0, 600.0));
    let ModalFormView::TerminalSettings(view) = modal.build_form_view(&[], viewport) else {
        panic!("terminal settings view");
    };
    assert_eq!(view.title, "Settings");
    assert_eq!(view.tab, SettingsTab::Terminal);
    let labels: Vec<&str> = view.tabs.iter().map(|t| t.1).collect();
    assert_eq!(labels, ["Terminal", "Appearance", "Notifications"]);
    let selected: Vec<bool> = view.tabs.iter().map(|t| t.2).collect();
    assert_eq!(selected, [true, false, false]);
    assert!(
        view.tabs.iter().all(|t| !t.3),
        "the font filter has focus, not the strip"
    );
    let ids: Vec<WidgetId> = view.tabs.iter().map(|t| t.4.clone()).collect();
    assert_eq!(
        ids,
        SettingsTab::ALL.map(WidgetId::TerminalSettingsTab).to_vec()
    );
}

#[test]
fn tab_labels_and_wrapping_steps() {
    assert_eq!(SettingsTab::Terminal.label(), "Terminal");
    assert_eq!(SettingsTab::Appearance.label(), "Appearance");
    assert_eq!(SettingsTab::Notifications.label(), "Notifications");
    assert_eq!(SettingsTab::Notifications.next(), SettingsTab::Terminal);
    assert_eq!(SettingsTab::Terminal.prev(), SettingsTab::Notifications);
    assert_eq!(SettingsTab::Terminal.next(), SettingsTab::Appearance);
    assert_eq!(SettingsTab::Appearance.prev(), SettingsTab::Terminal);
}

#[test]
fn ctrl_tab_switches_tabs_even_from_the_font_filter() {
    let mut s = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts());
    assert_eq!(s.focused_control, TerminalSettingsFocus::FontFilter);
    assert!(matches!(
        s.handle_key(VK_TAB, tab_mods(false), None),
        ModalKeyAction::Ignore
    ));
    assert_eq!(s.tab, SettingsTab::Appearance);
    assert_eq!(s.focused_control, TerminalSettingsFocus::Tabs);
    assert!(
        !s.font_filter.focused,
        "the filter loses focus with its tab"
    );
    assert_eq!(
        s.focused_widget_id(),
        WidgetId::TerminalSettingsTab(SettingsTab::Appearance)
    );
    s.handle_key(VK_TAB, tab_mods(false), None);
    assert_eq!(s.tab, SettingsTab::Notifications);
    s.handle_key(VK_TAB, tab_mods(false), None);
    assert_eq!(s.tab, SettingsTab::Terminal, "wraps");
    s.handle_key(VK_TAB, tab_mods(true), None);
    assert_eq!(
        s.tab,
        SettingsTab::Notifications,
        "Ctrl+Shift+Tab goes back"
    );
    assert!(s.font_filter.text.is_empty(), "no tab character typed");
}

#[test]
fn arrows_on_the_tab_strip_switch_tabs() {
    let mut s = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts());
    s.focused_control = TerminalSettingsFocus::Tabs;
    s.handle_key(VK_RIGHT, KeyMods::default(), None);
    assert_eq!(s.tab, SettingsTab::Appearance);
    s.handle_key(VK_LEFT, KeyMods::default(), None);
    assert_eq!(s.tab, SettingsTab::Terminal);
    s.handle_key(VK_LEFT, KeyMods::default(), None);
    assert_eq!(s.tab, SettingsTab::Notifications, "wraps");
    assert_eq!(s.focused_control, TerminalSettingsFocus::Tabs);
    assert!(
        matches!(
            s.handle_key(VK_RETURN, KeyMods::default(), None),
            ModalKeyAction::Ignore
        ),
        "Enter on the strip neither saves nor switches"
    );
    assert_eq!(s.tab, SettingsTab::Notifications);
}

#[test]
fn arrows_off_the_tab_strip_keep_the_tab() {
    let mut s = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts());
    // The font filter's caret and the cursor-style group own Left / Right.
    s.handle_key(VK_RIGHT, KeyMods::default(), None);
    s.focused_control = TerminalSettingsFocus::CursorStyle(0);
    s.handle_key(VK_RIGHT, KeyMods::default(), None);
    assert_eq!(s.tab, SettingsTab::Terminal);
    assert_eq!(s.focused_control, TerminalSettingsFocus::CursorStyle(1));
}

#[test]
fn tab_order_stays_inside_each_tab() {
    use TerminalSettingsFocus as F;
    let mut s = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts());
    s.os_notifications = true;
    let terminal = vec![
        F::Tabs,
        F::FontFilter,
        F::FontList,
        F::FontSizeField,
        F::FontSizeMinus,
        F::FontSizePlus,
        F::CursorStyle(0),
        F::CursorBlink,
        F::ColorSchemeList,
        s.bottom_left_focus(),
        F::CopyOnSelect,
        F::RightClickPaste,
        F::Cancel,
        F::Save,
    ];
    assert_eq!(s.focus_order(), terminal);
    s.set_tab(SettingsTab::Appearance);
    assert_eq!(s.focus_order(), vec![F::Tabs, F::Cancel, F::Save]);
    s.set_tab(SettingsTab::Notifications);
    assert_eq!(
        s.focus_order(),
        vec![
            F::Tabs,
            F::BellMode,
            F::OsNotifications,
            F::HideMessage,
            F::Cancel,
            F::Save
        ]
    );
    s.os_notifications = false;
    assert_eq!(
        s.focus_order(),
        vec![F::Tabs, F::BellMode, F::OsNotifications, F::Cancel, F::Save],
        "a disabled Hide Message is skipped"
    );
    s.focused_control = F::Save;
    s.focus_next();
    assert_eq!(s.focused_control, F::Tabs, "Tab wraps within the tab");
    s.focus_prev();
    assert_eq!(s.focused_control, F::Save);
}

#[test]
fn tab_walks_every_stop_of_the_terminal_tab_and_back() {
    use TerminalSettingsFocus as F;
    let mut s = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts());
    let order = s.focus_order();
    // The modal opens on the font filter, the stop after the strip.
    for expected in order.iter().skip(2).chain(order.iter().take(2)) {
        s.focus_next();
        assert_eq!(s.focused_control, *expected);
    }
    assert_eq!(s.focused_control, F::FontFilter);
    assert!(s.font_filter.focused);
    // Back from the filter: the strip, then Save down to the filter again.
    for expected in order.iter().take(1).chain(order.iter().skip(1).rev()) {
        s.focus_prev();
        assert_eq!(s.focused_control, *expected);
    }
    assert_eq!(s.focused_control, F::FontFilter);
}

#[test]
fn edits_survive_switching_tabs() {
    let mut s = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts());
    s.handle_click(WidgetId::TerminalSettingsCopyOnSelect);
    let copy = s.copy_on_select;
    s.handle_click(WidgetId::TerminalSettingsTab(SettingsTab::Notifications));
    assert_eq!(s.tab, SettingsTab::Notifications);
    assert_eq!(s.focused_control, TerminalSettingsFocus::Tabs);
    s.handle_click(WidgetId::TerminalSettingsBellMode);
    let bell = s.bell_mode;
    assert_ne!(bell, TerminalSettings::default().bell);
    s.handle_click(WidgetId::TerminalSettingsTab(SettingsTab::Terminal));
    assert_eq!(s.copy_on_select, copy);
    assert_eq!(s.bell_mode, bell);
    assert_eq!(s.to_settings().0.bell, bell, "Save commits every tab");
    assert_eq!(s.clipboard_to_commit().copy_on_select, copy);
}

#[test]
fn only_the_current_tab_is_hit_testable() {
    let mut modal = settings_modal();
    let (_, terminal) = draw_native(&mut modal);
    let has = |hits: &HitTestMap, id: WidgetId| hits.rect_of(&id).is_some();
    assert!(has(&terminal, WidgetId::TerminalSettingsCopyOnSelect));
    assert!(has(&terminal, WidgetId::TerminalSettingsFontFilter));
    assert!(!has(&terminal, WidgetId::TerminalSettingsBellMode));
    assert!(!has(&terminal, WidgetId::TerminalSettingsOsNotifications));
    for tab in SettingsTab::ALL {
        assert!(has(&terminal, WidgetId::TerminalSettingsTab(tab)));
    }
    assert!(has(&terminal, WidgetId::TerminalSettingsSave));

    set_tab(&mut modal, SettingsTab::Notifications);
    let (_, notifications) = draw_native(&mut modal);
    assert!(has(&notifications, WidgetId::TerminalSettingsBellMode));
    assert!(has(
        &notifications,
        WidgetId::TerminalSettingsOsNotifications
    ));
    assert!(!has(&notifications, WidgetId::TerminalSettingsFontFilter));
    assert!(!has(&notifications, WidgetId::TerminalSettingsCopyOnSelect));
    assert!(!has(
        &notifications,
        WidgetId::TerminalSettingsColorSchemeList
    ));
    assert!(has(&notifications, WidgetId::TerminalSettingsCancel));

    set_tab(&mut modal, SettingsTab::Appearance);
    let (_, appearance) = draw_native(&mut modal);
    assert!(!has(&appearance, WidgetId::TerminalSettingsFontFilter));
    assert!(!has(&appearance, WidgetId::TerminalSettingsBellMode));
    assert!(has(
        &appearance,
        WidgetId::TerminalSettingsTab(SettingsTab::Appearance)
    ));
    assert!(has(&appearance, WidgetId::TerminalSettingsSave));
}

#[test]
fn only_the_current_tab_is_drawn() {
    let mut modal = settings_modal();
    let (terminal, _) = draw_native(&mut modal);
    let has = |texts: &[String], s: &str| texts.iter().any(|t| t == s);
    for label in [
        "Settings",
        "Terminal",
        "Appearance",
        "Notifications",
        "Font Family",
    ] {
        assert!(has(&terminal, label), "{label} drawn on the Terminal tab");
    }
    assert!(has(&terminal, "Clipboard"));
    assert!(!has(&terminal, "Bell Notification"));
    assert!(!terminal.iter().any(|t| t.starts_with("OS Notifications")));

    set_tab(&mut modal, SettingsTab::Notifications);
    let (notifications, _) = draw_native(&mut modal);
    assert!(has(&notifications, "Bell Notification"));
    assert!(
        notifications
            .iter()
            .any(|t| t.starts_with("OS Notifications"))
    );
    assert!(!has(&notifications, "Font Family"));
    assert!(!has(&notifications, "Clipboard"));
}

#[test]
fn the_notifications_tab_lays_out_bell_then_os_notifications() {
    let mut modal = settings_modal().with_os_notify(
        &noriba_config::settings::NotificationSettings::default(),
        Some("hint"),
    );
    set_tab(&mut modal, SettingsTab::Notifications);
    let viewport = Rect::new(0.0, 0.0, 1280.0, 900.0);
    let frame = modal.frame_rect(viewport);
    let ModalFormView::TerminalSettings(view) = modal.build_form_view(&[], viewport) else {
        panic!("terminal settings view");
    };
    let x0 = frame.x + 20.0;
    assert_eq!(
        view.bell_mode.0,
        Rect::new(x0, frame.y + 102.0, 230.0, 28.0)
    );
    assert_eq!(view.os_notifications.0.y, frame.y + 162.0);
    assert_eq!(view.os_notifications.0.x, x0);
    assert_eq!(view.hide_message.0.x, x0 + 250.0);
    assert_eq!(view.os_notify_hint.as_ref().unwrap().0.y, frame.y + 196.0);
    let tab_rects: Vec<Rect> = view.tabs.iter().map(|t| t.0).collect();
    assert_eq!(
        tab_rects,
        [0.0, 120.0, 240.0].map(|dx| Rect::new(x0 + dx, frame.y + 44.0, 112.0, 28.0))
    );
    assert!(view.tabs[2].2, "Notifications is selected");
    assert!(view.tabs[2].3, "and the strip has focus after set_tab");
}

#[test]
fn ctrl_tab_is_not_a_plain_focus_step() {
    let mut modal = settings_modal();
    assert!(matches!(
        handle_modal_key(&mut modal, VK_TAB, KeyMods::default(), None),
        ModalKeyAction::FocusNext
    ));
    assert!(matches!(
        handle_modal_key(&mut modal, VK_TAB, tab_mods(false), None),
        ModalKeyAction::Ignore
    ));
    let ModalForm::TerminalSettings(s) = &modal.form else {
        panic!("terminal settings");
    };
    assert_eq!(s.tab, SettingsTab::Appearance);
}

// ---- Ctrl+Tab through the shared InputRouter ---------------------------------

struct QuietHost;

impl InputHost for QuietHost {
    fn set_cursor(&mut self, _shape: CursorShape) {}
    fn double_click_interval(&self) -> Duration {
        Duration::from_secs(10)
    }
    fn double_click_slop(&self) -> (i32, i32) {
        (4, 4)
    }
    fn live_modifiers(&self) -> u32 {
        0
    }
    fn arm_sync_watchdog(&mut self) {}
    fn cancel_sync_watchdog(&mut self) {}
}

fn top_settings(app: &App) -> &TerminalSettingsState {
    match &app.modal_stack().last().expect("modal").form {
        ModalForm::TerminalSettings(s) => s,
        _ => panic!("Settings modal expected"),
    }
}

/// Ctrl+Tab with the font filter focused switches the tab and types nothing,
/// including the character a platform may deliver after the keydown:
/// Windows' `WM_CHAR` (`on_char`, 0x09) and the macOS unconsumed-key
/// fallback (`on_scalar`).
fn ctrl_tab_through_the_router(scheme: ShortcutScheme) {
    let mut app = App::new_test_app().expect("test app");
    let mut router = InputRouter::with_scheme(scheme);
    let mut host = QuietHost;
    app.push_modal(settings_modal());
    router.on_scalar(&mut app, 'c');
    assert_eq!(top_settings(&app).font_filter.text, "c");

    router.route_key(&mut app, &mut host, VK_TAB, MOD_CTRL, false);
    router.on_char(&mut app, 0x09);
    router.on_scalar(&mut app, '\t');
    let s = top_settings(&app);
    assert_eq!(s.tab, SettingsTab::Appearance);
    assert_eq!(s.focused_control, TerminalSettingsFocus::Tabs);
    assert_eq!(s.font_filter.text, "c", "no tab character typed");

    router.route_key(&mut app, &mut host, VK_TAB, MOD_CTRL | MOD_SHIFT, false);
    assert_eq!(top_settings(&app).tab, SettingsTab::Terminal);

    // Even a tab character reaching the focused filter is not inserted.
    app.test_with_top_settings_state(|s| {
        s.handle_click(WidgetId::TerminalSettingsFontFilter);
    });
    router.on_char(&mut app, 0x09);
    router.on_scalar(&mut app, '\t');
    let s = top_settings(&app);
    assert_eq!(s.font_filter.text, "c");
    assert_eq!(s.tab, SettingsTab::Terminal);
    assert_eq!(app.modal_stack().len(), 1, "the modal stays open");
}

#[test]
fn ctrl_tab_through_the_router_switches_tabs_and_types_nothing_windows_scheme() {
    ctrl_tab_through_the_router(ShortcutScheme::Windows);
}

#[test]
fn ctrl_tab_through_the_router_switches_tabs_and_types_nothing_mac_scheme() {
    ctrl_tab_through_the_router(ShortcutScheme::Mac);
}
