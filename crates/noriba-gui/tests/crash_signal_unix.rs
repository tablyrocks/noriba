#![cfg(unix)]
//! Subprocess tests for the unix crash signal handler (v0.5.0-mac.5a,
//! spec §3-7). Each case re-executes this test binary with
//! `NORIBA_CRASH_SIGNAL_CHILD=<mode>` so that only `crash_signal_child_entry`
//! runs in the child, which installs the handler through the public API
//! and then crashes; the parent inspects the report directory and the
//! child's exit status. The crash happens in a separate process, so the
//! `tests/minidump_concurrency.rs` isolation rule does not apply.

use std::os::unix::process::ExitStatusExt as _;
use std::path::Path;
use std::process::Command;

use noriba_config::crash_report::{TriggerKind, list_pairs, read_report};
use noriba_gui::crash::{
    CrashConfig, apply_settings, install_signal_handler, mark_crash_in_progress,
};

const CHILD_MODE_ENV: &str = "NORIBA_CRASH_SIGNAL_CHILD";
const CHILD_DIR_ENV: &str = "NORIBA_CRASH_SIGNAL_DIR";

#[test]
fn crash_signal_child_entry() {
    let Ok(mode) = std::env::var(CHILD_MODE_ENV) else {
        return;
    };
    let dir = std::env::var(CHILD_DIR_ENV).expect("child needs a report dir");
    // `apply_settings` also builds the PreparedCrashContext (unix).
    apply_settings(CrashConfig {
        reports_dir: dir.into(),
        ..CrashConfig::early_default()
    });
    install_signal_handler();
    match mode.as_str() {
        "segv" => unsafe { std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 42) },
        "abort" => std::process::abort(),
        "abort_in_progress" => {
            mark_crash_in_progress();
            std::process::abort();
        }
        other => panic!("unknown child mode {other}"),
    }
    unreachable!("the child must die from its signal");
}

fn run_child(mode: &str, dir: &Path) -> std::process::ExitStatus {
    let exe = std::env::current_exe().expect("test binary path");
    let out = Command::new(exe)
        .args([
            "--exact",
            "crash_signal_child_entry",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_MODE_ENV, mode)
        .env(CHILD_DIR_ENV, dir)
        .output()
        .expect("spawn child");
    out.status
}

fn only_report(dir: &Path) -> noriba_config::crash_report::CrashReport {
    let pairs = list_pairs(dir).expect("list reports");
    assert_eq!(pairs.len(), 1, "expected exactly one report in {dir:?}");
    read_report(&pairs[0].json_path).expect("report parses as CrashReport")
}

#[test]
fn sigsegv_writes_one_report_and_dies_by_the_signal() {
    let dir = tempfile::TempDir::new().unwrap();
    // The handler must create a missing reports dir itself.
    let reports = dir.path().join("not-yet").join("crash-reports");
    let status = run_child("segv", &reports);
    assert_eq!(status.signal(), Some(libc::SIGSEGV), "status = {status:?}");
    let report = only_report(&reports);
    match report.trigger {
        TriggerKind::Signal {
            signal,
            signal_name,
            fault_address,
            instruction_pointer,
            backtrace,
        } => {
            assert_eq!(signal, libc::SIGSEGV);
            assert_eq!(signal_name, "SIGSEGV");
            assert_eq!(fault_address, Some(0));
            if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
                assert!(matches!(instruction_pointer, Some(pc) if pc != 0));
            }
            assert!(backtrace.is_empty());
        }
        other => panic!("unexpected trigger {other:?}"),
    }
    assert!(report.state_snapshot.is_none());
    assert!(report.minidump_filename.is_none());
    assert_eq!(report.noriba_version, env!("CARGO_PKG_VERSION"));
}

#[test]
fn sigabrt_writes_one_report_without_a_fault_address() {
    let dir = tempfile::TempDir::new().unwrap();
    let status = run_child("abort", dir.path());
    assert_eq!(status.signal(), Some(libc::SIGABRT), "status = {status:?}");
    match only_report(dir.path()).trigger {
        TriggerKind::Signal {
            signal_name,
            fault_address,
            ..
        } => {
            assert_eq!(signal_name, "SIGABRT");
            assert_eq!(fault_address, None);
        }
        other => panic!("unexpected trigger {other:?}"),
    }
}

/// Review Focus: a reports dir whose report path cannot fit in the
/// handler's 1,024-byte path buffer writes nothing (no partial path is
/// ever opened), and the handler still chains and re-raises, so the child
/// dies by SIGSEGV exactly as it would without noriba's handler.
#[test]
fn an_unfittable_reports_dir_writes_nothing_and_still_dies_by_the_signal() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mut dir = tmp.path().to_path_buf();
    // ~1,000 bytes: fine for mkdir(2) / PATH_MAX and every component is
    // under NAME_MAX, but `<dir>/crash-<ts>.json\0` needs 37 more bytes.
    while dir.as_os_str().len() < 1_000 {
        let k = (1_000 - dir.as_os_str().len()).clamp(1, 200);
        dir.push("d".repeat(k));
    }
    let status = run_child("segv", &dir);
    assert_eq!(status.signal(), Some(libc::SIGSEGV), "status = {status:?}");
    let leftovers = std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0);
    assert_eq!(leftovers, 0, "nothing may be written under {dir:?}");
}

#[test]
fn a_crash_already_in_progress_suppresses_the_signal_report() {
    let dir = tempfile::TempDir::new().unwrap();
    let status = run_child("abort_in_progress", dir.path());
    assert_eq!(status.signal(), Some(libc::SIGABRT), "status = {status:?}");
    assert!(list_pairs(dir.path()).unwrap().is_empty());
}
