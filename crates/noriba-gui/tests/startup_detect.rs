use noriba_config::crash_report::*;
use noriba_gui::crash::{PreviousCrash, startup_detect};
use tempfile::TempDir;

fn write_crash_at(dir: &std::path::Path, ts: &str, message: &str) {
    let report = CrashReport {
        schema_version: 1,
        timestamp: ts.to_string(),
        noriba_version: "0.4.8".into(),
        rust_toolchain: "1.98.1".into(),
        trigger: TriggerKind::RustPanic {
            message: message.to_string(),
            location: None,
            backtrace: Vec::new(),
        },
        system_env: SystemEnv {
            os_version: "Windows 11".into(),
            os_build: 26200,
            gpu_adapter: "NVIDIA".into(),
            physical_memory_bytes: 1024,
            process_memory_bytes: 512,
            monitors: Vec::new(),
            primary_dpi: 96,
        },
        state_snapshot: None,
        minidump_filename: None,
    };
    noriba_config::crash_report::write_report(dir, &report).unwrap();
}

#[test]
fn no_marker_treats_all_crashes_as_new() {
    let dir = TempDir::new().unwrap();
    let reports = dir.path().join("reports");
    let marker = dir.path().join("last_launch.txt");
    std::fs::create_dir_all(&reports).unwrap();
    write_crash_at(&reports, "2026-09-20T12:00:00.000Z", "boom");
    let found: Vec<PreviousCrash> = startup_detect::detect_and_advance(&reports, &marker);
    assert_eq!(found.len(), 1);
    // marker is now written
    assert!(marker.exists());
}

#[test]
fn marker_after_crash_returns_nothing() {
    let dir = TempDir::new().unwrap();
    let reports = dir.path().join("reports");
    let marker = dir.path().join("last_launch.txt");
    std::fs::create_dir_all(&reports).unwrap();
    write_crash_at(&reports, "2026-09-20T12:00:00.000Z", "boom");
    std::fs::write(&marker, "2026-09-21T00:00:00.000Z").unwrap();
    let found = startup_detect::detect_and_advance(&reports, &marker);
    assert!(found.is_empty());
}

#[test]
fn marker_before_crash_finds_it() {
    let dir = TempDir::new().unwrap();
    let reports = dir.path().join("reports");
    let marker = dir.path().join("last_launch.txt");
    std::fs::create_dir_all(&reports).unwrap();
    write_crash_at(&reports, "2026-09-20T12:00:00.000Z", "boom");
    std::fs::write(&marker, "2026-09-19T00:00:00.000Z").unwrap();
    let found = startup_detect::detect_and_advance(&reports, &marker);
    assert_eq!(found.len(), 1);
    assert!(found[0].summary.contains("boom"));
}

#[test]
fn corrupt_marker_treats_all_crashes_as_new() {
    let dir = TempDir::new().unwrap();
    let reports = dir.path().join("reports");
    let marker = dir.path().join("last_launch.txt");
    std::fs::create_dir_all(&reports).unwrap();
    std::fs::write(&marker, "GARBAGE NOT A DATE").unwrap();
    write_crash_at(&reports, "2026-09-20T12:00:00.000Z", "boom");
    let found = startup_detect::detect_and_advance(&reports, &marker);
    assert_eq!(found.len(), 1);
}

#[test]
fn multiple_crashes_sorted_newest_first_capped_at_3() {
    let dir = TempDir::new().unwrap();
    let reports = dir.path().join("reports");
    let marker = dir.path().join("last_launch.txt");
    std::fs::create_dir_all(&reports).unwrap();
    write_crash_at(&reports, "2026-09-20T12:00:00.000Z", "old");
    write_crash_at(&reports, "2026-09-21T12:00:00.000Z", "mid1");
    write_crash_at(&reports, "2026-09-22T12:00:00.000Z", "mid2");
    write_crash_at(&reports, "2026-09-23T12:00:00.000Z", "new");
    std::fs::write(&marker, "2026-09-19T00:00:00.000Z").unwrap();
    let found = startup_detect::detect_and_advance(&reports, &marker);
    // detect returns all matching, App::new caps to 3
    assert_eq!(found.len(), 4);
    // Newest first
    assert!(found[0].summary.contains("new"));
    assert!(found[3].summary.contains("old"));
}

