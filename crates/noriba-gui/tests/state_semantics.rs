#![cfg(target_os = "windows")]

use noriba_gui::app::App;
use noriba_gui::dispatch::WidgetAction;
use noriba_gui::session::session_with_fake;
use noriba_gui::state::app_state::{AppState, ToastItem};
use noriba_gui::state::ids::{ProjectId, TerminalId};
use noriba_gui::state::project::{DEFAULT_PROJECT_NAME, Project, TerminalSpec, TerminalStatus};
use noriba_gui::state::session_status::{CommandRecord, ExitInfo, RunBy, SessionStatus};
use noriba_gui::state::shell_choice::ShellChoice;
use noriba_pty::FakePty;
use noriba_terminal::ShellIntegrationEvent;
use std::time::{Duration, Instant};

fn terminal_spec(id: TerminalId) -> TerminalSpec {
    TerminalSpec::plant_with_id(id, ShellChoice::PowerShell5, None)
}

#[test]
fn seeded_produces_a_default_project_with_the_general_name() {
    let (s, pid) = AppState::seeded();
    assert_eq!(s.projects.len(), 1);
    assert_eq!(s.projects[0].id, pid);
    assert_eq!(s.projects[0].name, DEFAULT_PROJECT_NAME);
    assert!(s.projects[0].is_default);
    assert_eq!(s.active_project, Some(pid));
    assert!(s.active_terminal.is_none());
}

#[test]
fn find_project_of_returns_the_owner() {
    let (mut s, first_pid) = AppState::seeded();
    let second = Project {
        id: noriba_gui::state::ids::ProjectId::new(),
        name: "Second".into(),
        is_default: false,
        passcode: None,
        previews_hidden: None,
        terminals: vec![],
    };
    let second_pid = second.id;
    s.projects.push(second);

    let tid = TerminalId::new();
    s.projects[1].terminals.push(terminal_spec(tid));

    assert_eq!(s.find_project_of(tid), Some(second_pid));
    assert_ne!(s.find_project_of(tid), Some(first_pid));
}

#[test]
fn find_project_of_returns_none_when_absent() {
    let (s, _pid) = AppState::seeded();
    assert_eq!(s.find_project_of(TerminalId::new()), None);
}

#[test]
fn close_terminal_transfers_active_right_first() {
    let (mut s, _pid) = AppState::seeded();
    let a = TerminalId::new();
    let b = TerminalId::new();
    let c = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(a));
    s.projects[0].terminals.push(terminal_spec(b));
    s.projects[0].terminals.push(terminal_spec(c));
    s.set_active_terminal(b);

    let new_active = s.close_terminal(b);
    assert_eq!(new_active, Some(c));
    assert_eq!(s.active_terminal, Some(c));
    assert_eq!(s.projects[0].terminals.len(), 2);
}

#[test]
fn close_terminal_falls_back_to_left_when_no_right() {
    let (mut s, _pid) = AppState::seeded();
    let a = TerminalId::new();
    let b = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(a));
    s.projects[0].terminals.push(terminal_spec(b));
    s.set_active_terminal(b);

    let new_active = s.close_terminal(b);
    assert_eq!(new_active, Some(a));
    assert_eq!(s.active_terminal, Some(a));
    assert_eq!(s.projects[0].terminals.len(), 1);
}

#[test]
fn close_terminal_returns_none_when_last_terminal_closed() {
    let (mut s, _pid) = AppState::seeded();
    let a = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(a));
    s.set_active_terminal(a);

    let new_active = s.close_terminal(a);
    assert_eq!(new_active, None);
    assert_eq!(s.active_terminal, None);
    assert!(s.projects[0].terminals.is_empty());
}

#[test]
fn set_active_terminal_updates_both_ids_and_mrus_the_owner_project() {
    let (mut s, first_pid) = AppState::seeded();
    let mut second = Project {
        id: noriba_gui::state::ids::ProjectId::new(),
        name: "Second".into(),
        is_default: false,
        passcode: None,
        previews_hidden: None,
        terminals: vec![],
    };
    let second_pid = second.id;
    let t1 = TerminalId::new();
    let t2 = TerminalId::new();
    second.terminals.push(terminal_spec(t1));
    second.terminals.push(terminal_spec(t2));
    s.projects.push(second);

    assert_eq!(s.projects[0].id, first_pid);

    s.set_active_terminal(t2);

    assert_eq!(s.active_terminal, Some(t2));
    assert_eq!(s.active_project, Some(second_pid));
    assert_eq!(s.project_mru[0], second_pid);
    assert_eq!(
        s.projects[0].id, first_pid,
        "the display order never changes"
    );
}

#[test]
fn set_active_terminal_is_idempotent_when_already_active() {
    let (mut s, _pid) = AppState::seeded();
    let a = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(a));

    s.set_active_terminal(a);
    s.set_active_terminal(a);

    assert_eq!(s.active_terminal, Some(a));
    assert_eq!(s.projects[0].terminals.len(), 1);
}

#[test]
fn set_active_project_leaves_terminal_active_if_still_owned() {
    let (mut s, first_pid) = AppState::seeded();
    let a = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(a));
    let second = Project {
        id: noriba_gui::state::ids::ProjectId::new(),
        name: "Second".into(),
        is_default: false,
        passcode: None,
        previews_hidden: None,
        terminals: vec![],
    };
    s.projects.push(second);
    s.set_active_terminal(a);

    s.set_active_project(first_pid);

    assert_eq!(s.active_terminal, Some(a));
    assert_eq!(s.active_project, Some(first_pid));
    assert_eq!(s.projects[0].id, first_pid);
}

