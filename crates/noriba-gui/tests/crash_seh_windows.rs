#![cfg(target_os = "windows")]
//! QA CRASH-005: a native crash (access violation) under the SEH filter
//! writes exactly one `seh_exception` JSON + `.dmp` pair and the process
//! dies with the exception code. Same re-exec pattern as
//! `crash_signal_unix.rs`: the test binary runs itself with
//! `NORIBA_CRASH_SEH_CHILD=1` so only `crash_seh_child_entry` runs in the
//! child, which installs the filter through the public API and then crashes.
//! The minidump is written by that child alone (`--exact`, one test thread,
//! nothing else in the process), so the `tests/minidump_concurrency.rs`
//! isolation rule (no self-dump next to unrelated concurrent tests) is kept
//! in intent: the parent never dumps itself.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use noriba_config::crash_report::{TriggerKind, list_pairs, read_report};
use noriba_gui::crash::{CrashConfig, apply_settings, seh_handler};

const CHILD_DEADLINE: Duration = Duration::from_secs(60);
const CHILD_ENV: &str = "NORIBA_CRASH_SEH_CHILD";
const CHILD_DIR_ENV: &str = "NORIBA_CRASH_SEH_DIR";
const EXCEPTION_ACCESS_VIOLATION: i32 = 0xC000_0005_u32 as i32;

#[test]
fn crash_seh_child_entry() {
    if std::env::var_os(CHILD_ENV).is_none() {
        return;
    }
    let dir = std::env::var(CHILD_DIR_ENV).expect("child needs a report dir");
    apply_settings(CrashConfig {
        reports_dir: dir.into(),
        ..CrashConfig::early_default()
    });
    seh_handler::install_seh_handler();
    // Volatile so the optimizer cannot delete the faulting store (the same
    // null write `--native-crash-test` performs).
    unsafe { std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 42) };
    unreachable!("the child must die from the access violation");
}

#[test]
fn an_access_violation_writes_one_seh_json_and_dmp_pair() {
    let dir = tempfile::TempDir::new().unwrap();
    let exe = std::env::current_exe().expect("test binary path");
    let mut child = Command::new(exe)
        .args([
            "--exact",
            "crash_seh_child_entry",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_ENV, "1")
        .env(CHILD_DIR_ENV, dir.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn child");
    // Bound the child: a hung crash filter or dump must fail the test, not stall the suite.
    let deadline = Instant::now() + CHILD_DEADLINE;
    let status = loop {
        if let Some(status) = child.try_wait().expect("poll child") {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the crashing child did not exit within {CHILD_DEADLINE:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(
        status.code(),
        Some(EXCEPTION_ACCESS_VIOLATION),
        "the filter returns EXECUTE_HANDLER, so the exit code is the exception code; status = {status:?}"
    );

    let pairs = list_pairs(dir.path()).expect("list reports");
    assert_eq!(
        pairs.len(),
        1,
        "exactly one report pair in {:?}",
        dir.path()
    );
    let dmp = pairs[0].dmp_path.as_ref().expect("a paired .dmp");
    assert!(
        dmp.metadata().unwrap().len() > 0,
        "the minidump is not empty"
    );

    let report = read_report(&pairs[0].json_path).expect("report parses");
    match report.trigger {
        TriggerKind::SehException {
            exception_code,
            exception_name,
            fault_address,
            ..
        } => {
            assert_eq!(exception_code, 0xC000_0005);
            assert_eq!(exception_name, "EXCEPTION_ACCESS_VIOLATION");
            assert_eq!(fault_address, Some(0));
        }
        other => panic!("unexpected trigger {other:?}"),
    }
    assert_eq!(
        report.minidump_filename.as_deref(),
        dmp.file_name().and_then(|n| n.to_str())
    );
}
