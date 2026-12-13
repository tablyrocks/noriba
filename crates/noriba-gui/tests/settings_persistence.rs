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

/// #169: a `[browser] open_links_in` the settings modal never touched (for
/// example a hand-edited one) must survive `App::mark_settings_dirty` (every
/// resize / move / spawn). Writes only into a `TempDir`, never the real
/// settings file.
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

fn settings_modal_choosing_system(app: &mut App) {
    use noriba_gui::state::modal::Modal;
    use noriba_gui::widget_id::WidgetId;
    let fonts = std::sync::Arc::new(vec!["Consolas".to_string()]);
    app.push_modal(
        Modal::terminal_settings(&app.settings.terminal.clone(), false, fonts)
            .with_open_links_in(app.settings.browser.open_links_in),
    );
    app.test_with_top_settings_state(|s| {
        s.handle_click(WidgetId::TerminalSettingsOpenLinksIn(
            noriba_config::OpenLinksIn::System,
        ));
    });
}

/// #169 Task 11b: "Open links in" is applied on Save and persisted. Writes
/// only into a `TempDir`, never the real settings file.
#[test]
fn open_links_in_chosen_in_settings_is_saved_and_reloaded() {
    let mut app = App::new_test_app().expect("test app");
    assert_eq!(
        app.settings.browser.open_links_in,
        noriba_config::OpenLinksIn::Noriba
    );
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("settings.toml");
    app.settings_save = Some(SaveHandle::<SettingsState>::spawn(path.clone()));

    settings_modal_choosing_system(&mut app);
    assert_eq!(
        app.settings.browser.open_links_in,
        noriba_config::OpenLinksIn::Noriba,
        "nothing is applied before Save"
    );
    let terminal = app.settings.terminal.clone();
    app.confirm_terminal_settings(terminal, false);
    app.settings_save.take().unwrap().flush_and_join();

    assert_eq!(
        app.settings.browser.open_links_in,
        noriba_config::OpenLinksIn::System
    );
    let loaded = settings_io::load(&path).expect("settings were saved");
    assert_eq!(
        loaded.browser.open_links_in,
        noriba_config::OpenLinksIn::System
    );
    let restarted = App::new_test_app_with_settings(loaded).expect("restarted app");
    assert_eq!(
        restarted.settings.browser.open_links_in,
        noriba_config::OpenLinksIn::System
    );
}

/// Cancel leaves `open_links_in` as it was.
#[test]
fn cancelling_settings_keeps_open_links_in() {
    let mut app = App::new_test_app().expect("test app");
    settings_modal_choosing_system(&mut app);
    app.close_top_modal_cancel();
    assert_eq!(
        app.settings.browser.open_links_in,
        noriba_config::OpenLinksIn::Noriba
    );
}

/// The settings modal opened through the app starts its "Open links in"
/// switch from the stored value, so a Save that leaves the switch alone keeps
/// it (it must not fall back to the default).
#[test]
fn opening_settings_shows_the_stored_open_links_in_and_save_keeps_it() {
    use noriba_gui::state::modal::ModalForm;
    let mut settings = SettingsState::default();
    settings.browser.open_links_in = noriba_config::OpenLinksIn::System;
    let mut app = App::new_test_app_with_settings(settings).expect("test app");
    app.open_terminal_settings_modal();
    let ModalForm::TerminalSettings(state) = &app.modal_stack().last().expect("modal").form else {
        panic!("settings modal expected");
    };
    assert_eq!(
        state.open_links_in_to_commit(),
        noriba_config::OpenLinksIn::System
    );
    let terminal = app.settings.terminal.clone();
    app.confirm_terminal_settings(terminal, false);
    assert_eq!(
        app.settings.browser.open_links_in,
        noriba_config::OpenLinksIn::System
    );
}

/// #375: a `[network]` applied by the app is saved, loads back sanitized, and a restarted app starts from it.
/// IP literals only; the headless app resolves and binds nothing real.
#[test]
fn applied_network_settings_survive_save_and_reload_sanitized() {
    use noriba_config::network::NetworkSettings;

    let mut app = App::new_test_app().expect("test app");
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("settings.toml");
    app.settings_save = Some(SaveHandle::<SettingsState>::spawn(path.clone()));

    app.apply_network_settings(NetworkSettings {
        peers: vec![
            "100.64.0.9".into(),
            "not a host".into(),
            "100.64.0.9".into(),
        ],
        lookup_port: 47200,
    });
    assert_eq!(app.settings.network.peers, ["100.64.0.9"]);
    assert_eq!(app.settings.network.lookup_port, 47200);
    let handle = app.settings_save.take().unwrap();
    handle.flush_and_join();

    let loaded = settings_io::load(&path).expect("settings were saved");
    assert_eq!(loaded.network.peers, ["100.64.0.9"]);
    assert_eq!(loaded.network.lookup_port, 47200);
    let restarted = App::new_test_app_with_settings(loaded).expect("restarted app");
    assert_eq!(restarted.settings.network.peers, ["100.64.0.9"]);
}

/// #375: applying the settings already in force, or an unsanitized spelling of them, changes nothing and queues
/// no save: a flush with no pending snapshot writes no file.
#[test]
fn applying_equivalent_network_settings_saves_nothing() {
    use noriba_config::network::NetworkSettings;

    let mut app = App::new_test_app().expect("test app");
    app.settings.network = NetworkSettings {
        peers: vec!["100.64.0.9".into()],
        lookup_port: 47200,
    };
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("settings.toml");
    app.settings_save = Some(SaveHandle::<SettingsState>::spawn(path.clone()));

    app.apply_network_settings(app.settings.network.clone());
    app.apply_network_settings(NetworkSettings {
        peers: vec!["100.64.0.9".into(), "100.64.0.9".into(), "bad name".into()],
        lookup_port: 47200,
    });
    app.settings_save.take().unwrap().flush_and_join();

    assert!(!path.exists(), "an unchanged network setting is not saved");
    assert_eq!(app.settings.network.peers, ["100.64.0.9"]);
}
