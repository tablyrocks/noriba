//! #87 Task 11: Phase A turns the mirror inbox into `RemoteHub` rows,
//! attention entries and `Wants` (spec §2.4).

use crate::state::project::ProjectPasscode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_gallery::widgets::{StatusTone, WaitKind};
use noriba_messaging::mirror::{
    HostOs, TerminalState, TerminalUuid, Wait, WaitKinds, WireCursor, WireStatus, WireWaitKind,
};
use noriba_terminal::Row;

use crate::app::App;
use crate::app::remote::REMOTE_FORGET_AFTER;
use crate::attention::Attention;
use crate::messaging::header::remote_status_label;
use crate::messaging::mirror_watch::{InboxEvent, PeerKey, RemoteInbox, ScreenUpdate};
use crate::os_notify::OsNotifyCommand;
use crate::state::ids::ProjectId;
use crate::state::remote::LinkState;

fn set_passcode(app: &mut App, pid: ProjectId, pass: Option<&str>) {
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = pass.map_or(ProjectPasscode::None, ProjectPasscode::set_in_store);
}

/// A test app whose active project has a messaging host, and that host's inbox.
fn fixture() -> (App, ProjectId, Arc<Mutex<RemoteInbox>>) {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    set_passcode(&mut app, pid, Some("pw-shared-secret"));
    app.sync_messaging_hosts();
    assert!(app.messaging_hosts().contains_key(&pid), "host not built");
    let inbox = app.test_remote_inbox(pid);
    (app, pid, inbox)
}

fn peer(n: u8) -> PeerKey {
    PeerKey { instance: [n; 16] }
}

fn state(id: TerminalUuid, name: &str, waiting: Option<Wait>) -> TerminalState {
    TerminalState {
        id,
        name: name.into(),
        role: "mac".into(),
        cols: 80,
        lines: 24,
        status: WireStatus::Idle,
        waiting,
        shares_screen: true,
    }
}

fn push(inbox: &Arc<Mutex<RemoteInbox>>, event: InboxEvent) {
    inbox.lock().unwrap().events.push(event);
}

fn hello(inbox: &Arc<Mutex<RemoteInbox>>, p: &PeerKey, host: &str) {
    push(
        inbox,
        InboxEvent::Hello {
            peer: p.clone(),
            host: host.into(),
            os: HostOs::MacOs,
            app_version: "0.5.17".into(),
        },
    );
}

fn terminals(inbox: &Arc<Mutex<RemoteInbox>>, p: &PeerKey, all: Vec<TerminalState>) {
    terminals_with_kinds(inbox, p, all, Vec::new());
}

fn terminals_with_kinds(
    inbox: &Arc<Mutex<RemoteInbox>>,
    p: &PeerKey,
    all: Vec<TerminalState>,
    kinds: WaitKinds,
) {
    push(
        inbox,
        InboxEvent::Terminals {
            peer: p.clone(),
            all,
            kinds,
        },
    );
}

fn screen(cols: u16, lines: u16, generation: u64) -> ScreenUpdate {
    ScreenUpdate {
        rows: (0..lines).map(|_| Row::blank(cols)).collect(),
        cols,
        lines,
        cursor: WireCursor {
            col: 0,
            row: 0,
            visible: true,
            style: 0,
        },
        generation,
    }
}

fn posts(app: &App) -> Vec<String> {
    app.window()
        .test_os_notify_commands()
        .into_iter()
        .filter_map(|c| match c {
            OsNotifyCommand::Post { body, .. } => Some(body),
            _ => None,
        })
        .collect()
}

