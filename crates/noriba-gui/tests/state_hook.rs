#![cfg(target_os = "windows")]

use noriba_config::crash_report::*;
use noriba_gui::crash::{CrashConfig, state_hook};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

struct MockSource {
    call_count: Mutex<usize>,
}

impl state_hook::StateSnapshotSource for MockSource {
    fn snapshot(&self, _cfg: &CrashConfig) -> StateSnapshot {
        *self.call_count.lock().unwrap() += 1;
        StateSnapshot {
            project_count: 1,
            session_count: 1,
            sessions: Vec::new(),
            pty_output_tails: HashMap::new(),
            action_history: Vec::new(),
            workspace_summary: WorkspaceSummary {
                project_names: vec!["mock".into()],
                cwd_hashes: Vec::new(),
                active_project: None,
            },
            settings_summary: SettingsSummary {
                font_family: "mock".into(),
                font_size: 12.0,
                cursor_style: "Block".into(),
                color_scheme: "Nord".into(),
                bell_style: "All".into(),
            },
        }
    }
}

static TEST_GUARD: Mutex<()> = Mutex::new(());

#[test]
fn register_then_snapshot_returns_source_value() {
    let _g = TEST_GUARD.lock().unwrap();
    let src: Arc<dyn state_hook::StateSnapshotSource> = Arc::new(MockSource {
        call_count: Mutex::new(0),
    });
    state_hook::register(&src);
    let cfg = CrashConfig::early_default();
    let snap = state_hook::try_snapshot(&cfg).expect("snapshot should return Some");
    assert_eq!(snap.project_count, 1);
}

#[test]
fn snapshot_returns_none_when_arc_dropped() {
    let _g = TEST_GUARD.lock().unwrap();
    {
        let src: Arc<dyn state_hook::StateSnapshotSource> = Arc::new(MockSource {
            call_count: Mutex::new(0),
        });
        state_hook::register(&src);
    }
    // Arc dropped here — the registry's Weak is now dangling.
    let cfg = CrashConfig::early_default();
    let snap = state_hook::try_snapshot(&cfg);
    assert!(snap.is_none());
}