#[test]
fn summary_truncated_at_60_chars() {
    let dir = TempDir::new().unwrap();
    let reports = dir.path().join("reports");
    let marker = dir.path().join("last_launch.txt");
    std::fs::create_dir_all(&reports).unwrap();
    let long = "a".repeat(120);
    write_crash_at(&reports, "2026-09-20T12:00:00.000Z", &long);
    let found = startup_detect::detect_and_advance(&reports, &marker);
    assert_eq!(found.len(), 1);
    // 60 chars + ellipsis
    assert!(found[0].summary.chars().count() <= 62);
    assert!(found[0].summary.ends_with('…'));
}

#[test]
fn signal_crash_is_summarized_by_signal_name() {
    let dir = TempDir::new().unwrap();
    let reports = dir.path().join("reports");
    let marker = dir.path().join("last_launch.txt");
    std::fs::create_dir_all(&reports).unwrap();
    let report = CrashReport {
        schema_version: 1,
        timestamp: "2026-09-29T10:11:12.345Z".into(),
        noriba_version: "0.4.13".into(),
        rust_toolchain: "rustc 1.98.1".into(),
        trigger: TriggerKind::Signal {
            signal: 11,
            signal_name: "SIGSEGV".into(),
            fault_address: Some(0),
            instruction_pointer: Some(0x1000),
            backtrace: Vec::new(),
        },
        system_env: SystemEnv {
            os_version: "macOS 26.3 (25D125)".into(),
            os_build: 25,
            gpu_adapter: "Apple M1 Pro".into(),
            physical_memory_bytes: 1024,
            process_memory_bytes: 512,
            monitors: Vec::new(),
            primary_dpi: 192,
        },
        state_snapshot: None,
        minidump_filename: None,
    };
    write_report(&reports, &report).unwrap();
    let found: Vec<PreviousCrash> = startup_detect::detect_and_advance(&reports, &marker);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].summary, "SIGSEGV");
}

/// CRASH-006: the launch that surfaces a crash also advances `last_launch.txt`,
/// so the following launch reports nothing (the macOS start-up calls exactly
/// this function with the real reports dir and marker).
#[test]
fn a_crash_is_reported_by_one_start_and_not_by_the_following_one() {
    let dir = TempDir::new().unwrap();
    let reports = dir.path().join("reports");
    let marker = dir.path().join("last_launch.txt");
    std::fs::create_dir_all(&reports).unwrap();
    let report = CrashReport {
        schema_version: 1,
        timestamp: "2026-09-29T10:11:12.345Z".into(),
        noriba_version: "0.4.16".into(),
        rust_toolchain: "rustc 1.98.1".into(),
        trigger: TriggerKind::Signal {
            signal: 11,
            signal_name: "SIGSEGV".into(),
            fault_address: Some(0),
            instruction_pointer: Some(0x1000),
            backtrace: Vec::new(),
        },
        system_env: SystemEnv {
            os_version: "macOS 26.3 (25D125)".into(),
            os_build: 25,
            gpu_adapter: "Apple M1 Pro".into(),
            physical_memory_bytes: 1024,
            process_memory_bytes: 512,
            monitors: Vec::new(),
            primary_dpi: 192,
        },
        state_snapshot: None,
        minidump_filename: None,
    };
    write_report(&reports, &report).unwrap();

    let first = startup_detect::detect_and_advance(&reports, &marker);
    assert_eq!(first.len(), 1, "the first start reports the crash");
    assert_eq!(first[0].summary, "SIGSEGV");
    assert!(marker.exists(), "the first start writes the marker");

    let second = startup_detect::detect_and_advance(&reports, &marker);
    assert!(
        second.is_empty(),
        "the following start reports no crash: {second:?}"
    );
}