#[test]
fn terminals_from_the_inbox_appear_in_the_hub_with_local_ids() {
    let (mut app, pid, inbox) = fixture();
    let p = peer(1);
    hello(&inbox, &p, "penkichi\u{1b}");
    terminals(
        &inbox,
        &p,
        vec![
            state([1; 16], "claude\u{1b}[31m", None),
            state([2; 16], "build", None),
        ],
    );
    app.sync_remote_terminals(Instant::now());

    let rows: Vec<_> = app.state().remote.of_project(pid).collect();
    assert_eq!(rows.len(), 2);
    for rt in &rows {
        assert_ne!(rt.id.into_uuid().as_bytes(), &rt.remote_id);
        assert_eq!(rt.host, "penkichi");
        assert_eq!(rt.os, HostOs::MacOs);
        assert_eq!(rt.role, "mac");
        assert_eq!(rt.peer, p);
        assert_eq!(rt.project, pid);
        assert_eq!(rt.link, LinkState::Live);
    }
    // Sorted by host, then name; control characters never reach the UI.
    assert_eq!(rows[0].name, "build");
    assert_eq!(rows[1].name, "claude[31m");
    assert!(inbox.lock().unwrap().events.is_empty(), "inbox drained");
}

#[test]
fn a_wait_enters_attention_once_per_epoch_and_posts_one_notification() {
    let (mut app, _pid, inbox) = fixture();
    app.set_window_active_for_test(false);
    let _ = app.window().test_os_notify_commands();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    let t0 = Instant::now();
    let mut since = None;
    let mut posted = Vec::new();
    for i in 0..10u64 {
        // `age_ms` stays put while time moves: recomputing `since` on every
        // update would make it drift (R16).
        let wait = Wait {
            epoch: 7,
            age_ms: 1_000,
            text: Some("Allow edit?\u{1b}[2J".into()),
        };
        terminals(&inbox, &p, vec![state([1; 16], "claude", Some(wait))]);
        app.sync_remote_terminals(t0 + Duration::from_millis(100 * i));
        app.test_run_notification_syncs();
        posted.extend(posts(&app));

        assert_eq!(app.state().attention.len(), 1);
        let s = app
            .state()
            .attention
            .values()
            .next()
            .unwrap()
            .waiting_since();
        assert!(s.is_some());
        if let Some(prev) = since {
            assert_eq!(s, Some(prev), "since must not move within an epoch");
        }
        since = s;
    }
    assert_eq!(posted.len(), 1, "{posted:?}");
    assert!(posted[0].contains("Allow edit?"), "{posted:?}");
    assert!(!posted[0].contains('\u{1b}'), "{posted:?}");
}

#[test]
fn a_wait_ending_leaves_attention() {
    let (mut app, pid, inbox) = fixture();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    let wait = Wait {
        epoch: 1,
        age_ms: 0,
        text: None,
    };
    terminals(&inbox, &p, vec![state([1; 16], "claude", Some(wait))]);
    app.sync_remote_terminals(Instant::now());
    let tid = app.state().remote.of_project(pid).next().unwrap().id;
    assert!(app.state().attention.contains_key(&tid));

    terminals(&inbox, &p, vec![state([1; 16], "claude", None)]);
    app.sync_remote_terminals(Instant::now());
    assert!(app.state().attention.is_empty());
    let rt = app.state().remote.get(tid).unwrap();
    assert_eq!(rt.waiting_since, None);
    assert_eq!(rt.wait_epoch, None);
}

#[test]
fn a_screen_for_an_unknown_terminal_is_ignored() {
    let (mut app, pid, inbox) = fixture();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    terminals(&inbox, &p, vec![state([1; 16], "claude", None)]);
    {
        let mut i = inbox.lock().unwrap();
        i.screens.insert((p.clone(), [9; 16]), screen(80, 24, 1));
        i.screens.insert((peer(2), [1; 16]), screen(80, 24, 1));
    }
    app.sync_remote_terminals(Instant::now());
    let rows: Vec<_> = app.state().remote.of_project(pid).collect();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].rows.is_empty());
    assert_eq!(rows[0].generation, 0);
}

