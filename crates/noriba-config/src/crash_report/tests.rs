use super::filename::*;
use super::schema::*;
use std::collections::HashMap;

#[test]
fn crash_report_rust_panic_roundtrip() {
    let report = CrashReport {
        schema_version: 1,
        timestamp: "2026-09-24T14:32:11.048Z".to_string(),
        noriba_version: "0.4.8".to_string(),
        rust_toolchain: "1.98.1".to_string(),
        trigger: TriggerKind::RustPanic {
            message: "index out of bounds".to_string(),
            location: Some(PanicLocation {
                file: "foo.rs".into(),
                line: 10,
                column: 5,
            }),
            backtrace: vec![BacktraceFrame {
                index: 0,
                symbol: Some("foo".into()),
                file: None,
                line: None,
            }],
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
        minidump_filename: Some("crash-x.dmp".to_string()),
    };
    let json = serde_json::to_string(&report).unwrap();
    let parsed: CrashReport = serde_json::from_str(&json).unwrap();
    assert_eq!(report, parsed);
}

#[test]
fn crash_report_seh_roundtrip() {
    let report = CrashReport {
        schema_version: 1,
        timestamp: "2026-09-24T14:32:11.048Z".to_string(),
        noriba_version: "0.4.8".to_string(),
        rust_toolchain: "1.98.1".to_string(),
        trigger: TriggerKind::SehException {
            exception_code: 0xC0000005,
            exception_name: "EXCEPTION_ACCESS_VIOLATION".to_string(),
            fault_address: Some(0xDEADBEEF),
            instruction_pointer: 0x7FF6_1234_5678,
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
    let json = serde_json::to_string(&report).unwrap();
    let parsed: CrashReport = serde_json::from_str(&json).unwrap();
    assert_eq!(report, parsed);
}

#[test]
fn action_kind_all_variants_roundtrip() {
    for kind in [
        ActionKind::KeyDown { vk: 65 },
        ActionKind::Click {
            widget_id: "SidebarProject".into(),
        },
        ActionKind::ModalOpen {
            modal_kind: "NewProject".into(),
        },
        ActionKind::ModalClose,
        ActionKind::TerminalSwitch {
            tid: "tid-1".into(),
        },
        ActionKind::ProjectSwitch {
            pid: "pid-1".into(),
        },
        ActionKind::Dispatch {
            action_variant: "NewTerminal(PowerShell7)".into(),
        },
    ] {
        let json = serde_json::to_string(&kind).unwrap();
        let parsed: ActionKind = serde_json::from_str(&json).unwrap();
        assert_eq!(kind, parsed);
    }
}

#[test]
fn state_snapshot_populated_roundtrip() {
    let mut tails = HashMap::new();
    tails.insert("tid-1".to_string(), vec!["line1".into(), "line2".into()]);
    let snap = StateSnapshot {
        project_count: 2,
        session_count: 3,
        sessions: vec![SessionSnapshot {
            session_id: "tid-1".into(),
            name: "bash".into(),
            shell: "WSL (Ubuntu)".into(),
            status: "Alive".into(),
            project_id: "pid-1".into(),
        }],
        pty_output_tails: tails,
        action_history: vec![ActionEvent {
            timestamp_offset_ms: 100,
            kind: ActionKind::KeyDown { vk: 65 },
        }],
        workspace_summary: WorkspaceSummary {
            project_names: vec!["p1".into()],
            cwd_hashes: vec!["hash1".into()],
            active_project: Some("pid-1".into()),
        },
        settings_summary: SettingsSummary {
            font_family: "JetBrains Mono".into(),
            font_size: 14.0,
            cursor_style: "Block".into(),
            color_scheme: "Nord".into(),
            bell_style: "All".into(),
        },
    };
    let json = serde_json::to_string(&snap).unwrap();
    let parsed: StateSnapshot = serde_json::from_str(&json).unwrap();
    assert_eq!(snap, parsed);
}

#[test]
fn filename_roundtrip_millisecond_precision() {
    let ts = "2026-09-24T14:32:11.048Z";
    let filename_body = timestamp_iso_to_filename(ts);
    assert_eq!(filename_body, "2026-09-24T14-32-11-048Z");
    let back = filename_to_timestamp_iso(&filename_body).unwrap();
    assert_eq!(back, ts);
}

#[test]
fn iso8601_format_from_systemtime_utc() {
    use std::time::{Duration, UNIX_EPOCH};
    // 2026-09-24T14:32:11.048Z = 1790260331 sec + 48 ms
    let t = UNIX_EPOCH + Duration::from_millis(1_790_260_331_048);
    assert_eq!(format_iso8601(t), "2026-09-24T14:32:11.048Z");
}

#[test]
fn parse_iso8601_roundtrip() {
    let iso = "2026-09-24T14:32:11.048Z";
    let t = parse_iso8601(iso).unwrap();
    assert_eq!(format_iso8601(t), iso);
}

#[test]
fn parse_iso8601_missing_millis_defaults_to_000() {
    let iso = "2026-09-24T14:32:11Z";
    let t = parse_iso8601(iso).unwrap();
    assert_eq!(format_iso8601(t), "2026-09-24T14:32:11.000Z");
}

#[test]
fn parse_iso8601_garbage_returns_none() {
    assert!(parse_iso8601("").is_none());
    assert!(parse_iso8601("not-a-date").is_none());
    assert!(parse_iso8601("2026-99-99T99:99:99.999Z").is_none()); // invalid month
}

#[test]
fn filename_to_timestamp_missing_z_returns_none() {
    assert!(filename_to_timestamp_iso("2026-09-24T14-32-11-048").is_none());
}

use super::rotation::*;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

fn pair(secs_since_epoch: u64) -> CrashPair {
    CrashPair {
        timestamp: UNIX_EPOCH + Duration::from_secs(secs_since_epoch),
        json_path: PathBuf::from(format!("crash-{secs_since_epoch}.json")),
        dmp_path: Some(PathBuf::from(format!("crash-{secs_since_epoch}.dmp"))),
    }
}

#[test]
fn rotation_keeps_newest_when_over_cap() {
    let pairs = vec![pair(100), pair(200), pair(300), pair(400), pair(500)];
    let (keep, drop) = compute_rotation(pairs, 3);
    assert_eq!(keep.len(), 3);
    assert_eq!(drop.len(), 2);
    // keep = newest 3 (500, 400, 300)
    assert_eq!(keep[0].timestamp, UNIX_EPOCH + Duration::from_secs(500));
    assert_eq!(keep[1].timestamp, UNIX_EPOCH + Duration::from_secs(400));
    assert_eq!(keep[2].timestamp, UNIX_EPOCH + Duration::from_secs(300));
    // drop = oldest 2 (200, 100)
    assert_eq!(drop[0].timestamp, UNIX_EPOCH + Duration::from_secs(200));
    assert_eq!(drop[1].timestamp, UNIX_EPOCH + Duration::from_secs(100));
}

#[test]
fn rotation_keeps_all_when_under_cap() {
    let pairs = vec![pair(100), pair(200)];
    let (keep, drop) = compute_rotation(pairs, 5);
    assert_eq!(keep.len(), 2);
    assert!(drop.is_empty());
}

#[test]
fn rotation_retention_zero_drops_all() {
    let pairs = vec![pair(100), pair(200), pair(300)];
    let (keep, drop) = compute_rotation(pairs, 0);
    assert!(keep.is_empty());
    assert_eq!(drop.len(), 3);
}

#[test]
fn rotation_empty_input_yields_empty_output() {
    let (keep, drop) = compute_rotation(Vec::<CrashPair>::new(), 20);
    assert!(keep.is_empty());
    assert!(drop.is_empty());
}

#[test]
fn rotation_exact_cap_keeps_all() {
    let pairs = vec![pair(100), pair(200), pair(300)];
    let (keep, drop) = compute_rotation(pairs, 3);
    assert_eq!(keep.len(), 3);
    assert!(drop.is_empty());
}
