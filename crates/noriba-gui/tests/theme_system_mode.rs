//! Tests for OS Appearance Event Handling & Dynamic Theme Switching (Issue #50 Task 5).

use noriba_config::{ConcreteThemeMode, ThemeConcept, ThemeMode};
use noriba_gallery::tokens::Palette;
use noriba_gui::app::App;
use noriba_gui::platform::set_os_apps_use_dark_for_test;

#[test]
fn test_theme_system_mode_dynamic_switch() {
    // 1. Boot with ThemeMode::System (default) when OS is light
    set_os_apps_use_dark_for_test(Some(false));
    let mut app = App::new_test_app().expect("test app");
    assert_eq!(app.settings.appearance.mode, ThemeMode::System);
    assert!(!app.os_apps_use_dark());
    assert_eq!(
        app.test_palette(),
        Palette::for_concrete_theme(ThemeConcept::Sky, ConcreteThemeMode::Light)
    );
    let _ = app.window().test_dark_chrome_requests(); // drain boot requests

    // 2. OS switches to dark mode -> App should update to dark theme & dark chrome
    app.on_os_theme_changed(true);
    assert!(app.os_apps_use_dark());
    assert_eq!(
        app.test_palette(),
        Palette::for_concrete_theme(ThemeConcept::Sky, ConcreteThemeMode::Dark)
    );
    assert_eq!(app.window().test_dark_chrome_requests(), vec![true]);

    // 3. OS switches back to light mode -> App should update to light theme & light chrome
    app.on_os_theme_changed(false);
    assert!(!app.os_apps_use_dark());
    assert_eq!(
        app.test_palette(),
        Palette::for_concrete_theme(ThemeConcept::Sky, ConcreteThemeMode::Light)
    );
    assert_eq!(app.window().test_dark_chrome_requests(), vec![false]);

    // 3.5. Calling on_os_theme_changed with identical value should short-circuit (no extra chrome requests or rebakes)
    let bakes_before = app.test_shadow_bakes();
    app.on_os_theme_changed(false);
    assert_eq!(app.test_shadow_bakes(), bakes_before);
    assert!(app.window().test_dark_chrome_requests().is_empty());

    // 4. When mode is explicit Light or Dark, on_os_theme_changed updates state but does NOT change active theme
    app.settings.appearance.mode = ThemeMode::Light;
    let _ = app.window().test_dark_chrome_requests();
    app.on_os_theme_changed(true);
    assert!(app.os_apps_use_dark());
    assert_eq!(
        app.test_palette(),
        Palette::for_concrete_theme(ThemeConcept::Sky, ConcreteThemeMode::Light)
    );
    assert!(app.window().test_dark_chrome_requests().is_empty());

    // Reset test override
    set_os_apps_use_dark_for_test(None);
}