#[test]
fn a_full_screen_with_new_dimensions_replaces_the_rows() {
    let (mut app, pid, inbox) = fixture();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    terminals(&inbox, &p, vec![state([1; 16], "claude", None)]);
    inbox
        .lock()
        .unwrap()
        .screens
        .insert((p.clone(), [1; 16]), screen(80, 24, 1));
    app.sync_remote_terminals(Instant::now());
    let tid = app.state().remote.of_project(pid).next().unwrap().id;
    assert_eq!(app.state().remote.get(tid).unwrap().rows.len(), 24);

    inbox
        .lock()
        .unwrap()
        .screens
        .insert((p.clone(), [1; 16]), screen(60, 20, 2));
    app.sync_remote_terminals(Instant::now());
    let rt = app.state().remote.get(tid).unwrap();
    assert_eq!((rt.cols, rt.lines, rt.generation), (60, 20, 2));
    assert_eq!(rt.rows.len(), 20);
    assert!(rt.rows.iter().all(|r| r.cells.len() == 60));
}

#[test]
fn a_restarted_peer_replaces_its_rows_without_duplicates() {
    let (mut app, pid, inbox) = fixture();
    let old = peer(1);
    hello(&inbox, &old, "penkichi");
    terminals(&inbox, &old, vec![state([1; 16], "claude", None)]);
    app.sync_remote_terminals(Instant::now());
    push(&inbox, InboxEvent::PeerLost { peer: old.clone() });
    app.sync_remote_terminals(Instant::now());
    let rows: Vec<_> = app.state().remote.of_project(pid).collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].link, LinkState::Stale, "a lost peer stays as Stale");

    let new = peer(2);
    hello(&inbox, &new, "PENKICHI");
    terminals(&inbox, &new, vec![state([1; 16], "claude", None)]);
    app.sync_remote_terminals(Instant::now());
    let rows: Vec<_> = app.state().remote.of_project(pid).collect();
    assert_eq!(rows.len(), 1, "the restarted noriba replaces its rows");
    assert_eq!(rows[0].peer, new);
    assert_eq!(rows[0].link, LinkState::Live);
}

#[test]
fn a_lost_peer_is_forgotten_after_the_record_ttl() {
    let (mut app, pid, inbox) = fixture();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    let wait = Wait {
        epoch: 1,
        age_ms: 0,
        text: None,
    };
    terminals(&inbox, &p, vec![state([1; 16], "claude", Some(wait))]);
    let t0 = Instant::now();
    app.sync_remote_terminals(t0);
    push(&inbox, InboxEvent::PeerLost { peer: p.clone() });
    app.sync_remote_terminals(t0);
    app.sync_remote_terminals(t0 + REMOTE_FORGET_AFTER - Duration::from_secs(1));
    assert_eq!(app.state().remote.of_project(pid).count(), 1);
    app.sync_remote_terminals(t0 + REMOTE_FORGET_AFTER + Duration::from_secs(1));
    assert_eq!(app.state().remote.of_project(pid).count(), 0);
    assert!(app.state().attention.is_empty());
}

#[test]
fn a_gone_terminal_leaves_and_the_active_terminal_falls_back() {
    let (mut app, pid, inbox) = fixture();
    let local = app.test_seed_active_terminal();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    let wait = Wait {
        epoch: 1,
        age_ms: 0,
        text: None,
    };
    terminals(&inbox, &p, vec![state([1; 16], "claude", Some(wait))]);
    app.sync_remote_terminals(Instant::now());
    let tid = app.state().remote.of_project(pid).next().unwrap().id;
    app.state_mut().active_terminal = Some(tid);

    push(
        &inbox,
        InboxEvent::Gone {
            peer: p.clone(),
            terminal: [1; 16],
        },
    );
    app.sync_remote_terminals(Instant::now());
    assert!(app.state().remote.get(tid).is_none());
    assert!(app.state().attention.is_empty());
    assert_eq!(app.state().active_terminal, Some(local));
}

