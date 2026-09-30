//! QA CRASH-001: with `include_action_history = true` in settings, the App
//! records its actions and a crash report written afterwards carries them in
//! `state_snapshot.action_history`. Runs the whole chain (settings -> crash
//! config -> App-registered snapshot source -> writer -> JSON on disk).
//!
//! This binary holds exactly one test on purpose: the snapshot source is a
//! process-wide registry, so a second App in the same process would replace it.

use noriba_config::crash_report::{ActionKind, TriggerKind, read_report};
use noriba_config::settings::SettingsState;
use noriba_gui::app::App;
use noriba_gui::crash::{CrashConfig, writer};
use noriba_gui::state::modal::Modal;
use tempfile::TempDir;

#[test]
fn panic_report_contains_the_action_history_when_settings_opt_in() {
    let mut settings = SettingsState::default();
    settings.crash_diagnostics.include_action_history = true;
    let mut app = App::new_test_app_with_settings(settings).expect("test app");

    // Two real user-visible actions: open a modal, close it again.
    app.push_modal(Modal::new_project());
    assert!(app.pop_modal().is_some());

    let dir = TempDir::new().unwrap();
    let mut cfg = CrashConfig::from_settings(&app.settings.crash_diagnostics);
    assert!(
        cfg.include_action_history,
        "settings reach the crash config"
    );
    cfg.reports_dir = dir.path().to_path_buf();
    // The snapshot is what is under test; skip the in-process self-dump.
    cfg.generate_minidump = false;

    let trigger = TriggerKind::RustPanic {
        message: "qa".into(),
        location: None,
        backtrace: Vec::new(),
    };
    let path = writer::write_crash_report(&cfg, trigger, None).expect("report is written");
    let report = read_report(&path).expect("report parses");

    let snapshot = report
        .state_snapshot
        .expect("a snapshot source is registered");
    let kinds: Vec<&ActionKind> = snapshot.action_history.iter().map(|e| &e.kind).collect();
    assert_eq!(
        kinds,
        vec![
            &ActionKind::ModalOpen {
                modal_kind: "NewProject".into()
            },
            &ActionKind::ModalClose,
        ],
        "history holds exactly the two actions, oldest first"
    );
}
