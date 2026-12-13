//! v0.5.3: the Settings modal's tabs (Terminal / Appearance / Notifications / Web Browser / Network,
//! spec §4). OS-neutral: state-level key / click handling, the per-tab focus
//! order, the view, the drawn and hit-testable controls of each tab, and
//! Ctrl+Tab through the shared `InputRouter`.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use noriba_config::settings::TerminalSettings;
use noriba_config::{AppTheme, ThemeConcept, ThemeMode};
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
const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;
const VK_SPACE: u32 = 0x20;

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
        &Palette::for_theme(noriba_config::AppTheme::default()),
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
    let selected: Vec<bool> = view.tabs.iter().map(|t| t.2).collect();
    assert_eq!(selected, [true, false, false, false, false]);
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
    assert_eq!(SettingsTab::WebBrowser.label(), "Web Browser");
    assert_eq!(SettingsTab::Network.label(), "Network");
    assert_eq!(SettingsTab::Notifications.next(), SettingsTab::WebBrowser);
    assert_eq!(SettingsTab::WebBrowser.next(), SettingsTab::Network);
    assert_eq!(SettingsTab::Network.next(), SettingsTab::Terminal);
    assert_eq!(SettingsTab::Terminal.prev(), SettingsTab::Network);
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
    assert_eq!(s.tab, SettingsTab::WebBrowser);
    s.handle_key(VK_TAB, tab_mods(false), None);
    assert_eq!(s.tab, SettingsTab::Network);
    s.handle_key(VK_TAB, tab_mods(false), None);
    assert_eq!(s.tab, SettingsTab::Terminal, "wraps");
    s.handle_key(VK_TAB, tab_mods(true), None);
    assert_eq!(s.tab, SettingsTab::Network, "Ctrl+Shift+Tab goes back");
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
    assert_eq!(s.tab, SettingsTab::Network, "wraps");
    assert_eq!(s.focused_control, TerminalSettingsFocus::Tabs);
    assert!(
        matches!(
            s.handle_key(VK_RETURN, KeyMods::default(), None),
            ModalKeyAction::Ignore
        ),
        "Enter on the strip neither saves nor switches"
    );
    assert_eq!(s.tab, SettingsTab::Network);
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
    assert_eq!(
        s.focus_order(),
        vec![F::Tabs, F::ThemeMode, F::ThemeTiles, F::Cancel, F::Save]
    );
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
        // #375: five tabs sized to their labels, 6 DIP apart (the gallery mockup's strip).
        [
            (0.0, 84.0),
            (90.0, 96.0),
            (192.0, 108.0),
            (306.0, 100.0),
            (412.0, 84.0)
        ]
        .map(|(dx, w)| Rect::new(x0 + dx, frame.y + 44.0, w, 28.0))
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

    router.route_key(&mut app, &mut host, VK_TAB, MOD_CTRL, false, 1);
    router.on_char(&mut app, 0x09, 1);
    router.on_scalar(&mut app, '\t');
    let s = top_settings(&app);
    assert_eq!(s.tab, SettingsTab::Appearance);
    assert_eq!(s.focused_control, TerminalSettingsFocus::Tabs);
    assert_eq!(s.font_filter.text, "c", "no tab character typed");

    router.route_key(&mut app, &mut host, VK_TAB, MOD_CTRL | MOD_SHIFT, false, 1);
    assert_eq!(top_settings(&app).tab, SettingsTab::Terminal);

    // Even a tab character reaching the focused filter is not inserted.
    app.test_with_top_settings_state(|s| {
        s.handle_click(WidgetId::TerminalSettingsFontFilter);
    });
    router.on_char(&mut app, 0x09, 1);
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

fn appearance_state(theme: AppTheme) -> TerminalSettingsState {
    let mut modal = settings_modal().with_appearance(theme);
    let ModalForm::TerminalSettings(s) = std::mem::replace(
        &mut modal.form,
        ModalForm::ShellPicker {
            last_spawned: None,
            availability: Default::default(),
        },
    ) else {
        unreachable!()
    };
    let mut s = *s;
    s.set_tab(SettingsTab::Appearance);
    s
}

#[test]
fn appearance_tab_starts_from_the_applied_theme() {
    let theme = AppTheme {
        concept: ThemeConcept::Cool,
        mode: ThemeMode::Dark,
    };
    let s = appearance_state(theme);
    assert_eq!(s.app_theme, theme);
    assert_eq!(s.app_theme_to_commit(), theme);
}