#[test]
fn rebuilding_or_dropping_the_host_forgets_its_remote_terminals() {
    let (mut app, pid, inbox) = fixture();
    let wait = Wait {
        epoch: 1,
        age_ms: 0,
        text: None,
    };
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    terminals(
        &inbox,
        &p,
        vec![state([1; 16], "claude", Some(wait.clone()))],
    );
    app.sync_remote_terminals(Instant::now());
    assert_eq!(app.state().remote.of_project(pid).count(), 1);
    assert_eq!(app.state().attention.len(), 1);

    // A new passcode rebuilds the host: its rows came through the old one.
    set_passcode(&mut app, pid, Some("pw-shared-secret-2"));
    app.sync_messaging_hosts();
    assert_eq!(app.state().remote.of_project(pid).count(), 0);
    assert!(app.state().attention.is_empty());

    let inbox = app.test_remote_inbox(pid);
    hello(&inbox, &p, "penkichi");
    terminals(&inbox, &p, vec![state([1; 16], "claude", Some(wait))]);
    app.sync_remote_terminals(Instant::now());
    assert_eq!(app.state().remote.of_project(pid).count(), 1);

    // No passcode: the host is dropped, and its rows with it.
    set_passcode(&mut app, pid, None);
    app.sync_messaging_hosts();
    assert!(app.messaging_hosts().is_empty());
    assert_eq!(app.state().remote.of_project(pid).count(), 0);
    assert!(app.state().remote.terminals.is_empty());
    assert!(app.state().attention.is_empty());
}

#[test]
fn wants_follow_the_visible_cards_and_the_active_terminal() {
    let (mut app, alpha, inbox_a) = fixture();
    let beta = app.state_mut().add_project("Beta".into());
    set_passcode(&mut app, beta, Some("pw-second-project"));
    app.sync_messaging_hosts();
    let inbox_b = app.test_remote_inbox(beta);
    assert_eq!(app.state().active_project, Some(alpha));

    let (pa, pb) = (peer(1), peer(2));
    hello(&inbox_a, &pa, "penkichi");
    terminals(
        &inbox_a,
        &pa,
        vec![state([2; 16], "b", None), state([1; 16], "a", None)],
    );
    hello(&inbox_b, &pb, "other");
    terminals(&inbox_b, &pb, vec![state([3; 16], "c", None)]);
    app.sync_remote_terminals(Instant::now());

    let wants = app.remote_wants();
    assert_eq!(wants.len(), 1, "{wants:?}");
    assert_eq!(wants[&pa], vec![[1; 16], [2; 16]]);
    assert!(app.remote_last_wants.contains_key(&pa));

    // The active terminal is watched even outside the active project's cards.
    let c = app.state().remote.of_project(beta).next().unwrap().id;
    app.state_mut().active_terminal = Some(c);
    let wants = app.remote_wants();
    assert_eq!(wants[&pb], vec![[3; 16]]);
    assert_eq!(wants[&pa], vec![[1; 16], [2; 16]]);

    // Switching projects stops watching the cards that left the carousel.
    app.state_mut().set_active_project(beta);
    let wants = app.remote_wants();
    assert_eq!(wants.get(&pb), Some(&vec![[3; 16]]));
    assert!(wants.get(&pa).is_none_or(|w| w.is_empty()), "{wants:?}");
    app.sync_remote_terminals(Instant::now());
    assert!(
        !app.remote_last_wants.contains_key(&pa),
        "an empty Wants went out and the peer is no longer tracked"
    );
}

#[test]
fn a_remote_update_forces_a_full_frame() {
    let (mut app, _pid, inbox) = fixture();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    terminals(&inbox, &p, vec![state([1; 16], "claude", None)]);
    app.sync_remote_terminals(Instant::now());
    app.frame_policy.frame_presented(false, false);
    assert!(!app.frame_policy.must_be_full());

    // Nothing arrived: no forced frame.
    app.sync_remote_terminals(Instant::now());
    assert!(!app.frame_policy.must_be_full());

    inbox
        .lock()
        .unwrap()
        .screens
        .insert((p.clone(), [1; 16]), screen(80, 24, 1));
    app.sync_remote_terminals(Instant::now());
    assert!(app.frame_policy.must_be_full());
}