#[test]
fn set_active_project_activates_first_terminal_of_new_project() {
    let (mut s, first_pid) = AppState::seeded();
    let t1 = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(t1));
    let mut second = Project {
        id: noriba_gui::state::ids::ProjectId::new(),
        name: "Second".into(),
        is_default: false,
        passcode: None,
        previews_hidden: None,
        terminals: vec![],
    };
    let second_pid = second.id;
    let t2 = TerminalId::new();
    let t3 = TerminalId::new();
    second.terminals.push(terminal_spec(t2));
    second.terminals.push(terminal_spec(t3));
    s.projects.push(second);
    s.set_active_terminal(t1);
    assert_eq!(s.active_project, Some(first_pid));
    assert_eq!(s.active_terminal, Some(t1));

    s.set_active_project(second_pid);

    assert_eq!(s.active_terminal, Some(t2));
    assert_eq!(s.active_project, Some(second_pid));
    assert_eq!(s.project_mru[0], second_pid);
}

#[test]
fn set_active_project_clears_terminal_if_new_project_has_no_terminals() {
    let (mut s, first_pid) = AppState::seeded();
    let t1 = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(t1));
    let second = Project {
        id: noriba_gui::state::ids::ProjectId::new(),
        name: "Second".into(),
        is_default: false,
        passcode: None,
        previews_hidden: None,
        terminals: vec![],
    };
    let second_pid = second.id;
    s.projects.push(second);
    s.set_active_terminal(t1);
    assert_eq!(s.active_project, Some(first_pid));
    assert_eq!(s.active_terminal, Some(t1));

    s.set_active_project(second_pid);

    assert_eq!(s.active_terminal, None);
    assert_eq!(s.active_project, Some(second_pid));
    assert_eq!(s.project_mru[0], second_pid);
}

#[test]
fn close_terminal_returning_new_active_matches_set_active_terminal_call() {
    // App::close_terminal's contract: it calls state.close_terminal(tid)
    // and trusts the return value without a follow-up set_active_terminal
    // call. This proves that contract holds — the return value already
    // equals the post-call active_terminal, and re-asserting it via
    // set_active_terminal is a no-op.
    let (mut s, _pid) = AppState::seeded();
    let a = TerminalId::new();
    let b = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(a));
    s.projects[0].terminals.push(terminal_spec(b));
    s.set_active_terminal(a);

    let new_active = s.close_terminal(a);
    assert_eq!(new_active, Some(b));
    assert_eq!(s.active_terminal, new_active);

    s.set_active_terminal(new_active.unwrap());
    assert_eq!(s.active_terminal, new_active);
    assert_eq!(s.projects[0].id, s.active_project.unwrap());
}

#[test]
fn ensure_preview_visible_no_op_if_already_visible() {
    let (mut s, _pid) = AppState::seeded();
    let ids: Vec<TerminalId> = (0..5).map(|_| TerminalId::new()).collect();
    for id in &ids {
        s.projects[0].terminals.push(terminal_spec(*id));
    }
    s.preview_visible_count = 3;
    s.preview_scroll_offset = 1;

    s.ensure_preview_visible(ids[2]); // index 2 is already within [1, 4)

    assert_eq!(s.preview_scroll_offset, 1);
}

#[test]
fn ensure_preview_visible_shifts_right_when_active_beyond_offset() {
    let (mut s, _pid) = AppState::seeded();
    let ids: Vec<TerminalId> = (0..6).map(|_| TerminalId::new()).collect();
    for id in &ids {
        s.projects[0].terminals.push(terminal_spec(*id));
    }
    s.preview_visible_count = 3;
    s.preview_scroll_offset = 0;

    s.ensure_preview_visible(ids[5]); // index 5 >= offset(0) + visible(3)

    assert_eq!(s.preview_scroll_offset, 3);
}

#[test]
fn ensure_preview_visible_shifts_left_when_active_before_offset() {
    let (mut s, _pid) = AppState::seeded();
    let ids: Vec<TerminalId> = (0..6).map(|_| TerminalId::new()).collect();
    for id in &ids {
        s.projects[0].terminals.push(terminal_spec(*id));
    }
    s.preview_visible_count = 3;
    s.preview_scroll_offset = 4;

    s.ensure_preview_visible(ids[1]); // index 1 < offset(4)

    assert_eq!(s.preview_scroll_offset, 1);
}

#[test]
fn ensure_preview_visible_when_fewer_terminals_than_visible_clamps_to_zero() {
    let (mut s, _pid) = AppState::seeded();
    let ids: Vec<TerminalId> = (0..2).map(|_| TerminalId::new()).collect();
    for id in &ids {
        s.projects[0].terminals.push(terminal_spec(*id));
    }
    s.preview_visible_count = 5;
    s.preview_scroll_offset = 0;

    s.ensure_preview_visible(ids[1]); // every index is already < visible_count

    assert_eq!(s.preview_scroll_offset, 0);
}

#[test]
fn carousel_prev_saturates_at_zero() {
    let (mut s, _pid) = AppState::seeded();
    s.preview_scroll_offset = 0;

    s.carousel_prev();

    assert_eq!(s.preview_scroll_offset, 0);
}

#[test]
fn carousel_next_clamps_to_max_offset() {
    let (mut s, _pid) = AppState::seeded();
    // 6 sessions, 3 visible -> max offset is 3.
    s.preview_visible_count = 3;
    s.preview_scroll_offset = 3;

    s.carousel_next(6);

    assert_eq!(s.preview_scroll_offset, 3);
}

