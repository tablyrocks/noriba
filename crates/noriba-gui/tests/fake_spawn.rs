//! v0.4.18 C2b: the spawn seam turns `spawn_terminal` / Reconnect into
//! FakePty sessions, so tests can press New Terminal without a shell.

use noriba_gui::app::App;
use noriba_gui::state::shell_choice::available_picker_shells;

#[test]
fn spawn_terminal_with_the_seam_creates_a_fake_session_and_records_the_launch() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    let before = app.test_fake_spawns().len();
    let tid = app
        .spawn_terminal(available_picker_shells()[0].shell)
        .expect("spawn");
    assert_eq!(app.active_terminal(), Some(tid));
    let spawns = app.test_fake_spawns();
    assert_eq!(spawns.len(), before + 1);
    assert!(
        !spawns[before].exe.as_os_str().is_empty(),
        "the real launch spec is recorded"
    );
    // The session is the fake: a typed character lands in its outgoing buffer.
    let pty = spawns[before].pty.clone();
    assert!(app.handle_char('x'));
    assert_eq!(pty.lock().unwrap().outgoing(), b"x");
}

/// C2: a test boot saves into its own directory and flushes on demand.
#[cfg(target_os = "macos")]
#[test]
fn test_boot_flushes_workspace_and_settings_into_its_temp_dir() {
    use noriba_gui::app::TestBoot;
    use noriba_gui::platform::macos::window::Window;
    use noriba_render::metal::MetalBackend;
    use objc2_quartz_core::CAMetalLayer;

    let dir = tempfile::tempdir().expect("temp dir");
    let mut backend = MetalBackend::new(CAMetalLayer::new()).expect("metal");
    noriba_render::RenderBackend::resize(&mut backend, 800, 600).expect("resize");
    let mut app = App::new_test_app_on_macos(
        backend,
        Window::headless(),
        1.0,
        TestBoot::in_dir(dir.path()),
    )
    .expect("test boot app");
    // The seam is on: a spawn is a FakePty, never a shell.
    app.spawn_terminal(available_picker_shells()[0].shell)
        .expect("spawn");
    assert_eq!(app.test_fake_spawns().len(), 1);
    app.test_flush_saves();
    assert!(dir.path().join("workspace.toml").exists());
    assert!(dir.path().join("settings.toml").exists());
}

/// Task 4 review: Reconnect of a dead terminal goes through the fake seam
/// too, with exactly the launch `reconnect_launch_spec` describes.
#[test]
fn reconnect_with_the_seam_records_the_reconnect_launch_and_never_spawns_a_shell() {
    let mut app = App::new_test_app().expect("test app");
    app.enable_fake_spawn_for_test();
    let tid = app
        .spawn_terminal(available_picker_shells()[0].shell)
        .expect("spawn");
    app.simulate_session_exit(tid, Some(1), false);
    assert!(
        matches!(
            app.terminal_status(tid),
            Some(noriba_gui::state::project::TerminalStatus::Dead { .. })
        ),
        "an abnormal exit leaves the terminal DEAD"
    );
    let before = app.test_fake_spawns().len();
    let (expected, _) = app.reconnect_launch_spec(tid).expect("tid is known");

    app.reconnect_terminal(tid).expect("reconnect");

    let spawns = app.test_fake_spawns();
    assert_eq!(spawns.len(), before + 1, "Reconnect made one fake launch");
    let last = &spawns[before];
    assert_eq!(last.exe, expected.exe);
    assert_eq!(last.args, expected.args);
    assert_eq!(last.cwd, expected.cwd);
    assert_eq!(
        app.terminal_status(tid),
        Some(noriba_gui::state::project::TerminalStatus::Alive),
        "Reconnect revived the terminal"
    );
    // The revived session is the new fake: typing lands in its buffer.
    let pty = last.pty.clone();
    app.state_mut().set_active_terminal(tid);
    assert!(app.handle_char('y'));
    assert_eq!(pty.lock().unwrap().outgoing(), b"y");
}

/// Task 4 review: a test boot probes the power state through `os_state`
/// like `App::new_macos`, so overrides set before boot apply at once.
#[cfg(target_os = "macos")]
#[test]
fn test_boot_applies_power_overrides_set_before_boot() {
    use noriba_gui::app::TestBoot;
    use noriba_gui::platform::macos::os_state::{self, Overrides};
    use noriba_gui::platform::macos::window::Window;
    use noriba_gui::state::window_state::PowerSource;
    use noriba_render::metal::MetalBackend;
    use objc2_quartz_core::CAMetalLayer;

    let dir = tempfile::tempdir().expect("temp dir");
    let mut backend = MetalBackend::new(CAMetalLayer::new()).expect("metal");
    noriba_render::RenderBackend::resize(&mut backend, 800, 600).expect("resize");
    os_state::set_overrides_for_test(Overrides {
        power_source: Some(PowerSource::Battery),
        low_power_mode: Some(true),
        ..Overrides::default()
    });
    let app = App::new_test_app_on_macos(
        backend,
        Window::headless(),
        1.0,
        TestBoot::in_dir(dir.path()),
    );
    os_state::clear_overrides_for_test();
    let app = app.expect("test boot app");
    assert_eq!(app.state().window_state.power_source, PowerSource::Battery);
    assert!(app.state().window_state.low_power_mode);
}
