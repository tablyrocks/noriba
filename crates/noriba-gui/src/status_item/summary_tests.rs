use super::*;
use crate::attention::{Attention, AttentionSource};
use crate::messaging::mirror_watch::PeerKey;
use crate::session::session_with_fake;
use crate::state::project::{TerminalSpec, TerminalStatus};
use crate::state::remote::{LinkState, RemoteTerminal};
use crate::state::session_status::{ExitInfo, SessionStatus};
use crate::state::shell_choice::ShellChoice;
use noriba_gallery::widgets::WaitKind;
use noriba_messaging::mirror::{HostOs, WireCursor, WireStatus};
use std::time::Duration;

/// Two projects "alpha" and "beta", both without terminals.
fn two_projects() -> AppState {
    let (mut state, _) = AppState::seeded();
    state.projects[0].name = "alpha".into();
    state.projects[0].terminals.clear();
    state.add_project("beta".into());
    state
}

fn local(state: &mut AppState, project: usize, name: &str, status: TerminalStatus) -> TerminalId {
    let id = TerminalId::new();
    state.projects[project].terminals.push(TerminalSpec {
        id,
        shell: ShellChoice::platform_default(),
        name: name.into(),
        cwd: None,
        status,
    });
    id
}

fn remote(
    state: &mut AppState,
    project: usize,
    name: &str,
    status: WireStatus,
    link: LinkState,
) -> TerminalId {
    let peer = PeerKey { instance: [1; 16] };
    let tid = state.remote.id_for(&peer, [9; 16]);
    state.remote.insert(RemoteTerminal {
        id: tid,
        remote_id: [9; 16],
        project: state.projects[project].id,
        peer,
        host: "penkichi".into(),
        os: HostOs::MacOs,
        role: "mac".into(),
        name: name.into(),
        cols: 80,
        lines: 24,
        status,
        waiting_since: None,
        wait_epoch: None,
        wait_kind: None,
        wait_text: None,
        shares_screen: true,
        rows: Vec::new(),
        cursor: WireCursor {
            col: 0,
            row: 0,
            visible: false,
            style: 0,
        },
        generation: 0,
        last_frame: Instant::now(),
        link,
    });
    tid
}

fn wait(state: &mut AppState, tid: TerminalId, since: Instant, kind: WaitKind) {
    state.attention.insert(
        tid,
        Attention::Waiting {
            since,
            source: AttentionSource::Title,
            kind,
        },
    );
}

fn running_session(by: RunBy) -> Session {
    let (mut s, _) = session_with_fake(80, 24);
    s.set_status(SessionStatus::Running {
        command: None,
        start: Instant::now(),
        by,
    });
    s
}

fn summarize(
    state: &AppState,
    sessions: &HashMap<TerminalId, Session>,
    texts: &HashMap<TerminalId, String>,
    hide_body: bool,
    now: Instant,
) -> StatusSummary {
    build_status_summary(
        &SummaryInput {
            state,
            sessions,
            wait_texts: texts,
            hide_body,
        },
        now,
    )
}

fn plain(state: &AppState) -> StatusSummary {
    summarize(
        state,
        &HashMap::new(),
        &HashMap::new(),
        false,
        Instant::now(),
    )
}

fn failure(code: i32) -> ExitInfo {
    ExitInfo {
        exit_code: code,
        command: None,
        duration: Duration::ZERO,
        finished_at: std::time::SystemTime::now(),
    }
}

#[test]
fn waits_from_all_projects_and_remotes_are_needs_you_oldest_first() {
    let now = Instant::now();
    let mut state = two_projects();
    let a = local(&mut state, 0, "build", TerminalStatus::Alive);
    let b = local(&mut state, 1, "server", TerminalStatus::Alive);
    let r = remote(&mut state, 1, "agent", WireStatus::Idle, LinkState::Live);
    wait(
        &mut state,
        a,
        now - Duration::from_secs(60),
        WaitKind::Permission,
    );
    wait(
        &mut state,
        b,
        now - Duration::from_secs(7200),
        WaitKind::Question,
    );
    wait(
        &mut state,
        r,
        now - Duration::from_secs(3600),
        WaitKind::Auth,
    );
    let summary = summarize(&state, &HashMap::new(), &HashMap::new(), false, now);
    let rows = &summary.needs_you;
    assert_eq!(
        rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(),
        ["beta / server", "beta / agent", "alpha / build"]
    );
    assert_eq!(rows[0].badge, BadgeKind::AttentionQuestion);
    assert_eq!(rows[0].age.as_deref(), Some("2h"));
    assert_eq!(rows[1].badge, BadgeKind::AttentionAuth);
    assert_eq!(rows[1].host.as_deref(), Some("penkichi"));
    assert_eq!(rows[2].badge, BadgeKind::Attention);
    assert_eq!(rows[2].host, None);
    assert_eq!(rows[2].age.as_deref(), Some("1m"));
}