#[test]
fn close_terminal_leaves_active_alone_when_closing_a_different_terminal() {
    let (mut s, _pid) = AppState::seeded();
    let a = TerminalId::new();
    let b = TerminalId::new();
    let c = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(a));
    s.projects[0].terminals.push(terminal_spec(b));
    s.projects[0].terminals.push(terminal_spec(c));
    s.set_active_terminal(a);

    let new_active = s.close_terminal(c);
    assert_eq!(new_active, Some(b));
    assert_eq!(s.active_terminal, Some(a));
    assert_eq!(s.projects[0].terminals.len(), 2);
}

#[test]
fn activating_a_project_keeps_the_display_order_and_moves_it_to_the_mru_front() {
    let (mut s, general) = AppState::seeded();
    let b = s.add_project("b".into());
    let c = s.add_project("c".into());
    s.seed_project_mru();
    s.set_active_project(c);
    assert_eq!(
        s.projects.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![general, b, c]
    );
    assert_eq!(s.project_mru, vec![c, general, b]);
    assert!(s.sidebar_reveal_pending);
}

#[test]
fn set_active_project_returns_to_the_last_seen_terminal_of_that_project() {
    let (mut s, _general) = AppState::seeded();
    let b = s.add_project("b".into());
    let (b1, b2) = (TerminalId::new(), TerminalId::new());
    s.projects[1]
        .terminals
        .extend([terminal_spec(b1), terminal_spec(b2)]);
    let g1 = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(g1));
    s.set_active_terminal(b2);
    s.set_active_terminal(g1);
    s.set_active_project(b);
    assert_eq!(
        s.active_terminal,
        Some(b2),
        "the last seen terminal, not the first"
    );
    let c = s.add_project("c".into());
    let c1 = TerminalId::new();
    s.projects[2].terminals.push(terminal_spec(c1));
    s.set_active_project(c);
    assert_eq!(
        s.active_terminal,
        Some(c1),
        "a never-visited project falls back to its first terminal"
    );
}

#[test]
fn a_closed_last_seen_terminal_falls_back_to_the_first() {
    let (mut s, _general) = AppState::seeded();
    let b = s.add_project("b".into());
    let (b1, b2) = (TerminalId::new(), TerminalId::new());
    s.projects[1]
        .terminals
        .extend([terminal_spec(b1), terminal_spec(b2)]);
    let g1 = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(g1));
    s.set_active_terminal(b2);
    s.set_active_terminal(g1);
    s.close_terminal(b2);
    s.set_active_project(b);
    assert_eq!(s.active_terminal, Some(b1));
    assert_eq!(s.last_active_terminal.get(&b), Some(&b1));
}

#[test]
fn cycle_step_uses_the_last_seen_terminal_and_does_not_touch_the_mru() {
    let (mut s, _general) = AppState::seeded();
    let b = s.add_project("b".into());
    let (b1, b2) = (TerminalId::new(), TerminalId::new());
    s.projects[1]
        .terminals
        .extend([terminal_spec(b1), terminal_spec(b2)]);
    let g1 = TerminalId::new();
    s.projects[0].terminals.push(terminal_spec(g1));
    s.set_active_terminal(b2);
    s.set_active_terminal(g1);
    let mru = s.project_mru.clone();
    let order: Vec<_> = s.projects.iter().map(|p| p.id).collect();
    s.sidebar_reveal_pending = false;
    s.cycle_step(b);
    assert_eq!(s.active_terminal, Some(b2));
    assert_eq!(s.project_mru, mru);
    assert_eq!(s.projects.iter().map(|p| p.id).collect::<Vec<_>>(), order);
    assert!(s.sidebar_reveal_pending);
}

#[test]
fn deleting_a_project_removes_it_from_the_mru_and_the_last_seen_map() {
    let (mut s, _general) = AppState::seeded();
    let b = s.add_project("b".into());
    let b1 = TerminalId::new();
    s.projects[1].terminals.push(terminal_spec(b1));
    s.set_active_terminal(b1);
    s.delete_project_cascade(b);
    assert!(!s.project_mru.contains(&b));
    assert!(!s.last_active_terminal.contains_key(&b));
}

#[test]
fn seed_project_mru_puts_the_active_project_first_in_display_order() {
    let (mut s, general) = AppState::seeded();
    let b = s.add_project("b".into());
    let c = s.add_project("c".into());
    s.active_project = Some(b);
    s.project_mru.clear();
    s.seed_project_mru();
    assert_eq!(s.project_mru, vec![b, general, c]);
}

fn setup_test_app_with_terminal(name: &str) -> (App, TerminalId) {
    let mut app = App::new_test_app().expect("new_test_app");
    let tid = TerminalId::new();
    let spec = TerminalSpec {
        home: None,
        id: tid,
        shell: ShellChoice::PowerShell5,
        name: name.to_string(),
        cwd: None,
        status: TerminalStatus::Alive,
        messaging: None,
    };
    app.state_mut().projects[0].terminals.push(spec);
    app.state_mut().set_active_terminal(tid);
    (app, tid)
}

#[test]
fn clean_exit_closes_terminal_immediately() {
    let (mut app, tid) = setup_test_app_with_terminal("clean_term");
    assert!(app.has_terminal(tid));

    app.simulate_session_exit(tid, Some(0), true);

    assert!(!app.has_terminal(tid));
    assert!(app.toasts().is_empty());
    assert!(app.modal().is_none());
}

