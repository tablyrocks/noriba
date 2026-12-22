//! QA CRASH-007: `noriba --crash-reports` lists signal and panic reports,
//! `--crash-reports --detail <name>` pretty-prints one, and neither opens a
//! window (the CLI branch of `main_macos` returns before the GUI starts).
//!
//! The real binary runs with a cleared environment: `HOME` is a temp dir
//! (`noriba-dirs` resolves `~/Library/Application Support` from `HOME` on macOS
//! only, hence macOS), so the CLI can only see the reports this test put
//! there and can never touch the developer's real Application Support.
//! Every child has a deadline, and afterwards the temp tree is checked to
//! hold nothing but the reports that were placed.
#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use noriba_config::crash_report::{CrashReport, SystemEnv, TriggerKind, write_report};
use tempfile::TempDir;

fn env() -> SystemEnv {
    SystemEnv {
        os_version: "macOS 26.3 (25D125)".into(),
        os_build: 25,
        gpu_adapter: "Apple M1 Pro".into(),
        physical_memory_bytes: 1024,
        process_memory_bytes: 512,
        monitors: Vec::new(),
        primary_dpi: 192,
    }
}

fn report(timestamp: &str, trigger: TriggerKind) -> CrashReport {
    CrashReport {
        schema_version: 1,
        timestamp: timestamp.into(),
        noriba_version: "0.4.16".into(),
        rust_toolchain: "rustc 1.98.1".into(),
        trigger,
        system_env: env(),
        state_snapshot: None,
        minidump_filename: None,
    }
}

/// Runs the noriba binary with a hermetic environment; kills it after 30 s.
fn run_noriba(home: &Path, args: &[&str]) -> (std::process::ExitStatus, String, String) {
    let tmp = home.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_noriba"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("TMPDIR", &tmp)
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn noriba");
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let t_out = std::thread::spawn(move || {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut out, &mut s).ok();
        s
    });
    let t_err = std::thread::spawn(move || {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut err, &mut s).ok();
        s
    });
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            child.kill().ok();
            child.wait().ok();
            panic!("noriba {args:?} did not exit within 30s (a window opened?)");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    (status, t_out.join().unwrap(), t_err.join().unwrap())
}

/// Every file under `dir`, relative, sorted.
fn tree(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, acc: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, acc);
            } else {
                acc.push(p.strip_prefix(base).unwrap().display().to_string());
            }
        }
    }
    let mut acc = Vec::new();
    walk(dir, dir, &mut acc);
    acc.sort();
    acc
}

#[test]
fn crash_reports_cli_lists_signal_and_panic_reports_and_prints_detail() {
    let home = TempDir::new().unwrap();
    let reports = home
        .path()
        .join("Library/Application Support/noriba/crash-reports");
    let signal = report(
        "2026-09-29T10:11:12.345Z",
        TriggerKind::Signal {
            signal: 11,
            signal_name: "SIGSEGV".into(),
            fault_address: Some(0),
            instruction_pointer: Some(0x1000),
            backtrace: Vec::new(),
        },
    );
    let panic = report(
        "2026-09-29T11:00:00.000Z",
        TriggerKind::RustPanic {
            message: "boom-from-the-qa-test".into(),
            location: None,
            backtrace: Vec::new(),
        },
    );
    let signal_path = write_report(&reports, &signal).unwrap();
    write_report(&reports, &panic).unwrap();
    let placed = tree(home.path());
    assert_eq!(placed.len(), 2, "{placed:?}");

    // --- list ---
    let (status, stdout, stderr) = run_noriba(home.path(), &["--crash-reports"]);
    assert!(status.success(), "exit {status:?}\n{stdout}\n{stderr}");
    let sig_line = stdout
        .lines()
        .find(|l| l.contains("Signal"))
        .unwrap_or_else(|| panic!("no Signal row:\n{stdout}"));
    assert!(sig_line.contains("SIGSEGV"), "{sig_line}");
    let panic_line = stdout
        .lines()
        .find(|l| l.contains("RustPanic"))
        .unwrap_or_else(|| panic!("no RustPanic row:\n{stdout}"));
    assert!(panic_line.contains("boom-from-the-qa-test"), "{panic_line}");
    assert!(stdout.contains("2 reports"), "{stdout}");

    // --- detail (pretty JSON of exactly that report) ---
    let name = signal_path.file_stem().unwrap().to_str().unwrap();
    let (status, stdout, stderr) = run_noriba(home.path(), &["--crash-reports", "--detail", name]);
    assert!(status.success(), "exit {status:?}\n{stdout}\n{stderr}");
    assert!(
        stdout.contains("\n  \"trigger\""),
        "not pretty-printed:\n{stdout}"
    );
    let parsed: CrashReport = serde_json::from_str(&stdout).expect("stdout is the report JSON");
    assert_eq!(parsed, signal);

    // Nothing but the two placed reports (and the child's own TMPDIR) exists.
    let after: Vec<String> = tree(home.path())
        .into_iter()
        .filter(|p| !p.starts_with("tmp/"))
        .collect();
    assert_eq!(after, placed);
}