#[test]
fn events_from_one_project_never_touch_another_projects_peers() {
    let (mut app, alpha, inbox_a) = fixture();
    let beta = app.state_mut().add_project("Beta".into());
    set_passcode(&mut app, beta, Some("pw-second-project"));
    app.sync_messaging_hosts();
    let inbox_b = app.test_remote_inbox(beta);

    let k = peer(1);
    hello(&inbox_a, &k, "penkichi");
    terminals(&inbox_a, &k, vec![state([1; 16], "claude", None)]);
    app.sync_remote_terminals(Instant::now());
    assert_eq!(app.state().remote.of_project(alpha).count(), 1);

    // Project B's host reports the same peer key: every kind of event.
    hello(&inbox_b, &k, "evil");
    terminals(&inbox_b, &k, vec![state([9; 16], "intruder", None)]);
    push(
        &inbox_b,
        InboxEvent::Gone {
            peer: k.clone(),
            terminal: [1; 16],
        },
    );
    push(&inbox_b, InboxEvent::PeerLost { peer: k.clone() });
    push(
        &inbox_b,
        InboxEvent::PeerStale {
            peer: k.clone(),
            stale: true,
        },
    );
    inbox_b
        .lock()
        .unwrap()
        .screens
        .insert((k.clone(), [1; 16]), screen(80, 24, 5));
    app.sync_remote_terminals(Instant::now());

    assert_eq!(app.state().remote.of_project(beta).count(), 0);
    let rows: Vec<_> = app.state().remote.of_project(alpha).collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "claude");
    assert_eq!(rows[0].host, "penkichi");
    assert_eq!(rows[0].link, LinkState::Live);
    assert_eq!(rows[0].generation, 0, "B's screen must not reach A's row");
    let info = app.state().remote.peer(&k).unwrap();
    assert_eq!(info.project, alpha);
    assert_eq!(info.host, "penkichi");
    assert_eq!(info.link, LinkState::Live);
    assert_eq!(info.lost_at, None);
}

#[test]
fn an_active_remote_terminal_arms_the_header_age_refresh() {
    use crate::app::frame_deadlines::DeadlineKind;

    let (mut app, pid, _inbox) = fixture();
    let now = Instant::now();
    app.sync_remote_terminals(now);
    assert_eq!(app.frame_deadlines.deadline_of(DeadlineKind::Mirror), None);

    app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    app.sync_remote_terminals(now);
    let at = app
        .frame_deadlines
        .deadline_of(DeadlineKind::Mirror)
        .expect("a deadline while a remote terminal is active");
    assert_eq!(at, now + Duration::from_secs(1));
}

#[test]
fn an_active_remote_wait_is_ticked_by_the_age_refresh_alone() {
    use crate::app::frame_deadlines::DeadlineKind;

    let (mut app, pid, _inbox) = fixture();
    app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    let now = Instant::now();
    let tid = app
        .state()
        .active_terminal
        .expect("the remote terminal is active");
    app.test_state_mut().attention.insert(
        tid,
        Attention::Waiting {
            since: now - Duration::from_secs(3),
            source: crate::attention::AttentionSource::Osc7501,
            kind: WaitKind::Question,
        },
    );
    app.sync_remote_terminals(now);
    app.sync_status_label_deadline(now);
    // #158: the one-second age refresh also redraws "Question — 3s"; a label
    // deadline of another phase would double the frames.
    assert!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::Mirror)
            .is_some()
    );
    assert_eq!(
        app.frame_deadlines.deadline_of(DeadlineKind::StatusLabel),
        None
    );
}