#[test]
fn abnormal_exit_transitions_to_dead_without_toast() {
    let (mut app, tid) = setup_test_app_with_terminal("crash_term");
    assert_eq!(app.terminal_status(tid), Some(TerminalStatus::Alive));

    app.simulate_session_exit(tid, Some(137), false);

    assert!(app.has_terminal(tid));
    assert_eq!(
        app.terminal_status(tid),
        Some(TerminalStatus::Dead {
            exit_code: Some(137),
            signal: None,
        })
    );
    // #213: the header's Reconnect / Close pills replace the crash toast.
    assert!(app.toasts().is_empty());
}

#[test]
fn toast_dismiss_clears_toast_but_keeps_dead_status() {
    let (mut app, tid) = setup_test_app_with_terminal("crash_term");
    app.simulate_session_exit(tid, Some(1), false);
    app.state_mut().toasts.push(ToastItem::SessionCrash {
        terminal_id: tid,
        terminal_name: "t".into(),
        exit_code: Some(1),
        signal: None,
    });
    assert_eq!(app.toasts().len(), 1);

    app.dispatch(WidgetAction::ToastDismiss {
        tid,
        kind: noriba_gui::widget_id::ToastKind::Crash,
    });

    assert!(app.toasts().is_empty());
    assert!(app.has_terminal(tid));
    assert_eq!(
        app.terminal_status(tid),
        Some(TerminalStatus::Dead {
            exit_code: Some(1),
            signal: None,
        })
    );
}

#[test]
fn toast_delete_closes_terminal_without_modal() {
    let (mut app, tid) = setup_test_app_with_terminal("crash_term");
    app.simulate_session_exit(tid, Some(1), false);
    app.state_mut().toasts.push(ToastItem::SessionCrash {
        terminal_id: tid,
        terminal_name: "t".into(),
        exit_code: Some(1),
        signal: None,
    });
    assert_eq!(app.toasts().len(), 1);

    app.dispatch(WidgetAction::ToastDelete(tid));

    assert!(!app.has_terminal(tid));
    assert!(app.toasts().is_empty());
    assert!(app.modal().is_none());
}

#[test]
fn dead_terminal_ignores_key_input() {
    let (mut app, tid) = setup_test_app_with_terminal("dead_term");
    app.simulate_session_exit(tid, Some(1), false);
    assert_eq!(
        app.terminal_status(tid),
        Some(TerminalStatus::Dead {
            exit_code: Some(1),
            signal: None,
        })
    );

    let char_handled = app.handle_char('x');
    assert!(!char_handled);

    let key_handled = app.handle_key(noriba_input::KeyEvent::char('y'));
    assert!(!key_handled.sent);
}

#[test]
fn toast_reconnect_clears_toast_and_restores_alive() {
    let (mut app, tid) = setup_test_app_with_terminal("reconnect_term");
    app.simulate_session_exit(tid, Some(1), false);
    app.state_mut().toasts.push(ToastItem::SessionCrash {
        terminal_id: tid,
        terminal_name: "t".into(),
        exit_code: Some(1),
        signal: None,
    });
    assert_eq!(app.toasts().len(), 1);

    app.dispatch(WidgetAction::ToastReconnect(tid));

    assert!(app.toasts().is_empty());
    assert!(app.has_terminal(tid));
    assert_eq!(app.terminal_status(tid), Some(TerminalStatus::Alive));
    assert_eq!(app.active_terminal(), Some(tid));
}

#[test]
fn reconnect_terminal_with_pty_updates_status_and_focuses() {
    let (mut app, tid) = setup_test_app_with_terminal("reconnect_pty_term");
    app.simulate_session_exit(tid, Some(1), false);
    assert_eq!(
        app.terminal_status(tid),
        Some(TerminalStatus::Dead {
            exit_code: Some(1),
            signal: None,
        })
    );

    app.reconnect_terminal_with_pty(tid, Box::new(FakePty::new()));

    assert_eq!(app.terminal_status(tid), Some(TerminalStatus::Alive));
    assert_eq!(app.active_terminal(), Some(tid));
}

// ---- v0.4.6 shell integration integration tests ----

struct TestApp {
    app: App,
    terminal_ids: Vec<TerminalId>,
}

impl TestApp {
    fn with_one_session() -> Self {
        let mut app = App::new_test_app().expect("new_test_app");
        let tid = TerminalId::new();
        let (session, _fake) = session_with_fake(80, 24);
        app.insert_test_session(tid, session);
        app.state_mut().projects[0]
            .terminals
            .push(terminal_spec(tid));
        app.set_active_terminal(tid);
        Self {
            app,
            terminal_ids: vec![tid],
        }
    }

    fn with_one_session_and_a_second() -> Self {
        let mut app = App::new_test_app().expect("new_test_app");
        let tid1 = TerminalId::new();
        let tid2 = TerminalId::new();
        let (s1, _fake1) = session_with_fake(80, 24);
        let (s2, _fake2) = session_with_fake(80, 24);
        app.insert_test_session(tid1, s1);
        app.insert_test_session(tid2, s2);
        app.state_mut().projects[0]
            .terminals
            .push(terminal_spec(tid1));
        app.state_mut().projects[0]
            .terminals
            .push(terminal_spec(tid2));
        app.set_active_terminal(tid1);
        Self {
            app,
            terminal_ids: vec![tid1, tid2],
        }
    }

    fn with_n_sessions(n: usize) -> Self {
        let mut app = App::new_test_app().expect("new_test_app");
        let mut terminal_ids = Vec::with_capacity(n);
        for _ in 0..n {
            let tid = TerminalId::new();
            let (session, _fake) = session_with_fake(80, 24);
            app.insert_test_session(tid, session);
            app.state_mut().projects[0]
                .terminals
                .push(terminal_spec(tid));
            terminal_ids.push(tid);
        }
        if let Some(&first) = terminal_ids.first() {
            app.set_active_terminal(first);
        }
        Self { app, terminal_ids }
    }

