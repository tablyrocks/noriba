#![cfg(target_os = "windows")]
//! QA CRASH-002: a panic writes exactly one `rust_panic` report and shows the
//! fatal-error dialog with the v0.4.8 wording and that report's path. The
//! test binary re-runs itself (`NORIBA_CRASH_PANIC_CHILD=1`) so only
//! `crash_panic_child_entry` runs in the child; the child swaps the
//! MessageBoxW for a presenter that writes the dialog to a file, so nothing
//! is shown and the hook still exits the process with code 1.
//!
//! QA CRASH-021 (#337): with `NORIBA_CRASH_PANIC_MARKER` set, the child panics
//! with a message built at run time, and neither the report file nor the
//! dialog holds it.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use noriba_config::crash_report::{TriggerKind, list_pairs, read_report};
use noriba_gui::crash::panic_hook::{WITHHELD_MESSAGE, set_panic_dialog_presenter_for_test};
use noriba_gui::crash::{CrashConfig, apply_settings, install_panic_hook_early};

const CHILD_DEADLINE: Duration = Duration::from_secs(60);
const CHILD_ENV: &str = "NORIBA_CRASH_PANIC_CHILD";
const CHILD_DIR_ENV: &str = "NORIBA_CRASH_PANIC_DIR";
const CHILD_DIALOG_ENV: &str = "NORIBA_CRASH_PANIC_DIALOG";
const CHILD_MARKER_ENV: &str = "NORIBA_CRASH_PANIC_MARKER";
const PANIC_MESSAGE: &str = "v0.4.17 CRASH-002 panic";
const MARKER: &str = "MARKER-337-do-not-record";

fn write_dialog(title: &str, body: &str) {
    let path = std::env::var(CHILD_DIALOG_ENV).expect("dialog path");
    std::fs::write(path, format!("{title}\n---\n{body}")).expect("write dialog capture");
}

#[test]
fn crash_panic_child_entry() {
    if std::env::var_os(CHILD_ENV).is_none() {
        return;
    }
    let dir = std::env::var(CHILD_DIR_ENV).expect("child needs a report dir");
    apply_settings(CrashConfig {
        reports_dir: dir.into(),
        ..CrashConfig::early_default()
    });
    install_panic_hook_early();
    set_panic_dialog_presenter_for_test(write_dialog);
    if let Ok(marker) = std::env::var(CHILD_MARKER_ENV) {
        panic!("the passcode is {marker}");
    }
    // A literal, so the message is a compile-time text and is recorded (#337).
    // Keep it equal to `PANIC_MESSAGE`.
    panic!("v0.4.17 CRASH-002 panic");
}

/// Runs the panicking child with its reports under `dir/reports` and its
/// dialog captured in `dir/dialog.txt`, and returns (exit status, reports
/// folder, dialog file). With `marker`, the child's panic message is built at
/// run time from it.
fn run_child(dir: &Path, marker: Option<&str>) -> (ExitStatus, PathBuf, PathBuf) {
    let dialog = dir.join("dialog.txt");
    let reports = dir.join("reports");
    let exe = std::env::current_exe().expect("test binary path");
    let mut command = Command::new(exe);
    command
        .args([
            "--exact",
            "crash_panic_child_entry",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_ENV, "1")
        .env(CHILD_DIR_ENV, &reports)
        .env(CHILD_DIALOG_ENV, &dialog)
        .env_remove(CHILD_MARKER_ENV)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(marker) = marker {
        command.env(CHILD_MARKER_ENV, marker);
    }
    let mut child = command.spawn().expect("spawn child");
    let deadline = Instant::now() + CHILD_DEADLINE;
    let status = loop {
        if let Some(status) = child.try_wait().expect("poll child") {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the panicking child did not exit within {CHILD_DEADLINE:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    (status, reports, dialog)
}

#[test]
fn a_panic_shows_the_fatal_error_dialog_with_the_report_path_and_writes_one_json() {
    let dir = tempfile::TempDir::new().unwrap();
    let (status, reports, dialog) = run_child(dir.path(), None);
    assert_eq!(
        status.code(),
        Some(1),
        "the panic hook exits with 1; status = {status:?}"
    );

    let pairs = list_pairs(&reports).expect("list reports");
    assert_eq!(pairs.len(), 1, "exactly one report in {reports:?}");
    let report = read_report(&pairs[0].json_path).expect("report parses");
    match &report.trigger {
        TriggerKind::RustPanic { message, .. } => assert!(message.contains(PANIC_MESSAGE)),
        other => panic!("unexpected trigger {other:?}"),
    }

    let captured = std::fs::read_to_string(&dialog).expect("the dialog was presented");
    let (title, body) = captured.split_once("\n---\n").expect("title / body");
    assert_eq!(title, "noriba - fatal error");
    assert!(
        body.starts_with("noriba encountered a fatal error and must exit."),
        "{body}"
    );
    assert!(body.contains("Location: "), "{body}");
    assert!(
        body.contains(&format!("Details: {PANIC_MESSAGE}")),
        "{body}"
    );
    assert!(
        body.contains(&format!(
            "A crash report has been saved to:\n{}",
            pairs[0].json_path.display()
        )),
        "the dialog names the report that was written: {body}"
    );
}

#[test]
fn a_panic_message_built_at_run_time_reaches_neither_the_report_nor_the_dialog() {
    let dir = tempfile::TempDir::new().unwrap();
    let (status, reports, dialog) = run_child(dir.path(), Some(MARKER));
    assert_eq!(
        status.code(),
        Some(1),
        "the panic hook exits with 1; status = {status:?}"
    );

    let pairs = list_pairs(&reports).expect("list reports");
    assert_eq!(pairs.len(), 1, "exactly one report in {reports:?}");
    let raw = std::fs::read_to_string(&pairs[0].json_path).expect("read the report file");
    assert!(
        !raw.contains(MARKER),
        "the report file must not hold the run-time message: {raw}"
    );
    let report = read_report(&pairs[0].json_path).expect("report parses");
    match &report.trigger {
        TriggerKind::RustPanic { message, .. } => assert_eq!(message, WITHHELD_MESSAGE),
        other => panic!("unexpected trigger {other:?}"),
    }

    let captured = std::fs::read_to_string(&dialog).expect("the dialog was presented");
    assert!(
        !captured.contains(MARKER),
        "the dialog must not show the run-time message: {captured}"
    );
    assert!(
        captured.contains(&format!("Details: {WITHHELD_MESSAGE}")),
        "{captured}"
    );
}