#[test]
fn a_gone_peer_is_forgotten_at_once_with_its_attention_and_pending_text() {
    let (mut app, pid, inbox) = fixture();
    app.set_window_active_for_test(false);
    let _ = app.window().test_os_notify_commands();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    let wait = Wait {
        epoch: 1,
        age_ms: 0,
        text: Some("Allow edit?".into()),
    };
    terminals(&inbox, &p, vec![state([1; 16], "claude", Some(wait))]);
    // The record leaves the table in the same drain: nothing is left to post.
    push(&inbox, InboxEvent::PeerGone { peer: p.clone() });
    app.sync_remote_terminals(Instant::now());
    app.test_run_notification_syncs();

    assert_eq!(app.state().remote.of_project(pid).count(), 0);
    assert!(app.state().remote.peer(&p).is_none());
    assert!(app.state().attention.is_empty());
    assert!(
        app.remote_texts.is_empty(),
        "the pending wait text went too"
    );
    assert!(posts(&app).is_empty(), "{:?}", posts(&app));
    assert!(!app.remote_last_wants.contains_key(&p));

    // A peer that was already shown goes at once too (no 150 s Stale phase).
    hello(&inbox, &p, "penkichi");
    terminals(&inbox, &p, vec![state([1; 16], "claude", None)]);
    app.sync_remote_terminals(Instant::now());
    assert_eq!(app.state().remote.of_project(pid).count(), 1);
    push(&inbox, InboxEvent::PeerLost { peer: p.clone() });
    push(&inbox, InboxEvent::PeerGone { peer: p.clone() });
    app.sync_remote_terminals(Instant::now());
    assert_eq!(app.state().remote.of_project(pid).count(), 0);
}

#[test]
fn every_one_of_300_short_lived_peers_gets_its_wants() {
    let (mut app, pid, inbox) = fixture();
    // A local terminal beside the remote row, so the carousel shows (#139).
    app.test_seed_active_terminal();
    for n in 0..300u16 {
        let mut instance = [0u8; 16];
        instance[..2].copy_from_slice(&n.to_be_bytes());
        let p = PeerKey { instance };
        hello(&inbox, &p, &format!("host{n}"));
        terminals(&inbox, &p, vec![state([1; 16], "claude", None)]);
        app.sync_remote_terminals(Instant::now());
        assert_eq!(
            app.remote_last_wants.get(&p).map(|(_, w)| w.clone()),
            Some(vec![[1; 16]]),
            "peer {n} got no Wants"
        );
        let host = &app.messaging_hosts()[&pid];
        assert_eq!(host.test_mirror_desired_len(), 1, "peer {n}");

        push(&inbox, InboxEvent::PeerGone { peer: p.clone() });
        app.sync_remote_terminals(Instant::now());
        assert_eq!(app.messaging_hosts()[&pid].test_mirror_desired_len(), 0);
        assert!(app.remote_last_wants.is_empty());
    }
}

/// One sync round with a single listed terminal `[1; 16]` waiting in epoch 1.
fn wait_round(
    app: &mut App,
    inbox: &Arc<Mutex<RemoteInbox>>,
    p: &PeerKey,
    kind: Option<WireWaitKind>,
    text: Option<&str>,
    at: Instant,
) -> Vec<String> {
    let wait = Wait {
        epoch: 1,
        age_ms: 1_000,
        text: text.map(Into::into),
    };
    let kinds = kind.map(|k| ([1; 16], k)).into_iter().collect();
    terminals_with_kinds(inbox, p, vec![state([1; 16], "claude", Some(wait))], kinds);
    app.sync_remote_terminals(at);
    app.test_run_notification_syncs();
    posts(app)
}

fn first_attention(app: &App) -> Attention {
    app.state().attention.values().next().cloned().unwrap()
}

#[test]
fn a_wait_with_a_kind_enters_attention_with_that_kind_and_the_header_says_it() {
    let (mut app, pid, inbox) = fixture();
    app.set_window_active_for_test(false);
    let _ = app.window().test_os_notify_commands();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    let wait = Wait {
        epoch: 1,
        age_ms: 120_000,
        text: None,
    };
    terminals_with_kinds(
        &inbox,
        &p,
        vec![state([1; 16], "claude", Some(wait))],
        vec![([1; 16], WireWaitKind::Done)],
    );
    app.sync_remote_terminals(Instant::now());
    app.test_run_notification_syncs();
    let rt = app.state().remote.of_project(pid).next().unwrap();
    assert_eq!(rt.wait_kind, Some(WaitKind::Done));
    assert_eq!(
        app.state()
            .attention
            .get(&rt.id)
            .and_then(Attention::wait_kind),
        Some(WaitKind::Done)
    );
    let label = remote_status_label(rt, true, Instant::now());
    assert!(
        label.text().starts_with("Turn complete — 2m"),
        "{}",
        label.text()
    );
    assert_eq!(label.tone, StatusTone::Success);
    assert_eq!(posts(&app), vec!["Turn complete".to_string()]);
}