    fn only_terminal_id(&self) -> TerminalId {
        self.terminal_ids[0]
    }

    fn two_terminal_ids(&self) -> (TerminalId, TerminalId) {
        (self.terminal_ids[0], self.terminal_ids[1])
    }

    fn all_terminal_ids(&self) -> Vec<TerminalId> {
        self.terminal_ids.clone()
    }

    fn push_command_record_direct(&mut self, tid: TerminalId, rec: CommandRecord) {
        self.app.push_command_record_for_test(tid, rec);
    }

    fn session_history_capacity(&self, tid: TerminalId) -> usize {
        self.app.session_history_capacity(tid)
    }

    fn push_shell_events(&mut self, tid: TerminalId, events: Vec<ShellIntegrationEvent>) {
        for e in events {
            self.app.push_shell_event_for_test(tid, e);
        }
    }

    fn sync_shell_integration_events(&mut self) {
        self.app.sync_shell_integration_events();
    }

    fn session_status(&self, tid: TerminalId) -> SessionStatus {
        self.app.session_status(tid).expect("session exists")
    }

    fn session_history_len(&self, tid: TerminalId) -> usize {
        self.app.session_history_len(tid)
    }

    fn set_notification_threshold_secs(&mut self, n: u32) {
        self.app.settings.notification.long_command_threshold_secs = n;
    }

    fn set_terminal_active(&mut self, tid: TerminalId) {
        self.app.set_active_terminal(tid);
    }

    fn set_terminal_inactive(&mut self, tid: TerminalId) {
        if self.app.state().active_terminal == Some(tid) {
            self.app.state_mut().active_terminal = None;
        }
    }

    fn set_window_foreground(&mut self, fg: bool) {
        self.app.set_window_active_for_test(fg);
    }

    fn override_session_status_running(&mut self, tid: TerminalId, cmd: &str, elapsed_ms: u64) {
        let start = Instant::now() - Duration::from_millis(elapsed_ms);
        self.app.set_session_status_for_test(
            tid,
            SessionStatus::Running {
                command: Some(cmd.to_string()),
                start,
                by: RunBy::Process,
            },
        );
    }

    fn completion_toast_count(&self) -> usize {
        self.app.state().completion_toasts.len()
    }

    fn crash_toast_count(&self) -> usize {
        self.app.toasts().len()
    }

    fn completion_toast_commands(&self) -> Vec<String> {
        self.app
            .state()
            .completion_toasts
            .iter()
            .filter_map(|c| c.record.command.clone())
            .collect()
    }

    fn flash_taskbar_call_count(&self) -> u32 {
        self.app.flash_taskbar_call_count()
    }

    fn has_unread_failure(&self, tid: TerminalId) -> bool {
        self.app.state().unread_failures.contains_key(&tid)
    }

    fn set_active_terminal(&mut self, tid: TerminalId) {
        self.app.set_active_terminal(tid);
    }

    fn close_terminal(&mut self, tid: TerminalId) {
        self.app.close_terminal(tid);
    }

    fn reconnect_terminal(&mut self, tid: TerminalId) {
        self.app
            .reconnect_terminal_with_pty(tid, Box::new(FakePty::new()));
    }

    fn mark_terminal_dead(&mut self, tid: TerminalId) {
        self.app.simulate_session_exit(tid, Some(1), false);
    }

    fn push_crash_toast_for_test(&mut self, tid: TerminalId, exit_code: Option<i32>) {
        self.app.state_mut().toasts.push(ToastItem::SessionCrash {
            terminal_id: tid,
            terminal_name: "test".to_string(),
            exit_code: exit_code.map(|c| c as u32),
            signal: None,
        });
    }

    fn add_project(&mut self, name: &str) -> ProjectId {
        self.app.state_mut().add_project(name.to_string())
    }

    fn push_terminal_into_project(&mut self, pid: ProjectId, tid: TerminalId) {
        self.app
            .state_mut()
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .expect("project exists")
            .terminals
            .push(terminal_spec(tid));
        self.terminal_ids.push(tid);
    }

    fn cycle_step(&mut self, pid: ProjectId) {
        self.app.cycle_step(pid);
    }

    fn active_project(&self) -> Option<ProjectId> {
        self.app.state().active_project
    }

    fn active_terminal_id(&self) -> Option<TerminalId> {
        self.app.active_terminal()
    }

    fn push_unread_bell_for_test(&mut self, tid: TerminalId) {
        self.app.state_mut().unread_bells.insert(tid);
    }

    fn has_unread_bell(&self, tid: TerminalId) -> bool {
        self.app.state().unread_bells.contains(&tid)
    }

    fn push_unread_failure_for_test(&mut self, tid: TerminalId, exit_code: i32, command: &str) {
        self.app.state_mut().unread_failures.insert(
            tid,
            ExitInfo {
                exit_code,
                command: Some(command.to_string()),
                duration: Duration::from_secs(1),
                finished_at: std::time::SystemTime::now(),
            },
        );
    }

    fn unread_failure_exit_code(&self, tid: TerminalId) -> Option<i32> {
        self.app
            .state()
            .unread_failures
            .get(&tid)
            .map(|e| e.exit_code)
    }

    fn unread_failure_command(&self, tid: TerminalId) -> Option<String> {
        self.app
            .state()
            .unread_failures
            .get(&tid)
            .and_then(|e| e.command.clone())
    }
}

