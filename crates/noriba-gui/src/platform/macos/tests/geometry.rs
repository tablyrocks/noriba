//! Window geometry persistence (v0.5.0-mac.4 D2, spec §3-2 / §3-3).

use std::sync::Arc;

use noriba_config::settings::{SettingsState, WindowGeometry, WindowShowState};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::local_queue;
use crate::app::App;
use crate::cocoa_geometry::CocoaFrame;
use crate::platform::macos::event_loop::{MacHost, MacInputHost, PendingInput};
use crate::platform::macos::geometry::{cocoa_frame, ns_rect};
use crate::platform::macos::redraw::RedrawScheduler;
use crate::platform::macos::window::Window;

#[test]
fn cocoa_frame_and_ns_rect_round_trip() {
    let rect = NSRect::new(NSPoint::new(10.5, -20.0), NSSize::new(1024.0, 640.0));
    let frame = cocoa_frame(rect);
    assert_eq!(frame, CocoaFrame::new(10.5, -20.0, 1024.0, 640.0));
    assert_eq!(ns_rect(frame), rect);
}

#[test]
fn headless_window_geometry_hooks_are_no_ops() {
    let window = Window::headless();
    window.note_will_zoom();
    window.note_will_enter_full_screen();
    window.note_did_exit_full_screen();
    assert!(window.geometry().is_none());
}

#[test]
fn mac_host_geometry_change_persists_settings_to_the_configured_path() {
    let Some(backend) = noriba_render::metal::test_support::metal_backend(
        "mac_host_geometry_change_persists_settings_to_the_configured_path",
    ) else {
        return;
    };
    let dir = tempfile::TempDir::new().expect("tempdir");
    let paths = crate::app::boot::BootPaths {
        workspace: dir.path().join("workspace.toml"),
        settings: dir.path().join("settings.toml"),
    };
    let saved = WindowGeometry {
        normal_x: 10,
        normal_y: 20,
        normal_width: 900,
        normal_height: 600,
        show_state: WindowShowState::Maximized,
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
    let mut host = MacHost::new(
        app,
        MacInputHost::new(RedrawScheduler::with_post(local_queue().0), 1.0),
    );

    host.apply(PendingInput::GeometryChanged);
    host.app
        .settings_save
        .take()
        .expect("persistence enabled")
        .flush_and_join();

    let written = noriba_config::settings_io::load(&paths.settings).expect("settings.toml");
    // Headless `Window::geometry()` is `None`, so `mark_settings_dirty`
    // carries the loaded `[window]` over unchanged.
    assert_eq!(written.window, Some(saved));
}
