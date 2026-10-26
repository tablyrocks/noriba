//! Tests for background profile detection worker and App integration.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use noriba_config::{PersistedShellChoice, Profile};
use noriba_gui::app::App;
use noriba_gui::detect::MockDetectionProbe;
use noriba_gui::state::AppState;

/// A machine with PowerShell 7 and Claude Code, as the mock probe sees it.
fn pwsh7_with_claude() -> MockDetectionProbe {
    MockDetectionProbe {
        has_pwsh7: true,
        installed_agents_win: vec!["claude".to_string()],
        ..MockDetectionProbe::default()
    }
}

/// Drain until the worker's result has been merged (bounded wait).
fn wait_for_detection(app: &mut App) {
    let start = Instant::now();
    while app.state().detecting_profiles && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
        app.drain_profile_detection();
    }
    assert!(
        !app.state().detecting_profiles,
        "detection finished in time"
    );
}

#[test]
fn test_app_state_detection_flag_transitions() {
    let mut state = AppState::empty();
    assert!(!state.detecting_profiles);
    state.detecting_profiles = true;
    assert!(state.detecting_profiles);
    state.detecting_profiles = false;
    assert!(!state.detecting_profiles);
}

#[test]
fn a_test_app_never_starts_a_scan_by_itself() {
    // The startup scan runs the real `wsl.exe` probe: production
    // constructors only, never `new_test_app` (hermetic test rule).
    let app = App::new_test_app().expect("test app creation");
    assert!(!app.state().detecting_profiles);
    assert!(app.profile_detect_rx.is_none());
}

#[test]
fn test_app_trigger_and_drain_profile_detection() {
    let mut app = App::new_test_app().expect("test app creation");
    assert!(!app.state().detecting_profiles);

    let wake_called = Arc::new(AtomicBool::new(false));
    let wake_flag = wake_called.clone();
    app.wake_fn = Some(Arc::new(move || {
        wake_flag.store(true, Ordering::SeqCst);
    }));

    app.trigger_profile_detection_with(pwsh7_with_claude(), true);
    assert!(app.state().detecting_profiles);

    // Multiple calls while detecting should be no-op (idempotent)
    app.trigger_profile_detection_with(pwsh7_with_claude(), true);
    assert!(app.state().detecting_profiles);

    wait_for_detection(&mut app);
    assert!(wake_called.load(Ordering::SeqCst));
    let names: Vec<&str> = app
        .settings
        .profiles
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, vec!["Claude Code (PowerShell 7)", "PowerShell 7"]);
}

#[test]
fn test_drain_profile_detection_merges_with_existing() {
    let mut app = App::new_test_app().expect("test app creation");

    // Add a custom profile
    let custom = Profile::new_agent(
        "My Custom Agent",
        PersistedShellChoice::PowerShell7,
        "my-agent",
    );
    app.settings.profiles = vec![custom.clone()];

    // Manually test channel injection into profile_detect_rx via a worker thread
    let (tx, rx) = mpsc::channel();
    app.profile_detect_rx = Some(rx);
    app.state_mut().detecting_profiles = true;

    let detected = vec![Profile::new_plain_shell(
        "PowerShell 7",
        PersistedShellChoice::PowerShell7,
    )];
    tx.send(detected).expect("send profiles");

    app.drain_profile_detection();

    assert!(!app.state().detecting_profiles);
    assert_eq!(app.settings.profiles.len(), 2);
    assert_eq!(app.settings.profiles[0].name, "My Custom Agent");
    assert_eq!(app.settings.profiles[1].name, "PowerShell 7");
}