fn feed_shell_events(app: &mut TestApp, tid: TerminalId, events: Vec<ShellIntegrationEvent>) {
    app.push_shell_events(tid, events);
}

#[test]
fn osc_133_end_to_end_via_fakepty_reaches_finished() {
    let mut app = TestApp::with_one_session();
    let tid = app.only_terminal_id();
    feed_shell_events(
        &mut app,
        tid,
        vec![
            ShellIntegrationEvent::PromptEnd,
            ShellIntegrationEvent::CommandExec {
                command: Some("echo hi".into()),
            },
            ShellIntegrationEvent::CommandFinish { exit_code: Some(0) },
        ],
    );
    app.sync_shell_integration_events();
    let status = app.session_status(tid);
    assert!(matches!(
        status,
        SessionStatus::Finished {
            exit_code: Some(0),
            ..
        }
    ));
    assert_eq!(app.session_history_len(tid), 1);
}

#[test]
fn long_command_over_threshold_triggers_completion_toast() {
    let mut app = TestApp::with_one_session();
    app.set_notification_threshold_secs(5);
    let tid = app.only_terminal_id();
    app.set_terminal_inactive(tid); // ensures notification triggers
    app.override_session_status_running(tid, "cargo build", 10_000);
    feed_shell_events(
        &mut app,
        tid,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(0) }],
    );
    app.sync_shell_integration_events();
    assert_eq!(app.completion_toast_count(), 1);
}

#[test]
fn short_command_below_threshold_no_toast() {
    let mut app = TestApp::with_one_session();
    app.set_notification_threshold_secs(5);
    let tid = app.only_terminal_id();
    app.set_terminal_inactive(tid);
    app.override_session_status_running(tid, "ls", 1_000);
    feed_shell_events(
        &mut app,
        tid,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(0) }],
    );
    app.sync_shell_integration_events();
    assert_eq!(app.completion_toast_count(), 0);
}

#[test]
fn active_terminal_foreground_no_toast_even_over_threshold() {
    let mut app = TestApp::with_one_session();
    app.set_notification_threshold_secs(5);
    let tid = app.only_terminal_id();
    app.set_terminal_active(tid);
    app.set_window_foreground(true);
    app.override_session_status_running(tid, "make", 30_000);
    feed_shell_events(
        &mut app,
        tid,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(0) }],
    );
    app.sync_shell_integration_events();
    assert_eq!(app.completion_toast_count(), 0);
}

#[test]
fn inactive_terminal_over_threshold_triggers_toast_no_flash_when_foreground() {
    let mut app = TestApp::with_one_session_and_a_second();
    app.set_notification_threshold_secs(5);
    let (active_tid, other_tid) = app.two_terminal_ids();
    app.set_terminal_active(active_tid);
    app.set_window_foreground(true);
    app.override_session_status_running(other_tid, "cargo test", 20_000);
    feed_shell_events(
        &mut app,
        other_tid,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(0) }],
    );
    app.sync_shell_integration_events();
    assert_eq!(app.completion_toast_count(), 1);
    assert_eq!(
        app.flash_taskbar_call_count(),
        0,
        "no flash when foreground"
    );
}

#[test]
fn background_window_over_threshold_triggers_toast_and_flash() {
    let mut app = TestApp::with_one_session();
    app.set_notification_threshold_secs(5);
    let tid = app.only_terminal_id();
    app.set_window_foreground(false);
    app.override_session_status_running(tid, "sleep 10", 10_000);
    feed_shell_events(
        &mut app,
        tid,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(0) }],
    );
    app.sync_shell_integration_events();
    assert_eq!(app.completion_toast_count(), 1);
    assert_eq!(app.flash_taskbar_call_count(), 1);
}

#[test]
fn unread_failure_persists_until_set_active_terminal() {
    let mut app = TestApp::with_one_session();
    let tid = app.only_terminal_id();
    app.set_terminal_inactive(tid);
    app.override_session_status_running(tid, "npm test", 3_000);
    feed_shell_events(
        &mut app,
        tid,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(1) }],
    );
    app.sync_shell_integration_events();
    assert!(app.has_unread_failure(tid));

    app.set_active_terminal(tid);
    assert!(!app.has_unread_failure(tid));
}

#[test]
fn close_terminal_clears_unread_failure() {
    let mut app = TestApp::with_one_session();
    let tid = app.only_terminal_id();
    app.set_terminal_inactive(tid);
    app.override_session_status_running(tid, "npm test", 3_000);
    feed_shell_events(
        &mut app,
        tid,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(2) }],
    );
    app.sync_shell_integration_events();
    assert!(app.has_unread_failure(tid));

    app.close_terminal(tid);
    assert!(!app.has_unread_failure(tid));
}

#[test]
fn reconnect_terminal_clears_unread_failure() {
    let mut app = TestApp::with_one_session();
    let tid = app.only_terminal_id();
    app.set_terminal_inactive(tid);
    app.override_session_status_running(tid, "cargo build", 3_000);
    feed_shell_events(
        &mut app,
        tid,
        vec![ShellIntegrationEvent::CommandFinish {
            exit_code: Some(101),
        }],
    );
    app.sync_shell_integration_events();
    assert!(app.has_unread_failure(tid));

    app.mark_terminal_dead(tid);
    app.reconnect_terminal(tid);
    assert!(!app.has_unread_failure(tid));
}