#[test]
fn reopening_settings_shows_the_applied_theme_selected() {
    let mut app = App::new_test_app().expect("test app");
    let theme = AppTheme {
        concept: ThemeConcept::Pro,
        mode: ThemeMode::Dark,
    };
    app.settings.appearance.theme = theme.concept;
    app.settings.appearance.mode = theme.mode;
    app.open_terminal_settings_modal();
    assert_eq!(top_settings(&app).app_theme, theme, "not Sky Light");
    let mut modal = app.pop_modal().expect("modal");
    set_tab(&mut modal, SettingsTab::Appearance);
    let ModalFormView::TerminalSettings(view) =
        modal.build_form_view(&[], Rect::new(0.0, 0.0, 1280.0, 900.0))
    else {
        panic!("terminal settings view");
    };
    let selected: Vec<&str> = view
        .theme_tiles
        .iter()
        .filter(|t| t.selected)
        .map(|t| t.name)
        .collect();
    assert_eq!(selected, ["Pro"]);
    let modes: Vec<bool> = view.theme_modes.iter().map(|m| m.2).collect();
    assert_eq!(
        modes,
        [false, true, false],
        "Dark selected (Light, Dark, System)"
    );
}

#[test]
fn appearance_mode_buttons_three_way_cycle() {
    use TerminalSettingsFocus as F;
    let mut s = appearance_state(AppTheme {
        concept: ThemeConcept::Sky,
        mode: ThemeMode::Light,
    });
    s.focused_control = F::ThemeMode;

    // Right / Space / Enter: Light -> Dark -> System -> Light
    s.handle_key(VK_RIGHT, KeyMods::default(), None);
    assert_eq!(s.app_theme.mode, ThemeMode::Dark);
    s.handle_key(VK_RIGHT, KeyMods::default(), None);
    assert_eq!(s.app_theme.mode, ThemeMode::System);
    s.handle_key(VK_RIGHT, KeyMods::default(), None);
    assert_eq!(s.app_theme.mode, ThemeMode::Light);

    s.handle_key(VK_SPACE, KeyMods::default(), None);
    assert_eq!(s.app_theme.mode, ThemeMode::Dark);
    s.handle_key(VK_SPACE, KeyMods::default(), None);
    assert_eq!(s.app_theme.mode, ThemeMode::System);
    s.handle_key(VK_SPACE, KeyMods::default(), None);
    assert_eq!(s.app_theme.mode, ThemeMode::Light);

    // Left: System -> Dark -> Light -> System
    // From Light, Left goes to System:
    s.handle_key(VK_LEFT, KeyMods::default(), None);
    assert_eq!(s.app_theme.mode, ThemeMode::System);
    s.handle_key(VK_LEFT, KeyMods::default(), None);
    assert_eq!(s.app_theme.mode, ThemeMode::Dark);
    s.handle_key(VK_LEFT, KeyMods::default(), None);
    assert_eq!(s.app_theme.mode, ThemeMode::Light);

    // Click sets mode directly
    s.handle_click(WidgetId::TerminalSettingsThemeMode(ThemeMode::System));
    assert_eq!(s.app_theme.mode, ThemeMode::System);
    assert_eq!(s.focused_control, F::ThemeMode);
}

#[test]
fn appearance_preview_tiles_resolve_with_os_apps_use_dark() {
    let mut s = appearance_state(AppTheme {
        concept: ThemeConcept::Ocean,
        mode: ThemeMode::System,
    });
    s.os_apps_use_dark = false; // OS light
    let mut modal = settings_modal();
    if let ModalForm::TerminalSettings(state) = &mut modal.form {
        **state = s;
    }
    let ModalFormView::TerminalSettings(view) =
        modal.build_form_view(&[], Rect::new(0.0, 0.0, 1280.0, 900.0))
    else {
        panic!("terminal settings view");
    };
    assert_eq!(view.theme_modes.len(), 3);
    assert_eq!(view.theme_modes[2].1, "\u{1F4BB} System");
    assert!(view.theme_modes[2].2, "System mode is active");

    let light_ocean =
        Palette::for_concrete_theme(ThemeConcept::Ocean, noriba_config::ConcreteThemeMode::Light);
    assert_eq!(
        view.theme_tiles[1].strip,
        [
            light_ocean.canvas,
            light_ocean.primary,
            light_ocean.secondary,
            light_ocean.terminal_bg
        ],
        "System mode with os_apps_use_dark=false previews light palette"
    );

    // Now test with os_apps_use_dark = true
    if let ModalForm::TerminalSettings(state) = &mut modal.form {
        state.os_apps_use_dark = true;
    }
    let ModalFormView::TerminalSettings(view_dark) =
        modal.build_form_view(&[], Rect::new(0.0, 0.0, 1280.0, 900.0))
    else {
        panic!("terminal settings view");
    };
    let dark_ocean =
        Palette::for_concrete_theme(ThemeConcept::Ocean, noriba_config::ConcreteThemeMode::Dark);
    assert_eq!(
        view_dark.theme_tiles[1].strip,
        [
            dark_ocean.canvas,
            dark_ocean.primary,
            dark_ocean.secondary,
            dark_ocean.terminal_bg
        ],
        "System mode with os_apps_use_dark=true previews dark palette"
    );
}

