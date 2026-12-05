//! v0.5.0-mac.5a spec §2-5: following screen-configuration changes.

use std::sync::Arc;

use noriba_config::settings::{SettingsState, WindowGeometry, WindowShowState};

use super::local_queue;
use crate::app::App;
use crate::platform::macos::event_loop::{MacHost, MacInputHost, PendingInput};
use crate::platform::macos::geometry::backing_scale_changed;
use crate::platform::macos::redraw::RedrawScheduler;
use crate::platform::macos::window::Window;

#[test]
fn backing_scale_change_is_detected_only_when_the_scale_differs() {
    assert!(!backing_scale_changed(2.0, 2.0));
    assert!(!backing_scale_changed(1.0, 1.0));
    assert!(
        backing_scale_changed(1.0, 2.0),
        "moved onto a Retina display"
    );
    assert!(backing_scale_changed(2.0, 1.0), "moved onto a 1x display");
}

/// A host whose `App` persists `settings.toml` into `dir`, with `saved` as
/// the loaded `[window]` (headless `Window::geometry()` is `None`, so
/// `mark_settings_dirty` writes `saved` back unchanged).
fn persisting_host(
    name: &str,
    dir: &tempfile::TempDir,
    saved: &WindowGeometry,
) -> Option<(MacHost, crate::app::boot::BootPaths)> {
    let backend = noriba_render::metal::test_support::metal_backend(name)?;
    let paths = crate::app::boot::BootPaths {
        workspace: dir.path().join("workspace.toml"),
        settings: dir.path().join("settings.toml"),
    };
    let settings = SettingsState {
        window: Some(saved.clone()),
        ..SettingsState::default()
    };
    let workspace = noriba_config::workspace::WorkspaceState {
        schema_version: noriba_config::workspace::CURRENT_WORKSPACE_SCHEMA_VERSION,
        sidebar_width: 288.0,
        sidebar_collapsed: false,
        active_project: None,
        active_terminal: None,
        projects: Vec::new(),
    };
    // #332: `App::new_macos` wires the real keychain store. This workspace has
    // no passcode, so no keychain call is made; a test that adds a passcode
    // must first swap in a fake with `test_use_passcode_store`.
    let app = App::new_macos(
        backend,
        Window::headless(),
        Arc::new(|| {}),
        &noriba_config::Config::default(),
        1.0,
        Some(workspace),
        None,
        settings,
        crate::cli::Cli::parse_from(["noriba"]),
        Vec::new(),
        paths.persistence(),
        None,
        None,
        None,
    )
    .expect("App::new_macos");
    let host = MacHost::new(
        app,
        MacInputHost::new(RedrawScheduler::with_post(local_queue().0), 1.0),
    );
    Some((host, paths))
}

#[test]
fn mac_host_screen_changes_re_snapshot_the_window_geometry() {
    let saved = WindowGeometry {
        normal_x: -1500,
        normal_y: 500,
        normal_width: 800,
        normal_height: 600,
        show_state: WindowShowState::Normal,
    };
    for input in [
        PendingInput::ScreenChanged,
        PendingInput::ScreenParametersChanged,
    ] {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let Some((mut host, paths)) = persisting_host(
            "mac_host_screen_changes_re_snapshot_the_window_geometry",
            &dir,
            &saved,
        ) else {
            return;
        };

        host.apply(input.clone());
        host.app
            .settings_save
            .take()
            .expect("persistence enabled")
            .flush_and_join();

        // The file only exists if the apply arm marked settings dirty.
        let written = noriba_config::settings_io::load(&paths.settings)
            .unwrap_or_else(|| panic!("{input:?} must write settings.toml"));
        assert_eq!(written.window, Some(saved.clone()), "{input:?}");
        // A screen change alone never rescales (that is `BackingChanged`).
        assert_eq!(host.app.present_scale(), 1.0, "{input:?}");
    }
}
