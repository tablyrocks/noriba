//! Post-pass over a freshly built widget tree: fills the badge / status flags
//! that live on `Session`, the attention map, the messaging hosts and the
//! remote hub rather than on `AppState` (split out of `render.rs`).

use std::collections::HashMap;
use std::time::Instant;

use super::App;
use crate::attention::Attention;
use crate::messaging::{TerminalMessagingInfo, header_status_label, remote_status_label};
use crate::session::Session;
use crate::state::RunBy;
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::state::remote::{RemoteHub, RemotePeer};
use crate::state::run_kind::run_kind;
use crate::state::session_status::{SessionStatus, main_terminal_status_label};
use crate::widget_tree::{WidgetNode, WidgetTree};
use noriba_gallery::widgets::{BadgeKind, WaitKind};
use noriba_messaging::mirror::WireStatus;

/// #177: a row or card appeals whenever it has a waiting status or an agent is running.
/// Active-terminal focus suppression is removed so that running and waiting appeal always.
pub(crate) fn row_appeals(is_waiting: bool, is_running: bool) -> bool {
    is_waiting || is_running
}

/// #144: who runs in `tid`, unless it waits for the user (a wait hides the running badge).
fn run_kind_without_attention(
    attention: &HashMap<TerminalId, Attention>,
    sessions: &HashMap<TerminalId, Session>,
    remote: &RemoteHub,
    tid: TerminalId,
) -> Option<RunBy> {
    if attention.contains_key(&tid) {
        return None;
    }
    run_kind(sessions, remote, tid)
}

/// v0.4.6: fills `TerminalRow::is_running`, `PreviewCardLayout::is_running`,
/// `is_process` (#144: `is_running` is agent work only), the rail tiles' running dot (v0.5.16, from `state.terminal_rows`)
/// and `MainTerminalContainer::status_label` from live `Session::status()`.
/// `build_widget_tree` only sees `AppState` (see its module docs), and
/// `SessionStatus` lives on `Session` instead — owned separately by `App` —
/// so this runs as a short post-pass right after the tree is built,
/// mirroring how `resize_all_project_sessions_to_layout` also mutates live
/// state from the freshly built tree.
pub(super) fn apply_session_badges(
    tree: &mut WidgetTree,
    state: &AppState,
    sessions: &HashMap<TerminalId, Session>,
    attention: &HashMap<TerminalId, Attention>,
    messaging: &HashMap<crate::state::ids::ProjectId, crate::messaging::MessagingHost>,
    remote: &RemoteHub,
) {
    let now = Instant::now();
    for node in &mut tree.nodes {
        match node {
            WidgetNode::Sidebar {
                tiles,
                current,
                elsewhere,
                ..
            } => {
                for tile in tiles {
                    let mut waiting = 0;
                    let mut errors = 0;
                    let mut done = 0;
                    let mut is_running = false;
                    let mut is_agent_idle = false;
                    let mut is_process = false;
                    let mut appeal = false;
                    for tid in state.terminal_rows(tile.pid) {
                        let attn = attention.get(&tid);
                        let wait_kind = attn.and_then(Attention::wait_kind);
                        if let Some(kind) = wait_kind {
                            match kind {
                                WaitKind::Permission | WaitKind::Question | WaitKind::Auth => {
                                    waiting += 1;
                                }
                                WaitKind::Done => done += 1,
                                WaitKind::Error => errors += 1,
                            }
                        }
                        if state.unread_failures.contains_key(&tid)
                            && !matches!(wait_kind, Some(WaitKind::Error))
                        {
                            errors += 1;
                        }
                        let mut term_running = false;
                        if attn.is_none() {
                            match run_kind(sessions, remote, tid) {
                                Some(RunBy::Agent) => {
                                    is_running = true;
                                    term_running = true;
                                }
                                Some(RunBy::Process) => is_process = true,
                                None => {}
                            }
                        }
                        is_agent_idle |= sessions.get(&tid).is_some_and(Session::is_osc7501_idle)
                            || remote
                                .get(tid)
                                .is_some_and(|r| r.status == WireStatus::AgentIdle);
                        appeal |= row_appeals(wait_kind.is_some(), term_running);
                    }
                    tile.waiting = waiting;
                    tile.errors = errors;
                    tile.done = done;
                    tile.running = is_running;
                    tile.agent_idle = is_agent_idle;
                    tile.process = is_process;
                    tile.appeal = appeal;
                }
                for terminal in current.iter_mut().chain(elsewhere.iter_mut()) {
                    let attn = attention.get(&terminal.tid);
                    let wait_kind = attn.and_then(Attention::wait_kind);
                    terminal.attention = wait_kind;
                    terminal.is_waiting = wait_kind.is_some();
                    let by = run_kind_without_attention(attention, sessions, remote, terminal.tid);
                    terminal.is_running = by == Some(RunBy::Agent);
                    terminal.is_process = by == Some(RunBy::Process);
                    terminal.is_agent_idle = sessions
                        .get(&terminal.tid)
                        .is_some_and(Session::is_osc7501_idle)
                        || remote
                            .get(terminal.tid)
                            .is_some_and(|r| r.status == WireStatus::AgentIdle);
                    terminal.appeal = row_appeals(wait_kind.is_some(), terminal.is_running);
                    terminal.messaging_badge = crate::messaging::info_for(messaging, terminal.tid)
                        .map(TerminalMessagingInfo::badge_kind);
                }
            }
            WidgetNode::PreviewCarousel { cards, drag, .. } => {
                for card in cards.iter_mut().chain(drag.as_mut().map(|d| &mut d.card)) {
                    let attn = attention.get(&card.tid);
                    let wait_kind = attn.and_then(Attention::wait_kind);
                    card.attention = wait_kind;
                    card.is_waiting = wait_kind.is_some();
                    card.messaging_badge = crate::messaging::info_for(messaging, card.tid)
                        .map(TerminalMessagingInfo::badge_kind);
                    let by = run_kind_without_attention(attention, sessions, remote, card.tid);
                    card.is_running = by == Some(RunBy::Agent);
                    card.is_process = by == Some(RunBy::Process);
                    card.is_agent_idle = sessions
                        .get(&card.tid)
                        .is_some_and(Session::is_osc7501_idle)
                        || remote
                            .get(card.tid)
                            .is_some_and(|r| r.status == WireStatus::AgentIdle);
                    card.appeal = row_appeals(wait_kind.is_some(), card.is_running);
                }
            }
            WidgetNode::MainTerminalContainer {
                active_terminal,
                status_label,
                ..
            } => {
                *status_label = active_terminal.and_then(|tid| {
                    // #213: a link-refusal notice outranks the normal label.
                    if let Some(text) = state.notice_text_at(now) {
                        return Some(noriba_gallery::widgets::StatusLabel::plain(
                            text,
                            noriba_gallery::widgets::StatusTone::Failed,
                        ));
                    }
                    // #213: a dead terminal keeps its session entry, so its
                    // last session status must not replace the dead reason.
                    if let Some(dead) = crate::widget_tree::build::dead_status_label(state) {
                        return Some(dead);
                    }
                    if !sessions.contains_key(&tid)
                        && let Some(r) = remote.get(tid)
                    {
                        let accepts = remote.peer(&r.peer).is_some_and(RemotePeer::accepts_input);
                        return Some(remote_status_label(r, accepts, now));
                    }
                    let session_label = {
                        let session_status = sessions
                            .get(&tid)
                            .map(Session::status)
                            .unwrap_or(&SessionStatus::Idle);
                        let attn = attention.get(&tid);
                        let waiting_since = attn.and_then(Attention::waiting_since);
                        let wait_kind = attn.and_then(Attention::header_wait_kind);
                        let agent_idle = sessions.get(&tid).is_some_and(Session::is_osc7501_idle);
                        main_terminal_status_label(
                            session_status,
                            run_kind(sessions, remote, tid),
                            waiting_since,
                            wait_kind,
                            agent_idle,
                            now,
                        )
                    };
                    header_status_label(session_label, crate::messaging::info_for(messaging, tid))
                });
            }
            _ => {}
        }
    }
}

