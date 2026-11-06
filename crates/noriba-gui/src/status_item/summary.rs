//! #144: the cross-project summary the tray icon, tooltip and popup draw (spec §4); #158: its
//! sections and tray state follow the rail (spec §4.5).
//! Pure logic over `AppState` and the live sessions.

use std::collections::HashMap;
use std::time::Instant;

use noriba_gallery::widgets::status_popup::PopupMark;
use noriba_gallery::widgets::{BadgeKind, StatusDot, WaitKind};
use noriba_messaging::mirror::WireStatus;

use crate::os_notify::NotificationText;
use crate::os_notify::text::body_for;
use crate::session::Session;
use crate::state::RunBy;
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::state::run_kind::run_kind;
use crate::widget_tree::elsewhere::{age_text, state_badges};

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
    pub mark: PopupMark,
    /// `"{project} / {terminal}"`.
    pub title: String,
    /// The host of a remote terminal.
    pub host: Option<String>,
    pub detail: Option<String>,
    /// Wait age; wait rows only.
    pub age: Option<String>,
}

/// One section per rail state, in rail order (#158 spec §4.5, #177); each terminal is listed once,
/// in the first section that applies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusSummary {
    /// Permission / Question / Auth waits.
    pub waiting: Vec<StatusRow>,
    /// Error waits, then unread command failures.
    pub error: Vec<StatusRow>,
    pub done: Vec<StatusRow>,
    pub agent_working: Vec<StatusRow>,
    pub agent_standby: Vec<StatusRow>,
    /// Dead, bell and stale terminals, then plain processes.
    pub other: Vec<StatusRow>,
}

/// What the tray icon shows: the rail's state with the rail's priority over all projects
/// (#158 spec §4.5); other rows never change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayState {
    Calm,
    Running,
    Done,
    Error,
    Waiting(usize),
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
    /// Waiting > Error > Done > Running > Calm.
    pub fn tray_state(&self) -> TrayState {
        if !self.waiting.is_empty() {
            TrayState::Waiting(self.waiting.len())
        } else if !self.error.is_empty() {
            TrayState::Error
        } else if !self.done.is_empty() {
            TrayState::Done
        } else if !self.agent_working.is_empty() {
            TrayState::Running
        } else {
            TrayState::Calm
        }
    }

    /// `"noriba"` when calm, else `"noriba — n waiting · e error · d done · m agent working · s agent standby"`
    /// minus the zero parts.
    pub fn tooltip(&self) -> String {
        let parts: Vec<String> = [
            (self.waiting.len(), "waiting"),
            (self.error.len(), "error"),
            (self.done.len(), "done"),
            (self.agent_working.len(), "agent working"),
            (self.agent_standby.len(), "agent standby"),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, name)| format!("{n} {name}"))
        .collect();
        if parts.is_empty() {
            "noriba".to_string()
        } else {
            format!("noriba — {}", parts.join(" · "))
        }
    }

    /// Every row in display order: waiting, error, done, agent working, agent standby, other.
    pub fn rows(&self) -> impl Iterator<Item = &StatusRow> {
        self.waiting
            .iter()
            .chain(&self.error)
            .chain(&self.done)
            .chain(&self.agent_working)
            .chain(&self.agent_standby)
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

/// A row with its wait start (for the oldest-first order) and display order.
type Timed = (Option<Instant>, usize, StatusRow);

/// Oldest wait first, a row without a wait start after them, ties in display order.
fn sorted(mut rows: Vec<Timed>) -> Vec<StatusRow> {
    rows.sort_by(|a, b| match (a.0, b.0) {
        (Some(x), Some(y)) => x.cmp(&y).then(a.1.cmp(&b.1)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.1.cmp(&b.1),
    });
    rows.into_iter().map(|(_, _, r)| r).collect()
}

pub fn build_status_summary(input: &SummaryInput<'_>, now: Instant) -> StatusSummary {
    let state = input.state;
    let mut waiting: Vec<Timed> = Vec::new();
    let mut error: Vec<Timed> = Vec::new();
    let mut done: Vec<Timed> = Vec::new();
    let mut agent_working = Vec::new();
    let mut agent_standby = Vec::new();
    let mut other = Vec::new();
    let mut processes = Vec::new();
    let mut order = 0usize;
    for project in &state.projects {
        for tid in state.terminal_rows(project.id) {
            order += 1;
            let Some((title, host)) = names(state, &project.name, tid) else {
                continue;
            };
            let row = |mark, detail, age| StatusRow {
                tid,
                mark,
                title: title.clone(),
                host: host.clone(),
                detail,
                age,
            };
            let attention = state.attention.get(&tid);
            let wait = attention.and_then(|a| a.wait_kind());
            let since = attention.and_then(|a| a.waiting_since());
            let wait_row = |kind| {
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
                (
                    since,
                    order,
                    row(PopupMark::Dot(StatusDot::for_wait(kind)), Some(detail), age),
                )
            };
            // Each terminal is listed once, in the rail's order:
            // waiting > error > done > agent working > other.
            match wait {
                Some(kind @ (WaitKind::Permission | WaitKind::Question | WaitKind::Auth)) => {
                    waiting.push(wait_row(kind));
                    continue;
                }
                Some(WaitKind::Error) => {
                    error.push(wait_row(WaitKind::Error));
                    continue;
                }
                _ => {}
            }
            if let Some(failure) = state.unread_failures.get(&tid) {
                let detail = format!("exited {}", failure.exit_code);
                error.push((
                    None,
                    order,
                    row(PopupMark::Dot(StatusDot::Failed), Some(detail), None),
                ));
                continue;
            }
            if wait == Some(WaitKind::Done) {
                done.push(wait_row(WaitKind::Done));
                continue;
            }
            let run = run_kind(input.sessions, &state.remote, tid);
            if run == Some(RunBy::Agent) {
                agent_working.push(row(PopupMark::Dot(StatusDot::Running), None, None));
                continue;
            }
            let is_agent_idle = input
                .sessions
                .get(&tid)
                .is_some_and(Session::is_osc7501_idle)
                || state
                    .remote
                    .get(tid)
                    .is_some_and(|r| r.status == WireStatus::AgentIdle);
            if is_agent_idle {
                agent_standby.push(row(PopupMark::Dot(StatusDot::AgentIdle), None, None));
                continue;
            }
            let badges = state_badges(state, tid);
            let badge = if badges.dead {
                Some(BadgeKind::Dead)
            } else if badges.bell {
                Some(BadgeKind::Bell)
            } else if badges.stale {
                Some(BadgeKind::RemoteStale)
            } else {
                None
            };
            if let Some(badge) = badge {
                other.push((badge, order, row(PopupMark::Badge(badge), None, None)));
            } else if run == Some(RunBy::Process) {
                processes.push(row(PopupMark::Dot(StatusDot::Process), None, None));
            }
        }
    }
    // Dead, then bell, then stale, each in display order.
    let rank = |b: &BadgeKind| match b {
        BadgeKind::Dead => 0,
        BadgeKind::Bell => 1,
        _ => 2,
    };
    other.sort_by_key(|(badge, order, _)| (rank(badge), *order));
    let mut other: Vec<StatusRow> = other.into_iter().map(|(_, _, r)| r).collect();
    other.extend(processes);
    StatusSummary {
        waiting: sorted(waiting),
        error: sorted(error),
        done: sorted(done),
        agent_working,
        agent_standby,
        other,
    }
}

#[cfg(test)]
#[path = "summary_tests.rs"]
mod tests;
