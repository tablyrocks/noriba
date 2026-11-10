use super::*;
use crate::attention::{Attention, AttentionSource};
use crate::messaging::mirror_watch::PeerKey;
use crate::session::session_with_fake;
use crate::state::project::{TerminalSpec, TerminalStatus};
use crate::state::remote::{LinkState, RemoteTerminal};
use crate::state::session_status::{ExitInfo, SessionStatus};
use crate::state::shell_choice::ShellChoice;
use noriba_gallery::widgets::status_popup::PopupMark;
use noriba_gallery::widgets::{BadgeKind, StatusDot, WaitKind};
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
        home: None,
        id,
        shell: ShellChoice::platform_default(),
        name: name.into(),
        cwd: None,
        status,
        messaging: None,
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

fn idle_agent_session() -> Session {
    let (mut s, fake) = session_with_fake(80, 24);
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7501;state=idle\x07");
    s.pump();
    s.sync_program_status();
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

fn marks(rows: &[StatusRow]) -> Vec<(TerminalId, PopupMark)> {
    rows.iter().map(|r| (r.tid, r.mark)).collect()
}

#[test]
fn waits_from_all_projects_and_remotes_are_waiting_oldest_first() {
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
    let rows = &summary.waiting;
    assert_eq!(
        rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(),
        ["beta / server", "beta / agent", "alpha / build"]
    );
    assert!(
        rows.iter()
            .all(|r| r.mark == PopupMark::Dot(StatusDot::Waiting))
    );
    assert_eq!(rows[0].age.as_deref(), Some("2h"));
    assert_eq!(rows[1].host.as_deref(), Some("penkichi"));
    assert_eq!(rows[2].host, None);
    assert_eq!(rows[2].age.as_deref(), Some("1m"));
}

#[test]
fn tray_state_follows_the_rail_priority() {
    let now = Instant::now();
    let mut state = two_projects();
    let question = local(&mut state, 0, "question", TerminalStatus::Alive);
    let done = local(&mut state, 0, "done", TerminalStatus::Alive);
    let error = local(&mut state, 1, "error", TerminalStatus::Alive);
    let agent = local(&mut state, 1, "agent", TerminalStatus::Alive);
    let process = local(&mut state, 1, "make", TerminalStatus::Alive);
    let mut sessions = HashMap::new();
    sessions.insert(agent, running_session(RunBy::Agent));
    sessions.insert(process, running_session(RunBy::Process));
    let at = |state: &AppState, sessions: &HashMap<TerminalId, Session>| {
        summarize(state, sessions, &HashMap::new(), false, now).tray_state()
    };
    let mut only_process = HashMap::new();
    only_process.insert(process, running_session(RunBy::Process));
    assert_eq!(at(&state, &only_process), TrayState::Calm);
    assert_eq!(at(&state, &sessions), TrayState::Running);
    wait(&mut state, done, now, WaitKind::Done);
    assert_eq!(at(&state, &sessions), TrayState::Done);
    wait(&mut state, error, now, WaitKind::Error);
    assert_eq!(at(&state, &sessions), TrayState::Error);
    wait(&mut state, question, now, WaitKind::Question);
    assert_eq!(at(&state, &sessions), TrayState::Waiting(1));
}

#[test]
fn done_and_error_waits_have_their_own_sections() {
    let now = Instant::now();
    let mut state = two_projects();
    let a = local(&mut state, 0, "a", TerminalStatus::Alive);
    let b = local(&mut state, 0, "b", TerminalStatus::Alive);
    wait(&mut state, a, now, WaitKind::Done);
    wait(&mut state, b, now, WaitKind::Error);
    let summary = plain(&state);
    assert!(summary.waiting.is_empty());
    assert_eq!(marks(&summary.done), [(a, PopupMark::Dot(StatusDot::Done))]);
    assert_eq!(
        marks(&summary.error),
        [(b, PopupMark::Dot(StatusDot::Error))]
    );
    assert_eq!(summary.error[0].age.as_deref(), Some("<1m"));
}

#[test]
fn unread_failures_list_under_error() {
    let now = Instant::now();
    let mut state = two_projects();
    let failed = local(&mut state, 0, "failed", TerminalStatus::Alive);
    let errored = local(&mut state, 1, "errored", TerminalStatus::Alive);
    state.unread_failures.insert(failed, failure(2));
    wait(&mut state, errored, now, WaitKind::Error);
    let summary = plain(&state);
    // The timed Error wait first, the failure (no wait age) after it.
    assert_eq!(
        marks(&summary.error),
        [
            (errored, PopupMark::Dot(StatusDot::Error)),
            (failed, PopupMark::Dot(StatusDot::Failed)),
        ]
    );
    assert_eq!(summary.error[1].detail.as_deref(), Some("exited 2"));
    assert_eq!(summary.error[1].age, None);
    assert!(summary.other.is_empty());
    assert_eq!(summary.tray_state(), TrayState::Error);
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
    let running = PopupMark::Dot(StatusDot::Running);
    assert_eq!(
        marks(&summary.agent_working),
        [(agent, running), (r, running)]
    );
    assert_eq!(summary.waiting.len(), 1);
    assert_eq!(summary.tray_state(), TrayState::Waiting(1));
}

#[test]
fn other_lists_dead_bell_stale_then_processes_and_never_idle_shells() {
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
    let stale = remote(&mut state, 1, "stale", WireStatus::Idle, LinkState::Stale);
    state.unread_bells.insert(bell);
    let mut sessions = HashMap::new();
    sessions.insert(process, running_session(RunBy::Process));
    let summary = summarize(&state, &sessions, &HashMap::new(), false, Instant::now());
    assert_eq!(
        marks(&summary.other),
        [
            (dead, PopupMark::Badge(BadgeKind::Dead)),
            (bell, PopupMark::Badge(BadgeKind::Bell)),
            (stale, PopupMark::Badge(BadgeKind::RemoteStale)),
            (process, PopupMark::Dot(StatusDot::Process)),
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
        marks(&summary.other),
        [(r, PopupMark::Badge(BadgeKind::RemoteStale))]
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
    assert_eq!(shown.waiting[0].detail.as_deref(), Some("Which database?"));
    let hidden = summarize(&state, &HashMap::new(), &texts, true, Instant::now());
    assert_eq!(hidden.waiting[0].detail.as_deref(), Some("Question"));
}

#[test]
fn a_remote_wait_uses_the_text_of_the_remote_terminal() {
    let mut state = two_projects();
    let r = remote(&mut state, 0, "far", WireStatus::Idle, LinkState::Live);
    state.remote.get_mut(r).expect("remote").wait_text = Some("Allow rm?".into());
    wait(&mut state, r, Instant::now(), WaitKind::Permission);
    assert_eq!(
        plain(&state).waiting[0].detail.as_deref(),
        Some("Allow rm?")
    );
}

#[test]
fn failed_detail_names_the_exit_code() {
    let mut state = two_projects();
    let a = local(&mut state, 0, "a", TerminalStatus::Alive);
    state.unread_failures.insert(a, failure(1));
    let summary = plain(&state);
    assert_eq!(summary.error[0].detail.as_deref(), Some("exited 1"));
    assert_eq!(summary.error[0].age, None);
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
fn tooltip_counts_each_state() {
    let now = Instant::now();
    let mut state = two_projects();
    let a = local(&mut state, 0, "a", TerminalStatus::Alive);
    let b = local(&mut state, 0, "b", TerminalStatus::Alive);
    let c = local(&mut state, 0, "c", TerminalStatus::Alive);
    let d = local(&mut state, 1, "d", TerminalStatus::Alive);
    let mut sessions = HashMap::new();
    sessions.insert(c, running_session(RunBy::Agent));
    let working = summarize(&state, &sessions, &HashMap::new(), false, now);
    assert_eq!(working.tooltip(), "noriba — 1 agent working");
    wait(&mut state, a, now, WaitKind::Question);
    wait(&mut state, b, now, WaitKind::Error);
    wait(&mut state, d, now, WaitKind::Done);
    let s = summarize(&state, &sessions, &HashMap::new(), false, now);
    assert_eq!(
        s.tooltip(),
        "noriba — 1 waiting · 1 error · 1 done · 1 agent working"
    );
    let no_agent = summarize(&state, &HashMap::new(), &HashMap::new(), false, now);
    assert_eq!(no_agent.tooltip(), "noriba — 1 waiting · 1 error · 1 done");
    assert_eq!(count_label(9), "9");
    assert_eq!(count_label(10), "9+");
    assert_eq!(count_label(1), "1");
}

#[test]
fn each_terminal_is_listed_once_in_rail_order() {
    let now = Instant::now();
    let mut state = two_projects();
    let agent = local(&mut state, 0, "agent", TerminalStatus::Alive);
    let waiting = local(&mut state, 0, "waiting", TerminalStatus::Alive);
    let errored = local(&mut state, 0, "errored", TerminalStatus::Alive);
    let done = local(&mut state, 1, "done", TerminalStatus::Alive);
    let standby = local(&mut state, 1, "standby", TerminalStatus::Alive);
    let process = local(&mut state, 1, "make", TerminalStatus::Alive);
    for tid in [agent, waiting, errored, done, standby, process] {
        state.unread_bells.insert(tid);
    }
    // A wait outranks an unread failure, an Error an unread Done, an unread failure a Done.
    state.unread_failures.insert(waiting, failure(1));
    state.unread_failures.insert(done, failure(3));
    wait(&mut state, waiting, now, WaitKind::Permission);
    wait(&mut state, errored, now, WaitKind::Error);
    wait(&mut state, done, now, WaitKind::Done);
    let mut sessions = HashMap::new();
    sessions.insert(agent, running_session(RunBy::Agent));
    sessions.insert(waiting, running_session(RunBy::Agent));
    sessions.insert(done, running_session(RunBy::Agent));
    sessions.insert(standby, idle_agent_session());
    sessions.insert(process, running_session(RunBy::Process));
    let summary = summarize(&state, &sessions, &HashMap::new(), false, now);
    assert_eq!(
        marks(&summary.waiting),
        [(waiting, PopupMark::Dot(StatusDot::Waiting))]
    );
    assert_eq!(
        marks(&summary.error),
        [
            (errored, PopupMark::Dot(StatusDot::Error)),
            (done, PopupMark::Dot(StatusDot::Failed)),
        ]
    );
    assert!(summary.done.is_empty());
    assert_eq!(
        marks(&summary.agent_working),
        [(agent, PopupMark::Dot(StatusDot::Running))]
    );
    assert_eq!(
        marks(&summary.agent_standby),
        [(standby, PopupMark::Dot(StatusDot::AgentIdle))]
    );
    assert_eq!(
        marks(&summary.other),
        [(process, PopupMark::Badge(BadgeKind::Bell))]
    );
    let tids: Vec<_> = summary.rows().map(|r| r.tid).collect();
    assert_eq!(tids, [waiting, errored, done, agent, standby, process]);
}

#[test]
fn agent_standby_from_local_and_remote_are_agent_standby() {
    let now = Instant::now();
    let mut state = two_projects();
    let local_idle = local(&mut state, 0, "claude", TerminalStatus::Alive);
    let remote_idle = remote(
        &mut state,
        1,
        "remote_agent",
        WireStatus::AgentIdle,
        LinkState::Live,
    );
    let mut sessions = HashMap::new();
    sessions.insert(local_idle, idle_agent_session());

    let summary = summarize(&state, &sessions, &HashMap::new(), false, now);
    assert_eq!(
        marks(&summary.agent_standby),
        [
            (local_idle, PopupMark::Dot(StatusDot::AgentIdle)),
            (remote_idle, PopupMark::Dot(StatusDot::AgentIdle)),
        ]
    );
    assert_eq!(summary.tooltip(), "noriba — 2 agent standby");
}
