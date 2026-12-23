#![cfg(target_os = "macos")]
//! CRASH-003 (v0.4.18): a macOS panic shows the fatal-error alert with the
//! Windows wording exactly once and writes one rust_panic report. The
//! panic hook ends the process, so the test re-executes this binary with
//! `NORIBA_PANIC_DIALOG_CHILD=1`; the child records what the alert was
//! given (the presenter seam) into a file instead of showing it, so no
//! real CFUserNotification alert ever appears.
//!
//! CRASH-022 (#337): with `NORIBA_PANIC_DIALOG_MARKER` set, the child panics
//! with a message built at run time, and neither the report file nor the
//! alert holds it.

use std::path::Path;
use std::process::Command;

use noriba_config::crash_report::{TriggerKind, list_pairs, read_report};
use noriba_gui::crash::panic_hook::{WITHHELD_MESSAGE, set_panic_dialog_presenter_for_test};
use noriba_gui::crash::{CrashConfig, apply_settings, install_panic_hook_early};

const CHILD_ENV: &str = "NORIBA_PANIC_DIALOG_CHILD";
const DIR_ENV: &str = "NORIBA_PANIC_DIALOG_DIR";
const MARKER_ENV: &str = "NORIBA_PANIC_DIALOG_MARKER";
const MARKER: &str = "MARKER-337-do-not-record";

fn record_dialog(title: &str, body: &str) {
    let dir = std::env::var(DIR_ENV).unwrap();
    let path = Path::new(&dir).join("dialog.txt");
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    text.push_str(&format!("{title}\n{body}\n---\n"));
    std::fs::write(path, text).unwrap();
}

#[test]
fn panic_dialog_child_entry() {
    if std::env::var(CHILD_ENV).is_err() {
        return;
    }
    let dir = std::env::var(DIR_ENV).unwrap();
    apply_settings(CrashConfig {
        reports_dir: Path::new(&dir).join("reports"),
        ..CrashConfig::early_default()
    });
    install_panic_hook_early();
    set_panic_dialog_presenter_for_test(record_dialog);
    if let Ok(marker) = std::env::var(MARKER_ENV) {
        panic!("the passcode is {marker}");
    }
    // A literal, so the message is a compile-time text and is recorded (#337).
    panic!("CRASH-003 test panic");
}

#[test]
fn macos_panic_shows_the_fatal_error_alert_once_and_writes_one_report() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "panic_dialog_child_entry",
            "--nocapture",
            "--test-threads",
            "1",
        ])
        .env(CHILD_ENV, "1")
        .env(DIR_ENV, dir.path())
        .env_remove(MARKER_ENV)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "the hook exits(1): {out:?}");
    let dialog =
        std::fs::read_to_string(dir.path().join("dialog.txt")).expect("the alert was presented");
    assert_eq!(dialog.matches("---").count(), 1, "exactly one alert");
    assert!(dialog.starts_with("noriba - fatal error\n"));
    assert!(dialog.contains("noriba encountered a fatal error and must exit."));
    assert!(dialog.contains("CRASH-003 test panic"));
    assert!(dialog.contains("A crash report has been saved to:"));
    let pairs = list_pairs(&dir.path().join("reports")).unwrap();
    assert_eq!(pairs.len(), 1, "one report");
    let report = read_report(&pairs[0].json_path).unwrap();
    assert!(matches!(report.trigger, TriggerKind::RustPanic { .. }));
    assert!(
        dialog.contains(&pairs[0].json_path.display().to_string()),
        "the alert names the saved report"
    );
}

#[test]
fn macos_panic_message_built_at_run_time_reaches_neither_the_report_nor_the_alert() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "panic_dialog_child_entry",
            "--nocapture",
            "--test-threads",
            "1",
        ])
        .env(CHILD_ENV, "1")
        .env(DIR_ENV, dir.path())
        .env(MARKER_ENV, MARKER)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "the hook exits(1): {out:?}");

    let pairs = list_pairs(&dir.path().join("reports")).unwrap();
    assert_eq!(pairs.len(), 1, "one report");
    let raw = std::fs::read_to_string(&pairs[0].json_path).expect("read the report file");
    assert!(
        !raw.contains(MARKER),
        "the report file must not hold the run-time message: {raw}"
    );
    let report = read_report(&pairs[0].json_path).unwrap();
    match &report.trigger {
        TriggerKind::RustPanic { message, .. } => assert_eq!(message, WITHHELD_MESSAGE),
        other => panic!("unexpected trigger {other:?}"),
    }

    let dialog =
        std::fs::read_to_string(dir.path().join("dialog.txt")).expect("the alert was presented");
    assert!(
        !dialog.contains(MARKER),
        "the alert must not show the run-time message: {dialog}"
    );
    assert!(
        dialog.contains(&format!("Details: {WITHHELD_MESSAGE}")),
        "{dialog}"
    );
}