#[test]
fn a_kind_change_in_the_same_epoch_replaces_the_kind_keeps_since_and_posts_again() {
    let (mut app, _pid, inbox) = fixture();
    app.set_window_active_for_test(false);
    let _ = app.window().test_os_notify_commands();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    let t0 = Instant::now();
    let first = wait_round(
        &mut app,
        &inbox,
        &p,
        Some(WireWaitKind::Permission),
        Some("Allow Bash?"),
        t0,
    );
    assert_eq!(first, vec!["Allow Bash?".to_string()]);
    let s0 = first_attention(&app).waiting_since();
    assert!(s0.is_some());

    let second = wait_round(
        &mut app,
        &inbox,
        &p,
        Some(WireWaitKind::Done),
        Some("Allow Bash?"),
        t0 + Duration::from_millis(100),
    );
    // The text did not change, so it is not pushed again; the planner falls back to the kind.
    assert_eq!(second, vec!["Turn complete".to_string()]);
    let a = first_attention(&app);
    assert_eq!(a.wait_kind(), Some(WaitKind::Done));
    assert_eq!(a.waiting_since(), s0, "since must not move");

    for i in 2..5u64 {
        let more = wait_round(
            &mut app,
            &inbox,
            &p,
            Some(WireWaitKind::Done),
            Some("Allow Bash?"),
            t0 + Duration::from_millis(100 * i),
        );
        assert!(more.is_empty(), "{more:?}");
        assert_eq!(first_attention(&app).waiting_since(), s0);
    }
}

#[test]
fn a_text_change_in_the_same_epoch_reaches_the_notification_once() {
    let (mut app, _pid, inbox) = fixture();
    app.set_window_active_for_test(false);
    let _ = app.window().test_os_notify_commands();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    let t0 = Instant::now();
    let k = Some(WireWaitKind::Permission);
    let a = wait_round(&mut app, &inbox, &p, k, Some("Allow Bash?"), t0);
    assert_eq!(a, vec!["Allow Bash?".to_string()]);
    let b = wait_round(&mut app, &inbox, &p, k, Some("Allow Edit?"), t0);
    assert_eq!(b, vec!["Allow Edit?".to_string()]);
    for _ in 0..3 {
        let more = wait_round(&mut app, &inbox, &p, k, Some("Allow Edit?"), t0);
        assert!(more.is_empty(), "{more:?}");
    }
}

#[test]
fn the_same_epoch_with_the_same_kind_and_text_posts_once() {
    let (mut app, _pid, inbox) = fixture();
    app.set_window_active_for_test(false);
    let _ = app.window().test_os_notify_commands();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    let t0 = Instant::now();
    let mut posted = Vec::new();
    let mut since = None;
    for i in 0..10u64 {
        posted.extend(wait_round(
            &mut app,
            &inbox,
            &p,
            Some(WireWaitKind::Question),
            Some("Allow edit?"),
            t0 + Duration::from_millis(100 * i),
        ));
        let a = first_attention(&app);
        assert_eq!(a.wait_kind(), Some(WaitKind::Question));
        if let Some(prev) = since {
            assert_eq!(a.waiting_since(), prev, "since must not move");
        }
        since = Some(a.waiting_since());
    }
    assert_eq!(posted.len(), 1, "{posted:?}");
    assert!(posted[0].contains("Allow edit?"), "{posted:?}");
}

#[test]
fn a_wait_without_a_kind_is_a_plain_hand() {
    let (mut app, pid, inbox) = fixture();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    wait_round(&mut app, &inbox, &p, None, None, Instant::now());
    let rt = app.state().remote.of_project(pid).next().unwrap();
    assert_eq!(rt.wait_kind, None);
    assert_eq!(
        first_attention(&app).wait_kind(),
        Some(WaitKind::Permission)
    );
    let label = remote_status_label(rt, true, Instant::now());
    assert!(
        label.text().starts_with("Waiting for input"),
        "{}",
        label.text()
    );
}

