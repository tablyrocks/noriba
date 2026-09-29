#![cfg(target_os = "macos")]

use noriba_config::crash_report::{TriggerKind, read_report};
use noriba_gui::crash::{CrashConfig, writer};
use tempfile::TempDir;

/// Spec §3-3: the macOS panic report carries a real `SystemEnv` instead of
/// the mac.4 "n/a" placeholder, and never names a minidump.
#[test]
fn panic_report_carries_a_real_macos_system_env() {
    let dir = TempDir::new().unwrap();
    let cfg = CrashConfig {
        reports_dir: dir.path().to_path_buf(),
        ..CrashConfig::early_default()
    };
    let trigger = TriggerKind::RustPanic {
        message: "test panic".into(),
        location: None,
        backtrace: Vec::new(),
    };
    let path = writer::write_crash_report(&cfg, trigger, None).unwrap();
    let report = read_report(&path).unwrap();
    assert!(
        report.system_env.os_version.starts_with("macOS "),
        "{}",
        report.system_env.os_version
    );
    assert!(report.system_env.os_build >= 20);
    assert!(report.system_env.physical_memory_bytes > 0);
    assert!(report.system_env.process_memory_bytes > 0);
    assert!(report.minidump_filename.is_none());
    assert!(!path.with_extension("dmp").exists());
}
