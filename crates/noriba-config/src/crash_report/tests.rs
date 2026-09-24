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