#[test]
fn a_kind_for_an_unlisted_terminal_is_ignored() {
    let (mut app, pid, inbox) = fixture();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    let wait = Wait {
        epoch: 1,
        age_ms: 0,
        text: None,
    };
    terminals_with_kinds(
        &inbox,
        &p,
        vec![state([1; 16], "claude", Some(wait))],
        vec![([9; 16], WireWaitKind::Error)],
    );
    app.sync_remote_terminals(Instant::now());
    let rt = app.state().remote.of_project(pid).next().unwrap();
    assert_eq!(rt.wait_kind, None);
    assert_eq!(
        first_attention(&app).wait_kind(),
        Some(WaitKind::Permission)
    );
}

#[test]
fn sync_tells_the_active_remote_terminal_from_background_ones() {
    use crate::app::ambient::FedSummary;
    let (mut app, pid, inbox) = fixture();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    terminals(
        &inbox,
        &p,
        vec![
            state([1; 16], "claude", None),
            state([2; 16], "build", None),
        ],
    );
    app.sync_remote_terminals(Instant::now());
    let active = app.state().remote.known(&p, [1; 16]).expect("row");
    app.set_active_terminal(active);
    assert_eq!(app.state().remote.of_project(pid).count(), 2);

    inbox
        .lock()
        .unwrap()
        .screens
        .insert((p.clone(), [2; 16]), screen(80, 24, 1));
    assert_eq!(
        app.sync_remote_terminals(Instant::now()),
        FedSummary {
            active: false,
            background: true
        },
        "a background screen"
    );

    inbox
        .lock()
        .unwrap()
        .screens
        .insert((p.clone(), [1; 16]), screen(80, 24, 2));
    assert!(
        app.sync_remote_terminals(Instant::now()).active,
        "the active terminal's screen"
    );

    // An event of the active terminal's peer may change its header.
    push(
        &inbox,
        InboxEvent::PeerStale {
            peer: p.clone(),
            stale: true,
        },
    );
    assert!(app.sync_remote_terminals(Instant::now()).active);
    assert_eq!(
        app.sync_remote_terminals(Instant::now()),
        FedSummary::default(),
        "nothing arrived"
    );
}

/// 1 local terminal and 2 remote rows of one peer in the active project.
fn hidden_fixture() -> (App, ProjectId, PeerKey) {
    let (mut app, pid, inbox) = fixture();
    app.test_seed_active_terminal();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    terminals(
        &inbox,
        &p,
        vec![state([1; 16], "a", None), state([2; 16], "b", None)],
    );
    app.sync_remote_terminals(Instant::now());
    (app, pid, p)
}

#[test]
fn hidden_previews_want_no_remote_screens_but_keep_the_peer() {
    let (mut app, _pid, p) = hidden_fixture();
    assert_eq!(app.remote_wants()[&p], vec![[1; 16], [2; 16]]);
    app.toggle_previews();
    let wants = app.remote_wants();
    assert_eq!(wants.get(&p), Some(&Vec::new()), "{wants:?}");
}

#[test]
fn hidden_previews_still_want_the_active_remote_terminal() {
    let (mut app, pid, p) = hidden_fixture();
    app.toggle_previews();
    let r1 = app
        .state()
        .remote
        .of_project(pid)
        .find(|t| t.remote_id == [1; 16])
        .unwrap()
        .id;
    app.state_mut().active_terminal = Some(r1);
    assert_eq!(app.remote_wants()[&p], vec![[1; 16]]);
}

#[test]
fn toggling_previews_pushes_the_new_wants() {
    let (mut app, _pid, p) = hidden_fixture();
    app.sync_remote_terminals(Instant::now());
    assert_eq!(
        app.remote_last_wants.get(&p).map(|(_, w)| w.clone()),
        Some(vec![[1; 16], [2; 16]])
    );
    app.toggle_previews();
    assert!(
        !app.remote_last_wants.contains_key(&p),
        "an empty Wants went out for the hidden carousel"
    );
}