#[test]
fn completion_toast_stack_max_3() {
    let mut app = TestApp::with_one_session();
    app.set_notification_threshold_secs(0); // notify everything
    let tid = app.only_terminal_id();
    app.set_terminal_inactive(tid);
    for i in 0..5 {
        app.override_session_status_running(tid, &format!("cmd{}", i), 1_000);
        feed_shell_events(
            &mut app,
            tid,
            vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(0) }],
        );
        app.sync_shell_integration_events();
    }
    assert_eq!(app.completion_toast_count(), 3, "must cap at 3");
    // Oldest (cmd0, cmd1) dropped; the survivors are cmd2, cmd3, cmd4.
    assert!(
        app.completion_toast_commands()
            .contains(&"cmd4".to_string())
    );
    assert!(
        app.completion_toast_commands()
            .contains(&"cmd2".to_string())
    );
    assert!(
        !app.completion_toast_commands()
            .contains(&"cmd0".to_string())
    );
}

#[test]
fn crash_and_completion_toasts_coexist_in_stack_state() {
    // Only checks the two stacks coexist (visual stacking is Task 9);
    // verifies AppState.toasts and completion_toasts both hold entries
    // simultaneously without one clobbering the other.
    let mut app = TestApp::with_one_session();
    app.push_crash_toast_for_test(app.only_terminal_id(), Some(139));
    app.set_notification_threshold_secs(0);
    let tid = app.only_terminal_id();
    app.set_terminal_inactive(tid);
    app.override_session_status_running(tid, "ok", 1_000);
    feed_shell_events(
        &mut app,
        tid,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(0) }],
    );
    app.sync_shell_integration_events();
    assert_eq!(app.crash_toast_count(), 1);
    assert_eq!(app.completion_toast_count(), 1);
}

#[test]
fn command_finish_without_prior_running_resets_to_idle_no_side_effect() {
    // Abnormal transition: D (CommandFinish) received while not Running
    // (skipped E=CommandStart and/or C=CommandCompleted). Per spec §6.1,
    // this resets to Idle without pushing to history, recording failure,
    // or firing completion toast.
    let mut app = TestApp::with_one_session();
    let tid = app.only_terminal_id();
    // Session starts in Unknown or Idle — no prior Running state.
    // Send CommandFinish{exit_code: Some(1)} directly (skipping E/C):
    feed_shell_events(
        &mut app,
        tid,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(1) }],
    );
    app.sync_shell_integration_events();
    // Must reset to Idle (or leave the pre-existing state), NOT push to history,
    // NOT fire notification.
    assert_eq!(
        app.session_history_len(tid),
        0,
        "abnormal D must not push CommandRecord"
    );
    assert!(
        !app.has_unread_failure(tid),
        "abnormal D must not record failure"
    );
    assert_eq!(
        app.completion_toast_count(),
        0,
        "abnormal D must not fire completion toast"
    );
    // Status should be Idle after the abnormal reset (per spec §6.1).
    assert!(matches!(app.session_status(tid), SessionStatus::Idle));
}

#[test]
fn sync_shell_integration_events_100_sessions_under_5ms() {
    let mut app = TestApp::with_n_sessions(100);
    // Queue 5 events per session (typical prompt cycle: A/E/C/D/B).
    let tids: Vec<_> = app.all_terminal_ids();
    for tid in &tids {
        app.push_shell_events(
            *tid,
            vec![
                ShellIntegrationEvent::PromptStart,
                ShellIntegrationEvent::CommandExec {
                    command: Some("noop".into()),
                },
                ShellIntegrationEvent::CommandFinish { exit_code: Some(0) },
                ShellIntegrationEvent::PromptEnd,
            ],
        );
    }
    let start = Instant::now();
    app.sync_shell_integration_events();
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_millis(5),
        "sync_shell_integration_events for 100 sessions took {elapsed:?} (>5ms threshold)"
    );
}

#[test]
fn command_history_ring_buffer_bounded_memory() {
    let mut app = TestApp::with_one_session();
    let tid = app.only_terminal_id();
    // Simulate 1000 command completions via direct pushes (bypasses toast
    // trigger and elapsed-time semantics to isolate the ring buffer).
    for i in 0..1000 {
        app.push_command_record_direct(
            tid,
            CommandRecord {
                command: Some(format!("cmd{i}")),
                start: Instant::now(),
                duration: Duration::from_millis(1),
                exit_code: Some(0),
                finished_at: std::time::SystemTime::now(),
            },
        );
    }
    assert_eq!(app.session_history_len(tid), 100, "must cap at 100");
    // VecDeque capacity should not grow unbounded. It's fine if it's
    // slightly above 100 (allocation granularity), but not near 1000.
    let cap = app.session_history_capacity(tid);
    assert!(
        cap <= 128,
        "capacity {cap} indicates unbounded growth (expected ~100)"
    );
}

#[test]
fn cycle_step_to_different_project_clears_new_terminals_unread_failure() {
    let mut app = TestApp::with_one_session();
    let pid_b = app.add_project("Project B");
    let tid_b = TerminalId::new();
    app.push_terminal_into_project(pid_b, tid_b);
    app.push_unread_failure_for_test(tid_b, 1, "npm test");
    assert!(app.has_unread_failure(tid_b));

    app.cycle_step(pid_b);

    assert_eq!(app.active_project(), Some(pid_b));
    assert_eq!(app.active_terminal_id(), Some(tid_b));
    assert!(!app.has_unread_failure(tid_b));
}