#[test]
fn done_and_error_waits_count_as_needs_you() {
    let now = Instant::now();
    let mut state = two_projects();
    let a = local(&mut state, 0, "a", TerminalStatus::Alive);
    let b = local(&mut state, 0, "b", TerminalStatus::Alive);
    wait(&mut state, a, now, WaitKind::Done);
    wait(&mut state, b, now, WaitKind::Error);
    let summary = plain(&state);
    assert_eq!(summary.tray_state(), TrayState::NeedsYou(2));
    assert_eq!(summary.needs_you[0].badge, BadgeKind::AttentionDone);
    assert_eq!(summary.needs_you[1].badge, BadgeKind::AttentionError);
}

#[test]
fn agent_working_excludes_processes_and_waiting_terminals() {
    let mut state = two_projects();
    let agent = local(&mut state, 0, "agent", TerminalStatus::Alive);
    let process = local(&mut state, 0, "make", TerminalStatus::Alive);
    let waiting = local(&mut state, 1, "waiting", TerminalStatus::Alive);
    let r = remote(
        &mut state,
        1,
        "far",
        WireStatus::AgentWorking,
        LinkState::Live,
    );
    wait(&mut state, waiting, Instant::now(), WaitKind::Permission);
    let mut sessions = HashMap::new();
    sessions.insert(agent, running_session(RunBy::Agent));
    sessions.insert(process, running_session(RunBy::Process));
    sessions.insert(waiting, running_session(RunBy::Agent));
    let summary = summarize(&state, &sessions, &HashMap::new(), false, Instant::now());
    assert_eq!(
        summary
            .agent_working
            .iter()
            .map(|r| (r.tid, r.badge))
            .collect::<Vec<_>>(),
        [(agent, BadgeKind::Running), (r, BadgeKind::Running)]
    );
    assert_eq!(summary.needs_you.len(), 1);
    assert_eq!(summary.tray_state(), TrayState::NeedsYou(1));
}

#[test]
fn other_lists_failed_dead_bell_stale_then_processes_and_never_idle_shells() {
    let mut state = two_projects();
    let idle = local(&mut state, 0, "idle", TerminalStatus::Alive);
    let process = local(&mut state, 0, "make", TerminalStatus::Alive);
    let bell = local(&mut state, 0, "bell", TerminalStatus::Alive);
    let dead = local(
        &mut state,
        0,
        "dead",
        TerminalStatus::Dead {
            exit_code: Some(1),
            signal: None,
        },
    );
    let failed = local(&mut state, 1, "failed", TerminalStatus::Alive);
    let stale = remote(&mut state, 1, "stale", WireStatus::Idle, LinkState::Stale);
    state.unread_bells.insert(bell);
    state.unread_failures.insert(failed, failure(2));
    let mut sessions = HashMap::new();
    sessions.insert(process, running_session(RunBy::Process));
    let summary = summarize(&state, &sessions, &HashMap::new(), false, Instant::now());
    assert_eq!(
        summary
            .other
            .iter()
            .map(|r| (r.tid, r.badge))
            .collect::<Vec<_>>(),
        [
            (failed, BadgeKind::Failed),
            (dead, BadgeKind::Dead),
            (bell, BadgeKind::Bell),
            (stale, BadgeKind::RemoteStale),
            (process, BadgeKind::Process),
        ]
    );
    assert!(summary.rows().all(|r| r.tid != idle));
}

#[test]
fn a_stale_remote_agent_is_other_and_calm() {
    let mut state = two_projects();
    let r = remote(
        &mut state,
        0,
        "far",
        WireStatus::AgentWorking,
        LinkState::Stale,
    );
    let summary = plain(&state);
    assert!(summary.agent_working.is_empty());
    assert_eq!(
        summary
            .other
            .iter()
            .map(|r| (r.tid, r.badge))
            .collect::<Vec<_>>(),
        [(r, BadgeKind::RemoteStale)]
    );
    assert_eq!(summary.tray_state(), TrayState::Calm);
}

