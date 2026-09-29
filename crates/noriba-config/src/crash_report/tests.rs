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

mod io {
    use crate::crash_report::io::*;
    use crate::crash_report::schema::*;
    use tempfile::TempDir;

    fn fake_report(ts: &str) -> CrashReport {
        CrashReport {
            schema_version: 1,
            timestamp: ts.to_string(),
            noriba_version: "0.4.8".into(),
            rust_toolchain: "1.98.1".into(),
            trigger: TriggerKind::RustPanic {
                message: "x".into(),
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
        }
    }

    #[test]
    fn write_then_read_roundtrip() {
        let dir = TempDir::new().unwrap();
        let report = fake_report("2026-09-24T14:32:11.048Z");
        let path = write_report(dir.path(), &report).unwrap();
        assert!(path.exists());
        let back = read_report(&path).unwrap();
        assert_eq!(report, back);
    }

    #[test]
    fn list_pairs_finds_json_dmp_pairs() {
        let dir = TempDir::new().unwrap();
        let r1 = fake_report("2026-09-24T14:32:11.048Z");
        let r2 = fake_report("2026-09-23T08:15:02.000Z");
        write_report(dir.path(), &r1).unwrap();
        write_report(dir.path(), &r2).unwrap();
        // Fake a dmp file for r1
        std::fs::write(
            dir.path().join("crash-2026-09-24T14-32-11-048Z.dmp"),
            b"MDMPfake",
        )
        .unwrap();
        let pairs = list_pairs(dir.path()).unwrap();
        assert_eq!(pairs.len(), 2);
        // The one with dmp gets dmp_path Some
        let r1_pair = pairs
            .iter()
            .find(|p| {
                p.timestamp
                    == crate::crash_report::parse_iso8601("2026-09-24T14:32:11.048Z").unwrap()
            })
            .unwrap();
        assert!(r1_pair.dmp_path.is_some());
        let r2_pair = pairs
            .iter()
            .find(|p| {
                p.timestamp
                    == crate::crash_report::parse_iso8601("2026-09-23T08:15:02.000Z").unwrap()
            })
            .unwrap();
        assert!(r2_pair.dmp_path.is_none());
    }

    #[test]
    fn list_pairs_skips_non_crash_files() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("random.txt"), b"hello").unwrap();
        std::fs::write(dir.path().join("crash-bogus.json"), b"not json").unwrap();
        let r = fake_report("2026-09-24T14:32:11.048Z");
        write_report(dir.path(), &r).unwrap();
        let pairs = list_pairs(dir.path()).unwrap();
        assert_eq!(pairs.len(), 1);
    }

    #[test]
    fn list_pairs_skips_orphan_dmp_without_json() {
        // pair with one side missing: only .json is eligible for list_pairs, orphan .dmp is excluded
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("crash-orphan.dmp"), b"MDMPfake").unwrap();
        let pairs = list_pairs(dir.path()).unwrap();
        assert!(pairs.is_empty());
    }

    #[test]
    fn read_report_returns_err_on_corrupt_json() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("crash-2026-09-24T14-32-11-048Z.json");
        std::fs::write(&path, b"{not valid json").unwrap();
        assert!(read_report(&path).is_err());
    }
}

#[test]
fn signal_trigger_roundtrip() {
    for trigger in [
        TriggerKind::Signal {
            signal: 11,
            signal_name: "SIGSEGV".into(),
            fault_address: Some(0),
            instruction_pointer: Some(0x1_0000_4000),
            backtrace: Vec::new(),
        },
        TriggerKind::Signal {
            signal: 6,
            signal_name: "SIGABRT".into(),
            fault_address: None,
            instruction_pointer: None,
            backtrace: Vec::new(),
        },
    ] {
        let json = serde_json::to_string(&trigger).unwrap();
        assert!(json.contains(r#""kind":"signal""#), "got: {json}");
        let parsed: TriggerKind = serde_json::from_str(&json).unwrap();
        assert_eq!(trigger, parsed);
    }
}

/// Task 8's signal handler hand-writes this exact shape (no serde in a
/// signal handler); pin that it parses.
#[test]
fn signal_trigger_parses_from_a_hand_written_literal() {
    let json = r#"{"kind":"signal","signal":10,"signal_name":"SIGBUS","fault_address":4096,"instruction_pointer":null,"backtrace":[]}"#;
    let parsed: TriggerKind = serde_json::from_str(json).unwrap();
    assert_eq!(
        parsed,
        TriggerKind::Signal {
            signal: 10,
            signal_name: "SIGBUS".into(),
            fault_address: Some(4096),
            instruction_pointer: None,
            backtrace: Vec::new(),
        }
    );
}

#[test]
fn format_iso8601_fixed_matches_format_iso8601() {
    use std::time::{Duration, UNIX_EPOCH};
    for (secs, ms) in [
        (0u64, 0u32),
        (1_790_260_331, 48),
        (951_782_400, 999), // 2000-02-29T00:00:00.999Z (leap day)
        (4_102_444_799, 1), // 2099-12-31T23:59:59.001Z
        (1_234_567_890, 500),
    ] {
        let t = UNIX_EPOCH + Duration::from_millis(secs * 1000 + ms as u64);
        let expected = format_iso8601(t);
        let got = format_iso8601_fixed(secs, ms);
        assert_eq!(std::str::from_utf8(&got).unwrap(), expected);
        assert_eq!(got.len(), ISO8601_LEN);
    }
}

#[test]
fn filename_body_fixed_matches_timestamp_iso_to_filename() {
    let iso = format_iso8601_fixed(1_790_260_331, 48);
    let body = filename_body_fixed(&iso);
    let expected = timestamp_iso_to_filename(std::str::from_utf8(&iso).unwrap());
    assert_eq!(std::str::from_utf8(&body).unwrap(), expected);
    assert_eq!(&body, b"2026-09-24T14-32-11-048Z");
}
