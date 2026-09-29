#![cfg(target_os = "macos")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use noriba_config::Config;
use noriba_config::settings::SettingsState;
use noriba_config::workspace::{CURRENT_WORKSPACE_SCHEMA_VERSION, WorkspaceState};
use noriba_gui::app::{App, Persistence};
use noriba_gui::platform::Window;
use noriba_render::metal::test_support::metal_backend;

/// A workspace with zero projects/terminals. `App::new_macos` restores
/// this via `restore_from_workspace` instead of falling into `first_run`,
/// which would spawn the user's real login shell — these tests must stay
/// hermetic (no process spawned, and nothing read from or written to the
/// real `~/Library/Application Support/noriba/`: persistence is either
/// `Disabled` or pointed at a `TempDir`).
fn empty_workspace() -> WorkspaceState {
    WorkspaceState {
        schema_version: CURRENT_WORKSPACE_SCHEMA_VERSION,
        sidebar_width: 288.0,
        active_project: None,
        active_terminal: None,
        expanded_projects: Vec::new(),
        projects: Vec::new(),
    }
}

#[test]
fn test_app_new_macos_smoke() {
    let Some(backend) = metal_backend("test_app_new_macos_smoke") else {
        return;
    };

    let wake_flag = Arc::new(AtomicBool::new(false));
    let wake_flag_clone = wake_flag.clone();
    let wake_fn: noriba_pty::WakeFn = Arc::new(move || {
        wake_flag_clone.store(true, Ordering::SeqCst);
    });

    let config = Config::default();
    let settings = SettingsState::default();
    let cli = noriba_gui::cli::Cli::parse_from(["noriba"]);

    let app = App::new_macos(
        backend,
        Window::headless(),
        wake_fn,
        &config,
        2.0,
        Some(empty_workspace()),
        None,
        settings,
        cli,
        Vec::new(),
        Persistence::Disabled,
    );

    assert!(
        app.is_ok(),
        "App::new_macos should succeed: {:?}",
        app.err()
    );
    let app = app.unwrap();

    assert_eq!(app.present_scale(), 2.0);
    // Rev.2 C4: `from_parts` must retarget the backend's own DPI via
    // `set_dpi`, not just record the requested scale in `App::dpi_scale`
    // — an earlier version of this code let the two silently disagree.
    assert_eq!(app.test_backend_dpi_scale(), 2.0);

    assert!(app.wake_fn.is_some());

    // `Persistence::Disabled` spawns no save handle regardless of whether
    // a workspace was passed in.
    assert!(app.save.is_none());
}

#[test]
fn test_app_new_macos_persists_only_to_the_given_paths() {
    let Some(backend) = metal_backend("test_app_new_macos_persists_only_to_the_given_paths") else {
        return;
    };
    let dir = tempfile::TempDir::new().expect("tempdir");
    let workspace_path = dir.path().join("workspace.toml");
    let settings_path = dir.path().join("settings.toml");

    let mut app = App::new_macos(
        backend,
        Window::headless(),
        Arc::new(|| {}),
        &Config::default(),
        1.0,
        Some(empty_workspace()),
        None,
        SettingsState::default(),
        noriba_gui::cli::Cli::parse_from(["noriba"]),
        Vec::new(),
        Persistence::Enabled {
            workspace: workspace_path.clone(),
            settings: settings_path.clone(),
        },
    )
    .expect("App::new_macos");

    assert!(
        app.save.is_some(),
        "Enabled spawns the workspace save thread"
    );
    app.mark_settings_dirty();
    app.settings_save
        .take()
        .expect("Enabled spawns the settings save thread")
        .flush_and_join();

    let written = noriba_config::settings_io::load(&settings_path).expect("settings.toml");
    assert_eq!(written.terminal, SettingsState::default().terminal);
    // Headless `Window::geometry()` is `None` and nothing was loaded, so
    // no `[window]` is invented.
    assert_eq!(written.window, None);
    // An empty restored workspace is not dirty, so nothing else is written.
    assert!(!workspace_path.exists());
}