#[test]
fn hide_body_uses_the_fallback_text() {
    let mut state = two_projects();
    let a = local(&mut state, 0, "a", TerminalStatus::Alive);
    wait(&mut state, a, Instant::now(), WaitKind::Question);
    let mut texts = HashMap::new();
    texts.insert(a, "Which database?".to_string());
    let shown = summarize(&state, &HashMap::new(), &texts, false, Instant::now());
    assert_eq!(
        shown.needs_you[0].detail.as_deref(),
        Some("Which database?")
    );
    let hidden = summarize(&state, &HashMap::new(), &texts, true, Instant::now());
    assert_eq!(hidden.needs_you[0].detail.as_deref(), Some("Question"));
}

#[test]
fn a_remote_wait_uses_the_text_of_the_remote_terminal() {
    let mut state = two_projects();
    let r = remote(&mut state, 0, "far", WireStatus::Idle, LinkState::Live);
    state.remote.get_mut(r).expect("remote").wait_text = Some("Allow rm?".into());
    wait(&mut state, r, Instant::now(), WaitKind::Permission);
    assert_eq!(
        plain(&state).needs_you[0].detail.as_deref(),
        Some("Allow rm?")
    );
}

#[test]
fn failed_detail_names_the_exit_code() {
    let mut state = two_projects();
    let a = local(&mut state, 0, "a", TerminalStatus::Alive);
    state.unread_failures.insert(a, failure(1));
    let summary = plain(&state);
    assert_eq!(summary.other[0].detail.as_deref(), Some("exited 1"));
    assert_eq!(summary.other[0].age, None);
}

#[test]
fn processes_alone_are_calm() {
    let mut state = two_projects();
    let p = local(&mut state, 0, "make", TerminalStatus::Alive);
    let mut sessions = HashMap::new();
    sessions.insert(p, running_session(RunBy::Process));
    let summary = summarize(&state, &sessions, &HashMap::new(), false, Instant::now());
    assert_eq!(summary.other.len(), 1);
    assert_eq!(summary.tray_state(), TrayState::Calm);
    assert_eq!(summary.tooltip(), "noriba");
}

#[test]
fn tooltip_and_count_label() {
    let now = Instant::now();
    let mut state = two_projects();
    let a = local(&mut state, 0, "a", TerminalStatus::Alive);
    let b = local(&mut state, 0, "b", TerminalStatus::Alive);
    let c = local(&mut state, 0, "c", TerminalStatus::Alive);
    let mut sessions = HashMap::new();
    sessions.insert(c, running_session(RunBy::Agent));
    let working = summarize(&state, &sessions, &HashMap::new(), false, now);
    assert_eq!(working.tray_state(), TrayState::Working);
    assert_eq!(working.tooltip(), "noriba — 1 agent working");
    wait(&mut state, a, now, WaitKind::Permission);
    wait(&mut state, b, now, WaitKind::Error);
    let both = summarize(&state, &sessions, &HashMap::new(), false, now);
    assert_eq!(both.tooltip(), "noriba — 2 need you · 1 agent working");
    let needs_only = summarize(&state, &HashMap::new(), &HashMap::new(), false, now);
    assert_eq!(needs_only.tooltip(), "noriba — 2 need you");
    assert_eq!(count_label(9), "9");
    assert_eq!(count_label(10), "9+");
    assert_eq!(count_label(1), "1");
}

#[test]
fn each_terminal_appears_once() {
    let mut state = two_projects();
    let agent = local(&mut state, 0, "agent", TerminalStatus::Alive);
    let waiting = local(&mut state, 0, "waiting", TerminalStatus::Alive);
    let process = local(&mut state, 1, "make", TerminalStatus::Alive);
    state.unread_bells.insert(agent);
    state.unread_bells.insert(waiting);
    state.unread_bells.insert(process);
    wait(&mut state, waiting, Instant::now(), WaitKind::Permission);
    let mut sessions = HashMap::new();
    sessions.insert(agent, running_session(RunBy::Agent));
    sessions.insert(waiting, running_session(RunBy::Agent));
    sessions.insert(process, running_session(RunBy::Process));
    let summary = summarize(&state, &sessions, &HashMap::new(), false, Instant::now());
    assert_eq!(summary.agent_working.len(), 1);
    assert_eq!(summary.agent_working[0].tid, agent);
    assert_eq!(summary.needs_you.len(), 1);
    assert_eq!(summary.other.len(), 1);
    assert_eq!(summary.other[0].badge, BadgeKind::Bell);
    let tids: Vec<_> = summary.rows().map(|r| r.tid).collect();
    let unique: std::collections::HashSet<_> = tids.iter().collect();
    assert_eq!(tids.len(), unique.len());
}