#[test]
fn cycle_step_to_different_project_clears_new_terminals_unread_bell() {
    let mut app = TestApp::with_one_session();
    let pid_b = app.add_project("Project B");
    let tid_b = TerminalId::new();
    app.push_terminal_into_project(pid_b, tid_b);
    app.push_unread_bell_for_test(tid_b);
    assert!(app.has_unread_bell(tid_b));

    app.cycle_step(pid_b);

    assert_eq!(app.active_project(), Some(pid_b));
    assert_eq!(app.active_terminal_id(), Some(tid_b));
    assert!(!app.has_unread_bell(tid_b));
}

#[test]
fn cycle_step_within_same_active_terminal_does_not_touch_unread() {
    // Cycling back to the project whose terminal is ALREADY active
    // (terminal_still_owned == true) must not invoke mark_terminal_seen —
    // unlike set_active_terminal, this path leaves active_terminal alone.
    let mut app = TestApp::with_one_session();
    let tid = app.only_terminal_id();
    let pid = app.active_project().expect("active project");
    // Directly seed unread state on the already-active terminal, bypassing
    // set_active_terminal's clear.
    app.push_unread_failure_for_test(tid, 1, "npm test");
    app.push_unread_bell_for_test(tid);
    assert!(app.has_unread_failure(tid));
    assert!(app.has_unread_bell(tid));

    app.cycle_step(pid);

    assert_eq!(app.active_terminal_id(), Some(tid));
    assert!(
        app.has_unread_failure(tid),
        "terminal_still_owned branch must not clear unread state"
    );
    assert!(
        app.has_unread_bell(tid),
        "terminal_still_owned branch must not clear unread state"
    );
}

#[test]
fn successful_command_finish_clears_prior_unread_failure_in_same_terminal() {
    let mut app = TestApp::with_one_session();
    let tid = app.only_terminal_id();
    app.set_terminal_inactive(tid);
    app.push_unread_failure_for_test(tid, 1, "npm test");
    assert!(app.has_unread_failure(tid));

    app.override_session_status_running(tid, "npm run build", 1_000);
    feed_shell_events(
        &mut app,
        tid,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(0) }],
    );
    app.sync_shell_integration_events();

    assert!(!app.has_unread_failure(tid));
}

#[test]
fn failed_command_finish_replaces_prior_unread_failure_with_new_exit_info() {
    let mut app = TestApp::with_one_session();
    let tid = app.only_terminal_id();
    app.set_terminal_inactive(tid);
    app.push_unread_failure_for_test(tid, 1, "foo");
    assert_eq!(app.unread_failure_exit_code(tid), Some(1));

    app.override_session_status_running(tid, "bar", 1_000);
    feed_shell_events(
        &mut app,
        tid,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(2) }],
    );
    app.sync_shell_integration_events();

    assert_eq!(app.unread_failure_exit_code(tid), Some(2));
    assert_eq!(app.unread_failure_command(tid), Some("bar".to_string()));
}

#[test]
fn command_finish_with_no_exit_code_preserves_prior_unread_failure() {
    let mut app = TestApp::with_one_session();
    let tid = app.only_terminal_id();
    app.set_terminal_inactive(tid);
    app.push_unread_failure_for_test(tid, 1, "npm test");
    assert!(app.has_unread_failure(tid));

    app.override_session_status_running(tid, "npm test", 1_000);
    feed_shell_events(
        &mut app,
        tid,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: None }],
    );
    app.sync_shell_integration_events();

    assert!(
        app.has_unread_failure(tid),
        "None exit code is ambiguous and must not clear prior unread failure"
    );
    assert_eq!(app.unread_failure_exit_code(tid), Some(1));
}

/// #213: a dead terminal shows no crash toast; its header carries the
/// `Recover` action (Reconnect / Close pills) and an error-toned reason.
#[test]
fn test_dead_terminal_header_actions() {
    use noriba_gallery::primitives::Rect;
    use noriba_gallery::widgets::{HeaderAction, StatusTone};
    use noriba_gui::widget_tree::{WidgetNode, build_widget_tree};

    let (mut app, tid) = setup_test_app_with_terminal("dead_hdr");
    app.simulate_session_exit(tid, Some(1), false);
    assert!(app.toasts().is_empty(), "no crash toast on dead exit");

    let tree = build_widget_tree(
        app.state_mut(),
        Rect::new(0.0, 0.0, 1280.0, 720.0),
        (8.0, 16.0),
    );
    let node = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::MainTerminalContainer {
                header_action,
                status_label,
                ..
            } => Some((*header_action, status_label.clone())),
            _ => None,
        })
        .expect("main terminal container node");
    assert_eq!(node.0, HeaderAction::Recover);
    let label = node.1.expect("dead status label");
    assert_eq!(label.text(), "Process exited with code 1");
    assert_eq!(label.tone, StatusTone::Failed);
}

#[test]
fn test_dead_terminal_header_reconnect_and_close_actions() {
    let (mut app, tid) = setup_test_app_with_terminal("dead_hdr2");
    app.enable_fake_spawn_for_test();
    // A stale click on an Alive terminal is ignored (no spawn, no close).
    app.dispatch(WidgetAction::TerminalReconnect(tid));
    assert!(app.test_fake_spawns().is_empty());
    app.dispatch(WidgetAction::TerminalClose(tid));
    assert!(app.has_terminal(tid));

    app.simulate_session_exit(tid, Some(1), false);
    app.dispatch(WidgetAction::TerminalReconnect(tid));
    assert_eq!(app.test_fake_spawns().len(), 1);
    assert_eq!(app.terminal_status(tid), Some(TerminalStatus::Alive));

    app.simulate_session_exit(tid, Some(1), false);
    app.dispatch(WidgetAction::TerminalClose(tid));
    assert!(!app.has_terminal(tid));
}
