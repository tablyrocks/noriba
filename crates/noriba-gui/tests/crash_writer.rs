#![cfg(target_os = "windows")]

use noriba_config::crash_report::*;
use noriba_gui::crash::{CrashConfig, WriterError, writer};
use tempfile::TempDir;

fn cfg_for(dir: &std::path::Path) -> CrashConfig {
    let mut c = CrashConfig::early_default();
    c.reports_dir = dir.to_path_buf();
    c
}

#[test]
fn writer_produces_json_and_dmp_pair_for_panic() {
    let dir = TempDir::new().unwrap();
    let cfg = cfg_for(dir.path());
    let trigger = TriggerKind::RustPanic {
        message: "test panic".into(),
        location: None,
        backtrace: Vec::new(),
    };
    let path = writer::write_crash_report(&cfg, trigger, None).unwrap();
    assert!(path.exists());
    let dmp_path = path.with_extension("dmp");
    assert!(dmp_path.exists(), "expected paired .dmp at {:?}", dmp_path);
    let report = noriba_config::crash_report::read_report(&path).unwrap();
    assert!(matches!(report.trigger, TriggerKind::RustPanic { .. }));
    assert_eq!(
        report.minidump_filename,
        Some(dmp_path.file_name().unwrap().to_string_lossy().to_string())
    );
}

#[test]
fn writer_disabled_returns_err_disabled() {
    let dir = TempDir::new().unwrap();
    let mut cfg = cfg_for(dir.path());
    cfg.enabled = false;
    let trigger = TriggerKind::RustPanic {
        message: "x".into(),
        location: None,
        backtrace: Vec::new(),
    };
    match writer::write_crash_report(&cfg, trigger, None) {
        Err(WriterError::Disabled) => {}
        other => panic!("expected Disabled, got {other:?}"),
    }
}

#[test]
fn writer_generate_minidump_false_leaves_minidump_none() {
    let dir = TempDir::new().unwrap();
    let mut cfg = cfg_for(dir.path());
    cfg.generate_minidump = false;
    let trigger = TriggerKind::RustPanic {
        message: "x".into(),
        location: None,
        backtrace: Vec::new(),
    };
    let path = writer::write_crash_report(&cfg, trigger, None).unwrap();
    let report = noriba_config::crash_report::read_report(&path).unwrap();
    assert!(report.minidump_filename.is_none());
    assert!(!path.with_extension("dmp").exists());
}

#[test]
fn writer_rotation_deletes_oldest_pair_over_cap() {
    let dir = TempDir::new().unwrap();
    let mut cfg = cfg_for(dir.path());
    cfg.retention_count = 2;
    for _ in 0..3 {
        let trigger = TriggerKind::RustPanic {
            message: "x".into(),
            location: None,
            backtrace: Vec::new(),
        };
        writer::write_crash_report(&cfg, trigger, None).unwrap();
        // give the FS distinct mtimes / distinct ISO timestamps (ms precision)
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let pairs = noriba_config::crash_report::list_pairs(dir.path()).unwrap();
    assert_eq!(pairs.len(), 2, "expected rotation to keep only 2 pairs");
}

#[test]
fn writer_state_snapshot_null_when_no_hook_registered() {
    let dir = TempDir::new().unwrap();
    let mut cfg = cfg_for(dir.path());
    cfg.include_action_history = true;
    let trigger = TriggerKind::RustPanic {
        message: "x".into(),
        location: None,
        backtrace: Vec::new(),
    };
    let path = writer::write_crash_report(&cfg, trigger, None).unwrap();
    let report = noriba_config::crash_report::read_report(&path).unwrap();
    // Even with opt-in true, no hook registered -> snapshot is None
    assert!(report.state_snapshot.is_none());
}
