//! `AppSharedState`: the read-only crash-report snapshot source, split out of
//! `lifecycle.rs` in v0.5.0-mac.5b.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use noriba_config::crash_report::{
    SessionSnapshot, SettingsSummary, StateSnapshot, WorkspaceSummary,
};

use crate::crash::CrashConfig;
use crate::crash::action_history::ActionHistoryRing;
use crate::crash::state_hook::StateSnapshotSource;
use crate::state::ids::TerminalId;
use crate::state::project::TerminalStatus;
use crate::state::session_status::SessionStatus;
use crate::state::shell_choice::shell_display_name;

use super::super::App;

/// v0.4.8: read-only snapshot of `App` state shared with the panic hook /
/// SEH filter via `crash::state_hook::register`. Captured once at
/// `App::new` time (opt-in only) — sessions/settings changes made after
/// startup are NOT reflected, except for `action_history`, which is a
/// shared `Arc<ActionHistoryRing>` still being pushed to live by
/// `App`'s own copy. This is a documented v0.4.8 MVP limitation, not a
/// bug: a crashing process's state at startup is still far more useful
/// for postmortem triage than no state at all.
pub(crate) struct AppSharedState {
    inner: Mutex<AppSnapshotInner>,
}

struct AppSnapshotInner {
    sessions_meta: Vec<SessionMeta>,
    action_history: Arc<ActionHistoryRing>,
    output_tails: HashMap<TerminalId, Arc<Mutex<VecDeque<String>>>>,
    workspace_summary: WorkspaceSummary,
    settings_summary: SettingsSummary,
}

#[derive(Clone)]
struct SessionMeta {
    session_id: String,
    name: String,
    shell: String,
    status: String,
    project_id: String,
}

impl AppSharedState {
    pub(crate) fn new(app: &App) -> Self {
        let mut sessions_meta = Vec::new();
        let mut output_tails = HashMap::new();
        for project in &app.state.projects {
            let project_id = project.id.into_uuid().to_string();
            for spec in &project.terminals {
                let session = app.sessions.get(&spec.id);
                let status = match spec.status {
                    TerminalStatus::Dead { .. } => "Dead".to_string(),
                    TerminalStatus::Alive => match session.map(|s| s.status()) {
                        Some(SessionStatus::Running { .. }) => "Running".to_string(),
                        Some(SessionStatus::Idle) => "Idle".to_string(),
                        Some(SessionStatus::Finished { .. }) => "Finished".to_string(),
                        Some(SessionStatus::Unknown) | None => "Unknown".to_string(),
                    },
                };
                sessions_meta.push(SessionMeta {
                    session_id: spec.id.into_uuid().to_string(),
                    name: spec.display_name(),
                    shell: shell_display_name(&spec.shell),
                    status,
                    project_id: project_id.clone(),
                });
                if let Some(tail) = session.and_then(|s| s.output_tail.clone()) {
                    output_tails.insert(spec.id, tail);
                }
            }
        }

        let project_names: Vec<String> =
            app.state.projects.iter().map(|p| p.name.clone()).collect();
        let cwd_hashes: Vec<String> = app
            .state
            .projects
            .iter()
            .flat_map(|p| p.terminals.iter())
            .filter_map(|t| t.cwd.as_ref())
            // v0.4.8: full SHA-256 hashing would pull in a new `sha2`
            // dependency, which is out of scope for this feature — the
            // cwd's byte length is used as a privacy-safe stand-in
            // fingerprint instead (spec §3.1 asks only for a non-leaking
            // signal, not cryptographic hashing).
            .map(|cwd| format!("len={}", cwd.as_os_str().len()))
            .collect();

        let workspace_summary = WorkspaceSummary {
            project_names,
            cwd_hashes,
            active_project: app.state.active_project.map(|p| p.into_uuid().to_string()),
        };

        let settings_summary = SettingsSummary {
            font_family: app.settings.terminal.font.family.clone(),
            font_size: app.settings.terminal.font.size,
            cursor_style: format!("{:?}", app.settings.terminal.cursor.style),
            color_scheme: app.settings.terminal.color_scheme.clone(),
            bell_style: format!("{:?}", app.settings.terminal.bell),
        };

        Self {
            inner: Mutex::new(AppSnapshotInner {
                sessions_meta,
                action_history: app.action_history.clone(),
                output_tails,
                workspace_summary,
                settings_summary,
            }),
        }
    }
}

impl StateSnapshotSource for AppSharedState {
    fn snapshot(&self, cfg: &CrashConfig) -> StateSnapshot {
        // Poison-tolerant: this runs from a panic hook, so a lock poisoned
        // by the very panic being handled (e.g. a prior panic while holding
        // `output_tails`' lock) must not re-panic and abort the process
        // (v0.4.8 final review, I2).
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        StateSnapshot {
            project_count: inner.workspace_summary.project_names.len(),
            session_count: inner.sessions_meta.len(),
            sessions: inner
                .sessions_meta
                .iter()
                .map(|m| SessionSnapshot {
                    session_id: m.session_id.clone(),
                    name: m.name.clone(),
                    shell: m.shell.clone(),
                    status: m.status.clone(),
                    project_id: m.project_id.clone(),
                })
                .collect(),
            pty_output_tails: if cfg.include_pty_output {
                inner
                    .output_tails
                    .iter()
                    .map(|(tid, buf)| {
                        (
                            tid.into_uuid().to_string(),
                            buf.lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .iter()
                                .cloned()
                                .collect(),
                        )
                    })
                    .collect()
            } else {
                HashMap::new()
            },
            action_history: if cfg.include_action_history {
                inner.action_history.drain_snapshot()
            } else {
                Vec::new()
            },
            workspace_summary: inner.workspace_summary.clone(),
            settings_summary: inner.settings_summary.clone(),
        }
    }
}