#[test]
fn appearance_focus_order_and_mode_toggle() {
    use TerminalSettingsFocus as F;
    let mut s = appearance_state(AppTheme::default());
    assert_eq!(
        s.focus_order(),
        vec![F::Tabs, F::ThemeMode, F::ThemeTiles, F::Cancel, F::Save]
    );
    s.focused_control = F::ThemeMode;
    assert_eq!(s.app_theme.mode, ThemeMode::System);
    s.handle_key(VK_RIGHT, KeyMods::default(), None);
    assert_eq!(s.app_theme.mode, ThemeMode::Light);
    s.handle_key(VK_SPACE, KeyMods::default(), None);
    assert_eq!(s.app_theme.mode, ThemeMode::Dark);
    assert!(matches!(
        s.handle_key(VK_RETURN, KeyMods::default(), None),
        ModalKeyAction::Ignore
    ));
    assert_eq!(
        s.app_theme.mode,
        ThemeMode::System,
        "Enter toggles, never confirms"
    );
    s.handle_click(WidgetId::TerminalSettingsThemeMode(ThemeMode::Light));
    assert_eq!(s.app_theme.mode, ThemeMode::Light);
    assert_eq!(s.focused_control, F::ThemeMode);
}

#[test]
fn arrows_move_inside_the_4x2_tiles_without_wrapping() {
    use ThemeConcept as C;
    let mut s = appearance_state(AppTheme::default());
    s.focused_control = TerminalSettingsFocus::ThemeTiles;
    let key = |s: &mut TerminalSettingsState, vk| {
        s.handle_key(vk, KeyMods::default(), None);
    };
    key(&mut s, VK_LEFT);
    assert_eq!(s.app_theme.concept, C::Sky, "left edge");
    key(&mut s, VK_RIGHT);
    assert_eq!(s.app_theme.concept, C::Ocean);
    key(&mut s, VK_DOWN);
    assert_eq!(
        s.app_theme.concept,
        C::Cool,
        "Ocean (row 0, col 1) -> Cool (row 1, col 1)"
    );
    key(&mut s, VK_DOWN);
    assert_eq!(
        s.app_theme.concept,
        C::GreenCrt,
        "Cool (row 1, col 1) -> GreenCrt (row 2, col 1)"
    );
    key(&mut s, VK_DOWN);
    assert_eq!(s.app_theme.concept, C::GreenCrt, "bottom edge");
    key(&mut s, VK_UP);
    assert_eq!(s.app_theme.concept, C::Cool);
    key(&mut s, VK_RIGHT);
    key(&mut s, VK_RIGHT);
    key(&mut s, VK_RIGHT);
    assert_eq!(s.app_theme.concept, C::Pop, "right edge");
    key(&mut s, VK_UP);
    assert_eq!(s.app_theme.concept, C::Meadow);
    s.handle_click(WidgetId::TerminalSettingsThemeTile(C::Cute));
    assert_eq!(s.app_theme.concept, C::Cute);
    assert_eq!(s.focused_control, TerminalSettingsFocus::ThemeTiles);
}

#[test]
fn arrows_reach_partial_fourth_row_christmas_tile_without_overflow() {
    use ThemeConcept as C;
    let mut s = appearance_state(AppTheme {
        concept: C::EightBit,
        mode: ThemeMode::Light,
    });
    s.focused_control = TerminalSettingsFocus::ThemeTiles;
    let key = |s: &mut TerminalSettingsState, vk| {
        s.handle_key(vk, KeyMods::default(), None);
    };
    key(&mut s, VK_DOWN);
    assert_eq!(
        s.app_theme.concept,
        C::Christmas,
        "EightBit (2,0) -> Christmas (3,0)"
    );
    key(&mut s, VK_RIGHT);
    assert_eq!(s.app_theme.concept, C::Christmas, "no cell at (3,1)");
    key(&mut s, VK_DOWN);
    assert_eq!(s.app_theme.concept, C::Christmas, "bottom edge on row 3");
    key(&mut s, VK_UP);
    assert_eq!(
        s.app_theme.concept,
        C::EightBit,
        "Christmas (3,0) -> EightBit (2,0)"
    );
}

