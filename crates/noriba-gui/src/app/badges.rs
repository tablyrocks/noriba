//! Post-pass over a freshly built widget tree: fills the badge / status flags
//! that live on `Session`, the attention map, the messaging hosts and the
//! remote hub rather than on `AppState` (split out of `render.rs`).

use std::collections::HashMap;
use std::time::Instant;

use crate::attention::Attention;
use crate::messaging::{TerminalMessagingInfo, header_status_label, remote_status_label};
use crate::session::Session;
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::state::remote::{RemoteHub, RemotePeer};
use crate::state::session_status::{SessionStatus, main_terminal_status_label};
use crate::widget_tree::{WidgetNode, WidgetTree};
use noriba_messaging::mirror::WireStatus;

/// Whether `tid` runs a command: a live session's status, or a remote
/// terminal's last reported one (#87). Neither: not running.
fn running(sessions: &HashMap<TerminalId, Session>, remote: &RemoteHub, tid: TerminalId) -> bool {
    match sessions.get(&tid) {
        Some(session) => matches!(session.status(), SessionStatus::Running { .. }),
        None => remote
            .get(tid)
            .is_some_and(|r| matches!(r.status, WireStatus::Running)),
    }
}

/// v0.4.6: fills `TerminalRow::is_running`, `PreviewCardLayout::is_running`,
/// the rail tiles' running dot (v0.5.16, from `state.terminal_rows`)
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
                // A waiting terminal is not counted as running (spec 1.2).
                for tile in tiles {
                    tile.running = state
                        .terminal_rows(tile.pid)
                        .iter()
                        .any(|tid| !attention.contains_key(tid) && running(sessions, remote, *tid));
                }
                for terminal in current.iter_mut().chain(elsewhere.iter_mut()) {
                    terminal.is_running = !attention.contains_key(&terminal.tid)
                        && running(sessions, remote, terminal.tid);
                    terminal.messaging_badge = crate::messaging::info_for(messaging, terminal.tid)
                        .map(TerminalMessagingInfo::badge_kind);
                }
            }
            WidgetNode::PreviewCarousel { cards, .. } => {
                for card in cards {
                    card.messaging_badge = crate::messaging::info_for(messaging, card.tid)
                        .map(TerminalMessagingInfo::badge_kind);
                    card.is_running =
                        !attention.contains_key(&card.tid) && running(sessions, remote, card.tid);
                }
            }
            WidgetNode::MainTerminalContainer {
                active_terminal,
                status_label,
                ..
            } => {
                *status_label = active_terminal.and_then(|tid| {
                    if !sessions.contains_key(&tid)
                        && let Some(r) = remote.get(tid)
                    {
                        let accepts = remote.peer(&r.peer).is_some_and(RemotePeer::accepts_input);
                        return Some(remote_status_label(r, accepts, now));
                    }
                    let session_label = sessions.get(&tid).and_then(|session| {
                        let waiting_since = attention.get(&tid).and_then(Attention::waiting_since);
                        main_terminal_status_label(session.status(), waiting_since, now)
                    });
                    header_status_label(session_label, crate::messaging::info_for(messaging, tid))
                });
            }
            _ => {}
        }
    }
}

/// Whether `tree` shows a MainTerminal header status label. The residual
/// "exit N in Ns" label disappears by time alone (`RESIDUAL_FADE_AFTER`
/// in `main_terminal_status_label`), so a frame that drew one forces the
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