impl App {
    /// #438: while deliveries of a local terminal wait for the person's input,
    /// its sidebar row and preview card carry `MsgHeld`, and the header of the
    /// active one gets the count. Runs after `apply_session_badges`, which does
    /// not see the delivery queues. Only a count leaves the queue.
    pub(super) fn mark_held_deliveries(&self, tree: &mut WidgetTree) {
        let now = Instant::now();
        let held = |tid| self.held_deliveries(tid, now);
        for node in &mut tree.nodes {
            match node {
                WidgetNode::Sidebar {
                    current, elsewhere, ..
                } => {
                    for row in current.iter_mut().chain(elsewhere.iter_mut()) {
                        if held(row.tid) > 0 {
                            row.messaging_badge = Some(BadgeKind::MsgHeld);
                        }
                    }
                }
                WidgetNode::PreviewCarousel { cards, drag, .. } => {
                    for card in cards.iter_mut().chain(drag.as_mut().map(|d| &mut d.card)) {
                        if held(card.tid) > 0 {
                            card.messaging_badge = Some(BadgeKind::MsgHeld);
                        }
                    }
                }
                WidgetNode::MainTerminalContainer {
                    active_terminal,
                    held: header,
                    ..
                } => {
                    *header = active_terminal.map(held).filter(|&n| n > 0);
                }
                _ => {}
            }
        }
    }
}

/// Whether `tree` shows a MainTerminal header status label. The residual
/// "exit N in Ns" label disappears by time alone (`RESIDUAL_FADE_AFTER`
/// of `state::session_status`), so a frame that drew one forces the
/// next frame full (v0.5.0-mac.5b final review I1).
pub(super) fn tree_has_status_label(tree: &WidgetTree) -> bool {
    tree.nodes.iter().any(|node| {
        matches!(
            node,
            WidgetNode::MainTerminalContainer {
                status_label: Some(_),
                ..
            }
        )
    })
}

/// Whether `tree` shows the #238 tooltip. It appears by time alone (its
/// delay), so a frame that drew one forces the next frame full and the box is
/// cleared when it goes away (invariants §3 / §10).
pub(super) fn tree_has_tooltip(tree: &WidgetTree) -> bool {
    tree.nodes
        .iter()
        .any(|node| matches!(node, WidgetNode::Tooltip { .. }))
}

#[cfg(test)]
#[path = "badges_tests.rs"]
mod tests;
