//! v0.5.0-mac.5a spec §2-3 / §2-4: bell, Dock attention, reports folder.

use std::path::Path;

use objc2_app_kit::NSRequestUserAttentionType;

use crate::platform::macos::window::{DOCK_ATTENTION_REQUEST, Window, reports_folder_url};

#[test]
fn dock_attention_is_a_single_informational_bounce() {
    // Critical would bounce until noriba is activated; Terminal.app /
    // iTerm2 bounce once (spec §2-3).
    assert_eq!(
        DOCK_ATTENTION_REQUEST,
        NSRequestUserAttentionType::InformationalRequest
    );
}

#[test]
fn reports_folder_url_is_a_directory_file_url_for_spaces_and_japanese() {
    let dir = Path::new("/Users/テスト ユーザー/Library/Application Support/noriba/crash-reports");
    let url = reports_folder_url(dir).expect("absolute path → file URL");
    assert!(url.isFileURL());
    // `Path` equality is per component, so the directory URL's trailing
    // "/" does not matter here.
    assert_eq!(url.to_file_path().expect("file path"), dir);
}

#[test]
fn reports_folder_url_rejects_an_empty_path() {
    assert!(reports_folder_url(Path::new("")).is_none());
}

#[test]
fn headless_bell_dock_and_finder_hooks_are_no_ops() {
    // No AppKit main thread under `cargo test`: these must return without
    // beeping, bouncing, opening Finder or logging an off-main error.
    let window = Window::headless();
    window.play_bell_sound();
    window.flash_taskbar();
    window.open_reports_folder(Path::new("/nonexistent/noriba/crash-reports"));
    assert!(window.is_window_active());
}
