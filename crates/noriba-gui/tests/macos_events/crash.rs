//! Crash rows that need the AppKit process (v0.4.18 Task 9). CRASH-003
//! (the panic alert) lives in `tests/crash_panic_dialog_macos.rs`.

use objc2_app_kit::NSScreen;

use noriba_gui::cli::{Cli, HELP_TEXT};
use noriba_gui::platform::macos::event_loop::{SEH_TEST_WARNING, warn_unsupported_flags};
use noriba_gui::platform::macos::test_synth::MacHarness;

pub fn crash009_seh_test_only_warns_and_the_window_still_builds() {
    // The warning being LOGGED is pinned by the lib test
    // `platform::macos::tests::boot::seh_test_flag_warns_and_points_at_native_crash_test`.
    let cli = Cli::parse_from(["noriba", "--seh-test"]);
    assert_eq!(warn_unsupported_flags(&cli), Some(SEH_TEST_WARNING));
    assert!(SEH_TEST_WARNING.contains("--native-crash-test"));
    let h = MacHarness::new();
    h.render();
    assert!(
        h.with_app(|app| app.test_present_count()) > 0,
        "noriba started normally"
    );
    assert!(HELP_TEXT.contains("--native-crash-test"));
}

pub fn crash013_system_env_lists_every_screen_with_the_backing_scale_dpi() {
    let h = MacHarness::new();
    let env = noriba_gui::crash::system_env_macos::collect_system_env();
    let screens = NSScreen::screens(h.mtm).to_vec();
    assert!(!screens.is_empty());
    assert_eq!(env.monitors.len(), screens.len());
    for (i, (m, s)) in env.monitors.iter().zip(&screens).enumerate() {
        let scale = s.backingScaleFactor();
        let f = s.frame();
        assert_eq!(m.dpi, (scale * 96.0).round() as u32, "screen {i} dpi");
        assert_eq!(
            m.width_px,
            (f.size.width * scale).round() as u32,
            "screen {i} width"
        );
        assert_eq!(
            m.height_px,
            (f.size.height * scale).round() as u32,
            "screen {i} height"
        );
        assert_eq!(m.position_x, f.origin.x.round() as i32, "screen {i} x");
        assert_eq!(m.position_y, f.origin.y.round() as i32, "screen {i} y");
        assert_eq!(m.is_primary, i == 0, "screen {i} primary flag");
    }
    // The primary DPI is the menu-bar screen's (index 0) backing scale.
    assert_eq!(
        env.primary_dpi,
        (screens[0].backingScaleFactor() * 96.0).round() as u32
    );
}
