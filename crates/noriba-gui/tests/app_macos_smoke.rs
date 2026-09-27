#![cfg(target_os = "macos")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use noriba_config::Config;
use noriba_config::settings::SettingsState;
use noriba_gui::app::App;
use noriba_render::metal::MetalBackend;
use objc2_quartz_core::CAMetalLayer;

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
        wake_fn,
        &config,
        2.0,
        None,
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
    assert!(app.wake_fn.is_some());
}
