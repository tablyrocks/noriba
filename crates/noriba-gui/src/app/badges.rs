//! Post-pass over a freshly built widget tree: fills the badge / status flags
//! that live on `Session`, the attention map, the messaging hosts and the
//! remote hub rather than on `AppState` (split out of `render.rs`).

use std::collections::HashMap;
use std::time::Instant;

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
use noriba_gallery::widgets::WaitKind;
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
            WidgetNode::PreviewCarousel { cards, .. } => {
                for card in cards {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attention::{Attention, AttentionSource};
    use crate::session::Session;
    use crate::state::app_state::AppState;
    use crate::state::ids::{ProjectId, TerminalId};
    use crate::state::project::{TerminalSpec, TerminalStatus};
    use crate::state::remote::RemoteHub;
    use crate::state::session_status::{RunBy, SessionStatus};
    use crate::state::shell_choice::ShellChoice;
    use crate::widget_tree::node::{PreviewCardLayout, RailTileRow, TerminalRow};
    use crate::widget_tree::{WidgetNode, WidgetTree};
    use noriba_gallery::primitives::{Rect, TruncateMode};
    use noriba_gallery::widgets::{HeaderAction, StatusTone, WaitKind};
    use noriba_messaging::mirror::WireStatus;
    use std::time::Duration;

    fn add_test_terminal(state: &mut AppState, pid: ProjectId, id: TerminalId, name: &str) {
        let proj = state.projects.iter_mut().find(|p| p.id == pid).unwrap();
        proj.terminals.push(TerminalSpec {
            id,
            shell: ShellChoice::platform_default(),
            name: name.into(),
            cwd: None,
            status: TerminalStatus::Alive,
            messaging: None,
        });
    }

    fn make_test_tree(
        pid: ProjectId,
        active_tid: TerminalId,
        terminals: &[(TerminalId, &'static str)],
    ) -> WidgetTree {
        let rail_tiles = vec![RailTileRow {
            pid,
            rect: Rect::default(),
            name: "test-proj".into(),
            active: true,
            waiting: 0,
            running: false,
            agent_idle: false,
            process: false,
            done: 0,
            errors: 0,
            appeal: false,
        }];
        let current_rows: Vec<TerminalRow> = terminals
            .iter()
            .map(|(tid, name)| TerminalRow {
                tid: *tid,
                rect: Rect::default(),
                name: (*name).into(),
                secondary: None,
                secondary_truncate: TruncateMode::Start,
                trailing: None,
                active: *tid == active_tid,
                has_unread_bell: false,
                has_unread_failure: false,
                is_dead: false,
                is_running: false,
                is_agent_idle: false,
                is_process: false,
                is_waiting: false,
                attention: None,
                has_unseen_viewer: false,
                messaging_badge: None,
                remote: None,
                appeal: false,
            })
            .collect();
        let preview_cards: Vec<PreviewCardLayout> = terminals
            .iter()
            .map(|(tid, name)| PreviewCardLayout {
                tid: *tid,
                rect: Rect::default(),
                name: (*name).into(),
                active: *tid == active_tid,
                is_dead: false,
                has_unread_bell: false,
                has_unread_failure: false,
                is_running: false,
                is_agent_idle: false,
                is_process: false,
                is_waiting: false,
                attention: None,
                has_unseen_viewer: false,
                messaging_badge: None,
                remote: None,
                appeal: false,
            })
            .collect();

        WidgetTree {
            root_rect: Rect::default(),
            nodes: vec![
                WidgetNode::Sidebar {
                    rect: Rect::default(),
                    collapsed: false,
                    tiles: rail_tiles,
                    rail_scroll_y: 0.0,
                    current: current_rows,
                    elsewhere: vec![],
                    panel_scroll_y: 0.0,
                    current_heading: None,
                    elsewhere_heading: None,
                },
                WidgetNode::PreviewCarousel {
                    rect: Rect::default(),
                    viewport_rect: Rect::default(),
                    prev_rect: Rect::default(),
                    next_rect: Rect::default(),
                    cards: preview_cards,
                    prev_enabled: false,
                    next_enabled: false,
                },
                WidgetNode::MainTerminalContainer {
                    rect: Rect::default(),
                    active_terminal: Some(active_tid),
                    session_name: Some("test".into()),
                    status_label: None,
                    header_action: HeaderAction::Close,
                    reply_open: false,
                    previews_button: None,
                },
            ],
        }
    }

    #[test]
    fn apply_session_badges_populates_wait_kinds_on_sidebar_and_preview_cards() {
        let (mut state, _) = AppState::seeded();
        let pid = state.projects[0].id;

        let t_perm = TerminalId::new();
        let t_quest = TerminalId::new();
        let t_auth = TerminalId::new();
        let t_done = TerminalId::new();
        let t_err = TerminalId::new();

        for &(tid, name) in &[
            (t_perm, "perm"),
            (t_quest, "quest"),
            (t_auth, "auth"),
            (t_done, "done"),
            (t_err, "err"),
        ] {
            add_test_terminal(&mut state, pid, tid, name);
        }
        state.active_project = Some(pid);
        state.active_terminal = Some(t_perm);

        let t0 = Instant::now() - Duration::from_secs(10);
        let mut attention = HashMap::new();
        attention.insert(
            t_perm,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Permission,
            },
        );
        attention.insert(
            t_quest,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Question,
            },
        );
        attention.insert(
            t_auth,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Auth,
            },
        );
        attention.insert(
            t_done,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Done,
            },
        );
        attention.insert(
            t_err,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Error,
            },
        );

        let sessions = HashMap::new();
        let messaging = HashMap::new();
        let remote = RemoteHub::default();

        let mut tree = make_test_tree(
            pid,
            t_perm,
            &[
                (t_perm, "perm"),
                (t_quest, "quest"),
                (t_auth, "auth"),
                (t_done, "done"),
                (t_err, "err"),
            ],
        );

        apply_session_badges(
            &mut tree, &state, &sessions, &attention, &messaging, &remote,
        );

        for node in &tree.nodes {
            match node {
                WidgetNode::Sidebar { current, .. } => {
                    let find_row = |id| current.iter().find(|r| r.tid == id).unwrap();
                    assert_eq!(find_row(t_perm).attention, Some(WaitKind::Permission));
                    assert!(find_row(t_perm).is_waiting);
                    assert_eq!(find_row(t_quest).attention, Some(WaitKind::Question));
                    assert!(find_row(t_quest).is_waiting);
                    assert_eq!(find_row(t_auth).attention, Some(WaitKind::Auth));
                    assert!(find_row(t_auth).is_waiting);
                    assert_eq!(find_row(t_done).attention, Some(WaitKind::Done));
                    assert!(find_row(t_done).is_waiting);
                    assert_eq!(find_row(t_err).attention, Some(WaitKind::Error));
                    assert!(find_row(t_err).is_waiting);
                }
                WidgetNode::PreviewCarousel { cards, .. } => {
                    let find_card = |id| cards.iter().find(|c| c.tid == id).unwrap();
                    assert_eq!(find_card(t_perm).attention, Some(WaitKind::Permission));
                    assert_eq!(find_card(t_done).attention, Some(WaitKind::Done));
                    assert_eq!(find_card(t_err).attention, Some(WaitKind::Error));
                }
                _ => {}
            }
        }
    }

    #[test]
    fn apply_session_badges_populates_main_terminal_status_label() {
        let (mut state, _) = AppState::seeded();
        let pid = state.projects[0].id;

        let t_perm = TerminalId::new();
        let t_quest = TerminalId::new();
        let t_auth = TerminalId::new();
        let t_done = TerminalId::new();
        let t_err = TerminalId::new();
        let t_work = TerminalId::new();
        let t_proc = TerminalId::new();
        let t_idle = TerminalId::new();

        for &(tid, name) in &[
            (t_perm, "perm"),
            (t_quest, "quest"),
            (t_auth, "auth"),
            (t_done, "done"),
            (t_err, "err"),
            (t_work, "work"),
            (t_proc, "proc"),
            (t_idle, "idle"),
        ] {
            add_test_terminal(&mut state, pid, tid, name);
        }
        state.active_project = Some(pid);

        let t0 = Instant::now() - Duration::from_secs(12);
        let mut attention = HashMap::new();
        attention.insert(
            t_perm,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Permission,
            },
        );
        attention.insert(
            t_quest,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Question,
            },
        );
        attention.insert(
            t_auth,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Auth,
            },
        );
        attention.insert(
            t_done,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Done,
            },
        );
        attention.insert(
            t_err,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Error,
            },
        );

        let mut sessions = HashMap::new();
        let mut session_work = Session::new_for_test();
        session_work.set_status(SessionStatus::Running {
            command: Some("agent".into()),
            start: Instant::now() - Duration::from_secs(45),
            by: RunBy::Agent,
        });
        sessions.insert(t_work, session_work);
        let mut session_proc = Session::new_for_test();
        session_proc.set_status(SessionStatus::Running {
            command: Some("server".into()),
            start: Instant::now() - Duration::from_secs(45),
            by: RunBy::Process,
        });
        sessions.insert(t_proc, session_proc);
        let mut session_idle = Session::new_for_test();
        session_idle.apply_program_status_event(&noriba_terminal::ProgramStatusEvent {
            state: noriba_terminal::ProgramState::Idle,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        sessions.insert(t_idle, session_idle);

        let messaging = HashMap::new();
        let remote = RemoteHub::default();

        let cases = [
            (t_perm, StatusTone::Waiting, "Action Required — "),
            (t_quest, StatusTone::Waiting, "Question — "),
            (t_auth, StatusTone::Waiting, "Sign-in required — "),
            (t_done, StatusTone::Success, "Turn complete — "),
            (t_err, StatusTone::Failed, "Error — "),
            (t_work, StatusTone::Running, "Running — "),
            // R10: a plain process's label is neutral grey, not agent blue.
            (t_proc, StatusTone::Neutral, "Running — "),
            (t_idle, StatusTone::Running, "Ready"),
        ];

        for (tid, expected_tone, prefix) in cases {
            state.active_terminal = Some(tid);
            let mut tree = make_test_tree(
                pid,
                tid,
                &[
                    (t_perm, "perm"),
                    (t_quest, "quest"),
                    (t_auth, "auth"),
                    (t_done, "done"),
                    (t_err, "err"),
                    (t_work, "work"),
                    (t_proc, "proc"),
                    (t_idle, "idle"),
                ],
            );

            apply_session_badges(
                &mut tree, &state, &sessions, &attention, &messaging, &remote,
            );

            let label = tree
                .nodes
                .iter()
                .find_map(|node| match node {
                    WidgetNode::MainTerminalContainer { status_label, .. } => status_label.clone(),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("status_label should be populated for {prefix}"));

            assert_eq!(label.tone, expected_tone);
            assert!(
                label.text().starts_with(prefix),
                "expected prefix '{prefix}', got '{}'",
                label.text()
            );
        }
    }

    #[test]
    fn apply_session_badges_populates_rail_tile_counts_and_running() {
        let (mut state, _) = AppState::seeded();
        let pid = state.projects[0].id;

        let t_wait1 = TerminalId::new();
        let t_wait2 = TerminalId::new();
        let t_done = TerminalId::new();
        let t_err1 = TerminalId::new();
        let t_err2 = TerminalId::new();
        let t_run = TerminalId::new();

        for &(tid, name) in &[
            (t_wait1, "w1"),
            (t_wait2, "w2"),
            (t_done, "d"),
            (t_err1, "e1"),
            (t_err2, "e2"),
            (t_run, "r"),
        ] {
            add_test_terminal(&mut state, pid, tid, name);
        }
        state.active_project = Some(pid);

        // Plant shell exit failure on t_err2
        state.unread_failures.insert(
            t_err2,
            crate::state::session_status::ExitInfo {
                exit_code: 1,
                command: Some("cmd".into()),
                duration: Duration::from_secs(1),
                finished_at: std::time::SystemTime::now(),
            },
        );

        let t0 = Instant::now() - Duration::from_secs(5);
        let mut attention = HashMap::new();
        attention.insert(
            t_wait1,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Permission,
            },
        );
        attention.insert(
            t_wait2,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Auth,
            },
        );
        attention.insert(
            t_done,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Done,
            },
        );
        attention.insert(
            t_err1,
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Error,
            },
        );

        let mut sessions = HashMap::new();
        let mut session_run = Session::new_for_test();
        session_run.set_status(SessionStatus::Running {
            command: Some("agent".into()),
            start: Instant::now() - Duration::from_secs(10),
            by: RunBy::Agent,
        });
        sessions.insert(t_run, session_run);

        let messaging = HashMap::new();
        let remote = RemoteHub::default();

        let mut tree = make_test_tree(
            pid,
            t_wait1,
            &[
                (t_wait1, "w1"),
                (t_wait2, "w2"),
                (t_done, "d"),
                (t_err1, "e1"),
                (t_err2, "e2"),
                (t_run, "r"),
            ],
        );

        apply_session_badges(
            &mut tree, &state, &sessions, &attention, &messaging, &remote,
        );

        let tile = tree
            .nodes
            .iter()
            .find_map(|node| match node {
                WidgetNode::Sidebar { tiles, .. } => tiles.first().cloned(),
                _ => None,
            })
            .expect("rail tile should exist");

        assert_eq!(tile.waiting, 2, "2 waiting terminals (Permission + Auth)");
        assert_eq!(tile.done, 1, "1 done terminal");
        assert_eq!(
            tile.errors, 2,
            "2 error terminals (OSC 7501 Error + unread_failures)"
        );
        assert!(tile.running, "1 running terminal");
        assert!(!tile.process, "an agent is not a process");
    }

    #[test]
    fn preview_card_marks_process_and_agent_apart() {
        let (mut state, pid, tid) = one_project_with_active_terminal();
        let (agent, process, waiting_process) =
            (TerminalId::new(), TerminalId::new(), TerminalId::new());
        for (t, n) in [(agent, "a"), (process, "p"), (waiting_process, "w")] {
            add_test_terminal(&mut state, pid, t, n);
        }
        let mut sessions = HashMap::new();
        for (t, by) in [
            (agent, RunBy::Agent),
            (process, RunBy::Process),
            (waiting_process, RunBy::Process),
        ] {
            let mut s = Session::new_for_test();
            s.set_status(SessionStatus::Running {
                command: None,
                start: Instant::now(),
                by,
            });
            sessions.insert(t, s);
        }
        let attention = waiting(waiting_process, WaitKind::Question);
        let all = [
            (tid, "i"),
            (agent, "a"),
            (process, "p"),
            (waiting_process, "w"),
        ];
        let mut tree = make_test_tree(pid, tid, &all);
        apply_session_badges(
            &mut tree,
            &state,
            &sessions,
            &attention,
            &HashMap::new(),
            &RemoteHub::default(),
        );
        let flags = |id| {
            let (mut card, mut row) = (None, None);
            for node in &tree.nodes {
                match node {
                    WidgetNode::PreviewCarousel { cards, .. } => {
                        card = cards
                            .iter()
                            .find(|c| c.tid == id)
                            .map(|c| (c.is_running, c.is_process));
                    }
                    WidgetNode::Sidebar { current, .. } => {
                        row = current
                            .iter()
                            .find(|r| r.tid == id)
                            .map(|r| (r.is_running, r.is_process));
                    }
                    _ => {}
                }
            }
            (card.expect("card"), row.expect("row"))
        };
        assert_eq!(flags(agent), ((true, false), (true, false)));
        assert_eq!(flags(process), ((false, true), (false, true)));
        assert_eq!(flags(waiting_process), ((false, false), (false, false)));
        assert_eq!(flags(tid), ((false, false), (false, false)));
    }

    fn one_project_with_active_terminal() -> (AppState, ProjectId, TerminalId) {
        let (mut state, _) = AppState::seeded();
        let pid = state.projects[0].id;
        let tid = TerminalId::new();
        add_test_terminal(&mut state, pid, tid, "active");
        state.active_project = Some(pid);
        state.active_terminal = Some(tid);
        (state, pid, tid)
    }

    fn waiting(tid: TerminalId, kind: WaitKind) -> HashMap<TerminalId, Attention> {
        let since = Instant::now() - Duration::from_secs(5);
        let wait = Attention::Waiting {
            since,
            source: AttentionSource::Osc7501,
            kind,
        };
        HashMap::from([(tid, wait)])
    }

    /// Runs the post-pass over `tree`; returns the row appeal by tid and the tile appeal by pid.
    fn appeal_after_badges(
        mut tree: WidgetTree,
        state: &AppState,
        attention: &HashMap<TerminalId, Attention>,
        remote: &RemoteHub,
    ) -> (HashMap<TerminalId, bool>, HashMap<ProjectId, bool>) {
        let sessions = HashMap::new();
        let messaging = HashMap::new();
        apply_session_badges(&mut tree, state, &sessions, attention, &messaging, remote);
        let mut rows = HashMap::new();
        let mut tiles_out = HashMap::new();
        for node in &tree.nodes {
            if let WidgetNode::Sidebar {
                tiles,
                current,
                elsewhere,
                ..
            } = node
            {
                rows.extend(current.iter().chain(elsewhere).map(|r| (r.tid, r.appeal)));
                tiles_out.extend(tiles.iter().map(|t| (t.pid, t.appeal)));
            }
        }
        (rows, tiles_out)
    }

    #[test]
    fn row_appeals_always_for_waiting_and_running() {
        // Both active and non-active terminals appeal when waiting or running
        assert!(row_appeals(true, true));
        assert!(row_appeals(true, false));
        assert!(row_appeals(false, true));
        assert!(!row_appeals(false, false));
    }

    #[test]
    fn active_terminal_appeals_when_waiting_even_if_focused() {
        let (mut state, pid, tid) = one_project_with_active_terminal();
        let attention = waiting(tid, WaitKind::Question);
        let remote = RemoteHub::default();
        for focused in [true, false] {
            state.window_state.focused = focused;
            let tree = make_test_tree(pid, tid, &[(tid, "active")]);
            let (rows, tiles) = appeal_after_badges(tree, &state, &attention, &remote);
            assert!(
                rows[&tid] && tiles[&pid],
                "active terminal waiting appeals regardless of focus"
            );
        }
    }

    #[test]
    fn a_card_appeals_like_its_row() {
        let (mut state, pid, tid) = one_project_with_active_terminal();
        let attention = waiting(tid, WaitKind::Done);
        let remote = RemoteHub::default();
        let card_appeal = |state: &AppState| {
            let mut tree = make_test_tree(pid, tid, &[(tid, "active")]);
            apply_session_badges(
                &mut tree,
                state,
                &HashMap::new(),
                &attention,
                &HashMap::new(),
                &remote,
            );
            tree.nodes
                .iter()
                .find_map(|n| match n {
                    WidgetNode::PreviewCarousel { cards, .. } => Some(cards[0].appeal),
                    _ => None,
                })
                .expect("carousel")
        };
        state.window_state.focused = true;
        assert!(card_appeal(&state), "active and focused: appeals");
        state.window_state.focused = false;
        assert!(card_appeal(&state), "noriba in the background: appeals");
    }

    #[test]
    fn agent_idle_and_running_badges() {
        let (mut state, pid, tid) = one_project_with_active_terminal();
        let run_tid = TerminalId::new();
        add_test_terminal(&mut state, pid, run_tid, "running");

        let mut s_idle = Session::new_for_test();
        s_idle.apply_program_status_event(&noriba_terminal::ProgramStatusEvent {
            state: noriba_terminal::ProgramState::Idle,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        });
        let mut s_run = Session::new_for_test();
        s_run.set_status(SessionStatus::Running {
            command: Some("agent".into()),
            start: Instant::now(),
            by: RunBy::Agent,
        });
        let sessions = HashMap::from([(tid, s_idle), (run_tid, s_run)]);
        let mut tree = make_test_tree(pid, tid, &[(tid, "idle"), (run_tid, "running")]);
        apply_session_badges(
            &mut tree,
            &state,
            &sessions,
            &HashMap::new(),
            &HashMap::new(),
            &RemoteHub::default(),
        );
        let WidgetNode::Sidebar { current, tiles, .. } = &tree.nodes[0] else {
            panic!("unexpected layout");
        };
        let WidgetNode::PreviewCarousel { cards, .. } = &tree.nodes[1] else {
            panic!("unexpected layout");
        };
        let row_idle = current.iter().find(|r| r.tid == tid).unwrap();
        let row_run = current.iter().find(|r| r.tid == run_tid).unwrap();
        let card_idle = cards.iter().find(|c| c.tid == tid).unwrap();
        let card_run = cards.iter().find(|c| c.tid == run_tid).unwrap();

        assert!(row_idle.is_agent_idle && !row_idle.is_running && !row_idle.appeal);
        assert!(card_idle.is_agent_idle && !card_idle.is_running && !card_idle.appeal);
        assert!(row_run.is_running && !row_run.is_agent_idle && row_run.appeal);
        assert!(card_run.is_running && !card_run.is_agent_idle && card_run.appeal);
        assert!(tiles[0].running && tiles[0].agent_idle && tiles[0].appeal);
    }

    #[test]
    fn elsewhere_rows_always_appeal() {
        let (mut state, pid, tid) = one_project_with_active_terminal();
        let other = state.add_project("other".into());
        let elsewhere_tid = TerminalId::new();
        add_test_terminal(&mut state, other, elsewhere_tid, "far");
        let attention = waiting(elsewhere_tid, WaitKind::Permission);
        let remote = RemoteHub::default();
        for focused in [true, false] {
            state.window_state.focused = focused;
            let mut tree = make_test_tree(pid, tid, &[(tid, "active")]);
            let mut far = make_test_tree(other, tid, &[(elsewhere_tid, "far")]);
            if let (
                WidgetNode::Sidebar {
                    tiles, elsewhere, ..
                },
                WidgetNode::Sidebar {
                    tiles: far_tiles,
                    current: far_rows,
                    ..
                },
            ) = (&mut tree.nodes[0], &mut far.nodes[0])
            {
                far_tiles[0].active = false;
                tiles.append(far_tiles);
                elsewhere.append(far_rows);
            }
            let (rows, tiles) = appeal_after_badges(tree, &state, &attention, &remote);
            assert!(rows[&elsewhere_tid] && tiles[&other], "focused={focused}");
            assert!(!tiles[&pid], "the active project's tile has no wait");
        }
    }

    #[test]
    fn remote_rows_show_working_and_waiting_like_local_ones() {
        let (mut state, pid, tid) = one_project_with_active_terminal();
        state.window_state.focused = true;
        let rtid = TerminalId::new();
        let mut remote = RemoteHub::default();
        remote.insert(crate::state::remote::RemoteTerminal {
            id: rtid,
            remote_id: [2; 16],
            project: pid,
            peer: crate::messaging::mirror_watch::PeerKey { instance: [1; 16] },
            host: "penkichi".into(),
            os: noriba_messaging::mirror::HostOs::MacOs,
            role: String::new(),
            name: "remote".into(),
            cols: 80,
            lines: 24,
            status: WireStatus::AgentWorking,
            waiting_since: None,
            wait_epoch: None,
            wait_kind: None,
            wait_text: None,
            shares_screen: true,
            rows: Vec::new(),
            cursor: noriba_messaging::mirror::WireCursor {
                col: 0,
                row: 0,
                visible: false,
                style: 0,
            },
            generation: 0,
            last_frame: Instant::now(),
            link: crate::state::remote::LinkState::Live,
        });
        let rows_of = |attention: &HashMap<TerminalId, Attention>| {
            let mut tree = make_test_tree(pid, tid, &[(tid, "active"), (rtid, "remote")]);
            let sessions = HashMap::new();
            apply_session_badges(
                &mut tree,
                &state,
                &sessions,
                attention,
                &HashMap::new(),
                &remote,
            );
            let WidgetNode::Sidebar { current, .. } = &tree.nodes[0] else {
                panic!("no sidebar");
            };
            let row = current.iter().find(|r| r.tid == rtid).unwrap();
            (row.is_running, row.appeal)
        };
        assert!(rows_of(&HashMap::new()).0, "a remote agent works");
        let done = waiting(rtid, WaitKind::Done);
        assert!(rows_of(&done).1, "a remote wait appeals");
    }
}