#[test]
fn tiles_show_each_concept_in_the_selected_mode() {
    let mut modal = settings_modal().with_appearance(AppTheme {
        concept: ThemeConcept::Meadow,
        mode: ThemeMode::Dark,
    });
    set_tab(&mut modal, SettingsTab::Appearance);
    let ModalFormView::TerminalSettings(view) =
        modal.build_form_view(&[], Rect::new(0.0, 0.0, 1280.0, 900.0))
    else {
        panic!("terminal settings view");
    };
    assert_eq!(view.theme_tiles.len(), 13);
    let names: Vec<&str> = view.theme_tiles.iter().map(|t| t.name).collect();
    assert_eq!(
        names,
        [
            "Sky",
            "Ocean",
            "Mountain",
            "Meadow",
            "Cute",
            "Cool",
            "Pro",
            "Pop",
            "8-Bit",
            "Green CRT",
            "Amber CRT",
            "Mono CRT",
            "Christmas"
        ]
    );
    let dark_ocean = Palette::for_theme(AppTheme {
        concept: ThemeConcept::Ocean,
        mode: ThemeMode::Dark,
    });
    assert_eq!(
        view.theme_tiles[1].strip,
        [
            dark_ocean.canvas,
            dark_ocean.primary,
            dark_ocean.secondary,
            dark_ocean.terminal_bg
        ]
    );
    let selected: Vec<bool> = view.theme_tiles.iter().map(|t| t.selected).collect();
    assert_eq!(selected.iter().filter(|s| **s).count(), 1);
    assert!(view.theme_tiles[3].selected, "Meadow");
    let r0 = view.theme_tiles[0].rect;
    let r4 = view.theme_tiles[4].rect;
    assert!(r4.y > r0.y && (r4.x - r0.x).abs() < 0.5, "4 per row");
}

#[test]
fn appearance_controls_take_clicks_only_on_their_tab() {
    let mut modal = settings_modal();
    set_tab(&mut modal, SettingsTab::Appearance);
    let (texts, hits) = draw_native(&mut modal);
    assert!(texts.iter().any(|t| t == "App Theme"));
    assert!(texts.iter().any(|t| t == "Cool"));
    for concept in ThemeConcept::ALL {
        assert!(
            hits.rect_of(&WidgetId::TerminalSettingsThemeTile(concept))
                .is_some(),
            "{concept:?} tile is hit-testable"
        );
    }
    for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::System] {
        assert!(
            hits.rect_of(&WidgetId::TerminalSettingsThemeMode(mode))
                .is_some()
        );
    }
    set_tab(&mut modal, SettingsTab::Notifications);
    let (_, hits) = draw_native(&mut modal);
    assert!(
        hits.rect_of(&WidgetId::TerminalSettingsThemeTile(ThemeConcept::Sky))
            .is_none()
    );
    assert!(
        hits.rect_of(&WidgetId::TerminalSettingsThemeMode(ThemeMode::Dark))
            .is_none()
    );
    assert!(
        hits.rect_of(&WidgetId::TerminalSettingsThemeMode(ThemeMode::System))
            .is_none()
    );
}

/// #169: the Web Browser tab draws and hit-tests its own controls only.
#[test]
fn the_web_browser_tab_draws_and_hit_tests_its_own_controls() {
    use noriba_config::OpenLinksIn;
    let has = |hits: &HitTestMap, id: WidgetId| hits.rect_of(&id).is_some();
    let choices = [OpenLinksIn::Noriba, OpenLinksIn::System];

    let mut modal = settings_modal();
    let (terminal_text, terminal) = draw_native(&mut modal);
    assert!(!has(&terminal, WidgetId::TerminalSettingsClearBrowserData));
    for c in choices {
        assert!(!has(&terminal, WidgetId::TerminalSettingsOpenLinksIn(c)));
    }
    assert!(!terminal_text.iter().any(|t| t == "Browser"));
    assert!(
        !terminal_text
            .iter()
            .any(|t| t.starts_with("Clear browser data"))
    );

    set_tab(&mut modal, SettingsTab::WebBrowser);
    let (text, hits) = draw_native(&mut modal);
    assert!(has(&hits, WidgetId::TerminalSettingsClearBrowserData));
    for c in choices {
        assert!(has(&hits, WidgetId::TerminalSettingsOpenLinksIn(c)));
    }
    assert!(!has(&hits, WidgetId::TerminalSettingsFontFilter));
    assert!(!has(&hits, WidgetId::TerminalSettingsCopyOnSelect));
    for expected in [
        "Open links in",
        "noriba's browser",
        "System browser",
        "Browser data",
        "Clear browser data...",
    ] {
        assert!(
            text.iter().any(|t| t == expected),
            "{expected:?} in {text:?}"
        );
    }
}
