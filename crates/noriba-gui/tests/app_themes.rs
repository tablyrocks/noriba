//! v0.5.3: app themes through App with a recording test window (spec §6).
//! Runs on both OSes.

use noriba_gui::app::App;

#[test]
fn a_test_window_records_dark_chrome_requests() {
    let app = App::new_test_app().expect("test app");
    let _ = app.window().test_dark_chrome_requests(); // drain boot-time calls
    app.window().set_dark_chrome(true);
    app.window().set_dark_chrome(false);
    assert_eq!(app.window().test_dark_chrome_requests(), vec![true, false]);
    assert!(
        app.window().test_dark_chrome_requests().is_empty(),
        "drained"
    );
}

use noriba_config::{AppTheme, ConcreteThemeMode, ThemeConcept, ThemeMode};
use noriba_gallery::tokens::Palette;
use noriba_gui::state::modal::ModalAnimation;
use noriba_gui::state::modal::terminal_settings::SettingsTab;

fn pick(app: &mut App, theme: AppTheme) {
    app.open_terminal_settings_modal();
    app.test_with_top_settings_state(|s| {
        s.set_tab(SettingsTab::Appearance);
        s.app_theme = theme;
    });
}

fn save(app: &mut App) {
    let (terminal, wsl) = app.test_top_settings_to_settings();
    app.confirm_terminal_settings(terminal, wsl);
}

/// Save / Cancel only start the closing animation; the modal leaves the
/// stack when it ends.
fn top_modal_is_closing(app: &App) -> bool {
    app.modal_stack()
        .last()
        .is_some_and(|m| matches!(m.animation, ModalAnimation::Closing { .. }))
}

#[test]
fn a_new_app_uses_sky_light() {
    let app = App::new_test_app().expect("test app");
    assert_eq!(
        app.test_palette(),
        Palette::for_concrete_theme(ThemeConcept::Sky, ConcreteThemeMode::Light)
    );
    assert_eq!(app.window().test_dark_chrome_requests(), vec![false]);
}

#[test]
fn saving_a_dark_theme_applies_it_everywhere() {
    let mut app = App::new_test_app().expect("test app");
    let bakes = app.test_shadow_bakes();
    let _ = app.window().test_dark_chrome_requests();
    let theme = AppTheme {
        concept: ThemeConcept::Meadow,
        mode: ThemeMode::Dark,
    };
    pick(&mut app, theme);
    save(&mut app);
    assert_eq!(app.test_palette(), Palette::for_theme(theme));
    assert_eq!(app.settings.appearance.app_theme(), theme);
    assert_eq!(app.test_shadow_bakes(), bakes + 1);
    assert_eq!(app.window().test_dark_chrome_requests(), vec![true]);
    assert!(top_modal_is_closing(&app), "Save closes the modal");
}

#[test]
fn saving_a_light_theme_after_a_dark_one_asks_for_a_light_title_bar() {
    let mut settings = noriba_config::settings::SettingsState::default();
    settings.appearance.mode = ThemeMode::Dark;
    let mut app = App::new_test_app_with_settings(settings).expect("test app");
    let _ = app.window().test_dark_chrome_requests();
    let theme = AppTheme {
        concept: ThemeConcept::Pro,
        mode: ThemeMode::Light,
    };
    pick(&mut app, theme);
    save(&mut app);
    assert_eq!(app.test_palette(), Palette::for_theme(theme));
    assert_eq!(app.window().test_dark_chrome_requests(), vec![false]);
}

fn assert_nothing_changed(app: &App, before: Palette) {
    assert_eq!(app.test_palette(), before);
    assert_eq!(app.settings.appearance.app_theme(), AppTheme::default());
    assert!(app.window().test_dark_chrome_requests().is_empty());
}

#[test]
fn cancel_after_picking_a_theme_changes_nothing() {
    let mut app = App::new_test_app().expect("test app");
    let before = app.test_palette();
    let bakes = app.test_shadow_bakes();
    let _ = app.window().test_dark_chrome_requests();
    pick(
        &mut app,
        AppTheme {
            concept: ThemeConcept::Pop,
            mode: ThemeMode::Dark,
        },
    );
    app.test_with_top_settings_state(|s| s.set_tab(SettingsTab::Terminal));
    app.close_top_modal_cancel();
    assert!(top_modal_is_closing(&app));
    assert_nothing_changed(&app, before);
    assert_eq!(app.test_shadow_bakes(), bakes);
}

#[test]
fn esc_after_picking_a_theme_changes_nothing() {
    use noriba_gui::app::{CursorShape, InputHost, InputRouter};
    use std::time::Duration;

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
    const VK_ESCAPE: u32 = 0x1B;

    let mut app = App::new_test_app().expect("test app");
    let before = app.test_palette();
    let _ = app.window().test_dark_chrome_requests();
    pick(
        &mut app,
        AppTheme {
            concept: ThemeConcept::Cute,
            mode: ThemeMode::Dark,
        },
    );
    app.test_with_top_settings_state(|s| s.set_tab(SettingsTab::Notifications));
    let mut router = InputRouter::new();
    router.route_key(&mut app, &mut QuietHost, VK_ESCAPE, 0, false, 1);
    assert!(top_modal_is_closing(&app), "Esc closes the modal");
    assert_nothing_changed(&app, before);
}

#[test]
fn saving_without_a_theme_change_does_not_reapply_the_theme() {
    let mut app = App::new_test_app().expect("test app");
    let before = app.test_palette();
    let bakes = app.test_shadow_bakes();
    let _ = app.window().test_dark_chrome_requests();
    app.open_terminal_settings_modal();
    // Only the font changes.
    let (mut terminal, wsl) = app.test_top_settings_to_settings();
    terminal.font.size += 1.0;
    let size = terminal.font.size;
    app.confirm_terminal_settings(terminal, wsl);
    assert_eq!(app.settings.terminal.font.size, size, "the font was saved");
    assert_eq!(app.test_palette(), before);
    assert_eq!(app.test_shadow_bakes(), bakes);
    assert!(app.window().test_dark_chrome_requests().is_empty());
}

#[test]
fn a_saved_theme_is_used_at_boot() {
    let mut settings = noriba_config::settings::SettingsState::default();
    settings.appearance.theme = ThemeConcept::Cute;
    settings.appearance.mode = ThemeMode::Dark;
    let app = App::new_test_app_with_settings(settings).expect("test app");
    let theme = AppTheme {
        concept: ThemeConcept::Cute,
        mode: ThemeMode::Dark,
    };
    assert_eq!(app.test_palette(), Palette::for_theme(theme));
    assert_eq!(app.window().test_dark_chrome_requests(), vec![true]);
}

/// The toast overlay keeps its last frame while its toasts are unchanged
/// (`app/overlay.rs`); a theme change must draw it again in the new palette.
#[cfg(target_os = "windows")]
#[test]
fn a_theme_change_redraws_the_toast_overlay() {
    let mut app = App::new_test_app().expect("test app");
    assert!(app.test_attach_overlay(), "overlay created");
    let tid = app.test_seed_active_terminal();
    app.test_push_completion_toast(tid);
    app.render().expect("frame 1");
    let drawn = app.test_overlay_present_count().expect("overlay");
    app.render().expect("frame 2");
    assert_eq!(
        app.test_overlay_present_count(),
        Some(drawn),
        "unchanged toasts are not drawn again"
    );
    app.apply_theme_for_test(AppTheme {
        concept: ThemeConcept::Ocean,
        mode: ThemeMode::Dark,
    });
    app.render().expect("frame 3");
    assert_eq!(app.test_overlay_present_count(), Some(drawn + 1));
}
