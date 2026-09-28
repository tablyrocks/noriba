#![cfg(target_os = "macos")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use noriba_config::Config;
use noriba_config::settings::SettingsState;
use noriba_config::workspace::{CURRENT_WORKSPACE_SCHEMA_VERSION, WorkspaceState};
use noriba_gui::app::App;
use noriba_gui::platform::Window;
use noriba_render::metal::MetalBackend;
use objc2_quartz_core::CAMetalLayer;

/// A workspace with zero projects/terminals. `App::new_macos` restores
/// this via `restore_from_workspace` instead of falling into `first_run`,
/// which would spawn the user's real login shell — this test must stay
/// hermetic (no process spawned, no file read or written; persistence is
/// `Disabled` for every macOS `App` regardless of workspace, per D9).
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
    let layer = CAMetalLayer::new();
    let backend = match MetalBackend::new(layer) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Skipping test: no Metal device or init error: {:?}", e);
            return;
        }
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
    // — before Task 5 these could silently disagree.
    assert_eq!(app.test_backend_dpi_scale(), 2.0);

    assert!(app.wake_fn.is_some());

    // D9: mac.3 never persists — no save handle is spawned regardless of
    // whether a workspace was passed in.
    assert!(app.save.is_none());
}
