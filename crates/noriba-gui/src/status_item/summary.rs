//! #144: the cross-project summary the tray icon, tooltip and popup draw (spec §4).
//! Pure logic over `AppState` and the live sessions.

use std::collections::HashMap;
use std::time::Instant;

use noriba_gallery::widgets::BadgeKind;

use crate::os_notify::NotificationText;
use crate::os_notify::text::body_for;
use crate::session::Session;
use crate::state::RunBy;
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::state::run_kind::run_kind;
use crate::widget_tree::elsewhere::{NotableKind, age_text, notable_kind, state_badges};

pub struct SummaryInput<'a> {
    pub state: &'a AppState,
    pub sessions: &'a HashMap<TerminalId, Session>,
    /// `App::last_wait_text`: the agent's text of each local wait.
    pub wait_texts: &'a HashMap<TerminalId, String>,
    pub hide_body: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StatusRow {
    pub tid: TerminalId,
    pub badge: BadgeKind,
    /// `"{project} / {terminal}"`.
    pub title: String,
    /// The host of a remote terminal.
    pub host: Option<String>,
    pub detail: Option<String>,
    /// Wait age; needs-you rows only.
    pub age: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusSummary {
    pub needs_you: Vec<StatusRow>,
    pub agent_working: Vec<StatusRow>,
    pub other: Vec<StatusRow>,
}

/// What the tray icon shows (spec §4.2); other rows never change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayState {
    Calm,
    Working,
    NeedsYou(usize),
}

/// The badge number: `"1"`…`"9"`, `"9+"` from ten on.
pub fn count_label(n: usize) -> String {
    if n >= 10 {
        "9+".to_string()
    } else {
        n.to_string()
    }
}

impl StatusSummary {
    pub fn tray_state(&self) -> TrayState {
        if !self.needs_you.is_empty() {
            TrayState::NeedsYou(self.needs_you.len())
        } else if !self.agent_working.is_empty() {
            TrayState::Working
        } else {
            TrayState::Calm
        }
    }

    /// `"noriba"` when calm, else `"noriba — {n} need you · {m} agent working"` minus a zero part.
    pub fn tooltip(&self) -> String {
        let mut parts = Vec::new();
        if !self.needs_you.is_empty() {
            parts.push(format!("{} need you", self.needs_you.len()));
        }
        if !self.agent_working.is_empty() {
            parts.push(format!("{} agent working", self.agent_working.len()));
        }
        if parts.is_empty() {
            "noriba".to_string()
        } else {
            format!("noriba — {}", parts.join(" · "))
        }
    }

    /// Every row in display order: needs you, agent working, other.
    pub fn rows(&self) -> impl Iterator<Item = &StatusRow> {
        self.needs_you
            .iter()
            .chain(&self.agent_working)
            .chain(&self.other)
    }
}

/// `"{project} / {terminal}"` and the remote host of `tid`; `None` for an unknown terminal.
fn names(state: &AppState, project: &str, tid: TerminalId) -> Option<(String, Option<String>)> {
    if let Some(spec) = state.find_terminal(tid) {
        return Some((format!("{project} / {}", spec.display_name()), None));
    }
    let remote = state.remote.get(tid)?;
    Some((
        format!("{project} / {}", remote.name),
        Some(remote.host.clone()),
    ))
}

pub fn build_status_summary(input: &SummaryInput<'_>, now: Instant) -> StatusSummary {
    let state = input.state;
    // (since, order, row): needs-you rows sort oldest first, a wait without `since` last.
    let mut waits: Vec<(Option<Instant>, usize, StatusRow)> = Vec::new();
    let mut failed_etc: Vec<(NotableKind, usize, StatusRow)> = Vec::new();
    let mut agent_working = Vec::new();
    let mut processes = Vec::new();
    let mut order = 0usize;
    for project in &state.projects {
        for tid in state.terminal_rows(project.id) {
            order += 1;
            let Some((title, host)) = names(state, &project.name, tid) else {
                continue;
            };
            let row = |badge, detail, age| StatusRow {
                tid,
                badge,
                title: title.clone(),
                host: host.clone(),
                detail,
                age,
            };
            let attention = state.attention.get(&tid);
            let waiting = attention.and_then(|a| a.wait_kind());
            if let Some(kind) = waiting {
                let since = attention.and_then(|a| a.waiting_since());
                let text = match state.remote.get(tid) {
                    Some(remote) if state.find_terminal(tid).is_none() => remote.wait_text.clone(),
                    _ => input.wait_texts.get(&tid).cloned(),
                }
                .map(|body| NotificationText {
                    title: None,
                    body: Some(body),
                });
                let detail = body_for(text.as_ref(), Some(kind), input.hide_body);
                let age = since.map(|s| age_text(now.saturating_duration_since(s)));
                waits.push((
                    since,
                    order,
                    row(BadgeKind::for_wait(kind), Some(detail), age),
                ));
                continue;
            }
            let badges = state_badges(state, tid);
            let mut listed = false;
            // Waiting was handled above, so a notable kind here is failed / dead / bell / stale.
            if let Some(kind) = notable_kind(&badges) {
                let (badge, detail) = match kind {
                    NotableKind::Failed => (
                        BadgeKind::Failed,
                        state
                            .unread_failures
                            .get(&tid)
                            .map(|f| format!("exited {}", f.exit_code)),
                    ),
                    NotableKind::Dead => (BadgeKind::Dead, None),
                    NotableKind::Bell => (BadgeKind::Bell, None),
                    NotableKind::Stale | NotableKind::Waiting => (BadgeKind::RemoteStale, None),
                };
                failed_etc.push((kind, order, row(badge, detail, None)));
                listed = true;
            }
            match run_kind(input.sessions, &state.remote, tid) {
                Some(RunBy::Agent) => agent_working.push(row(BadgeKind::Running, None, None)),
                // A process already listed as failed / dead / bell / stale is not listed twice.
                Some(RunBy::Process) if !listed => {
                    processes.push(row(BadgeKind::Process, None, None));
                }
                _ => {}
            }
        }
    }
    waits.sort_by(|a, b| match (a.0, b.0) {
        (Some(x), Some(y)) => x.cmp(&y).then(a.1.cmp(&b.1)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.1.cmp(&b.1),
    });
    failed_etc.sort_by_key(|(kind, order, _)| (*kind, *order));
    let mut other: Vec<StatusRow> = failed_etc.into_iter().map(|(_, _, r)| r).collect();
    other.extend(processes);
    StatusSummary {
        needs_you: waits.into_iter().map(|(_, _, r)| r).collect(),
        agent_working,
        other,
    }
}

#[cfg(test)]
#[path = "summary_tests.rs"]
mod tests;
