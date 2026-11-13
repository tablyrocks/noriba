//! QA PERSIST-002: a bell style, colour scheme and font chosen in Terminal
//! Settings survive save -> reload -> the next start. Runs on both OSes; it
//! only ever writes into a `TempDir`, never the real settings file.

use tempfile::TempDir;

use noriba_config::settings::{FontSettings, SettingsState, TerminalSettings};
use noriba_config::{BellStyle, settings_io};
use noriba_gui::app::App;
use noriba_gui::state::persist::SaveHandle;

#[test]
fn a_non_default_bell_and_colour_scheme_survive_save_and_reload() {
    let mut app = App::new_test_app().expect("test app");
    let default_bg = app.painter.background();

    let dir = TempDir::new().unwrap();
    let path = dir.path().join("settings.toml");
    app.settings_save = Some(SaveHandle::<SettingsState>::spawn(path.clone()));

    let chosen = TerminalSettings {
        bell: BellStyle::Visual,
        color_scheme: "nord".into(),
        font: FontSettings {
            family: "Consolas".into(),
            size: 17.0,
        },
        ..app.settings.terminal.clone()
    };
    assert_ne!(BellStyle::default(), BellStyle::Visual);
    app.confirm_terminal_settings(chosen.clone(), false);
    let handle = app.settings_save.take().unwrap();
    handle.flush_and_join();

    let loaded = settings_io::load(&path).expect("settings were saved");
    assert_eq!(loaded.terminal.bell, BellStyle::Visual);
    assert_eq!(loaded.terminal.color_scheme, "nord");
    assert_eq!(loaded.terminal.font.family, "Consolas");
    assert_eq!(loaded.terminal.font.size, 17.0);

    // The next start: the reloaded settings drive the bell and the palette.
    let restarted = App::new_test_app_with_settings(loaded).expect("restarted app");
    assert_eq!(restarted.settings.terminal.bell, BellStyle::Visual);
    assert_eq!(restarted.settings.terminal.color_scheme, "nord");
    assert_eq!(restarted.settings.terminal.font.family, "Consolas");
    assert_eq!(restarted.settings.terminal.font.size, 17.0);
    assert_ne!(
        restarted.painter.background(),
        default_bg,
        "the restarted painter uses the nord background"
    );
    assert_eq!(restarted.painter.background(), app.painter.background());
}

/// #169: `[browser] open_links_in` has no settings UI yet, so a hand-edited
/// value must survive `App::mark_settings_dirty` (every resize / move / spawn).
/// Writes only into a `TempDir`, never the real settings file.
#[test]
fn a_hand_edited_open_links_in_survives_a_settings_save() {
    let mut settings = SettingsState::default();
    settings.browser.open_links_in = noriba_config::OpenLinksIn::System;
    let mut app = App::new_test_app_with_settings(settings).expect("test app");

    let dir = TempDir::new().unwrap();
    let path = dir.path().join("settings.toml");
    app.settings_save = Some(SaveHandle::<SettingsState>::spawn(path.clone()));
    app.mark_settings_dirty();
    app.settings_save.take().unwrap().flush_and_join();

    assert_eq!(
        settings_io::load(&path)
            .expect("settings saved")
            .browser
            .open_links_in,
        noriba_config::OpenLinksIn::System,
    );
}
