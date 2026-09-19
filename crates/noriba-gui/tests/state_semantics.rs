#![cfg(target_os = "windows")]

use noriba_gui::app::App;
use noriba_gui::dispatch::WidgetAction;
use noriba_gui::state::app_state::{AppState, ToastItem};
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::{DEFAULT_PROJECT_NAME, Project, TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::ShellChoice;
use noriba_pty::FakePty;

fn terminal_spec(id: TerminalId) -> TerminalSpec {
    TerminalSpec {
        id,
        shell: ShellChoice::PowerShell5,
        name: String::new(),
        cwd: None,
        status: TerminalStatus::Alive,
    }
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
fn move_project_to_front_makes_pid_index_0() {
    let (mut s, first_pid) = AppState::seeded();
    let second = Project {
        id: noriba_gui::state::ids::ProjectId::new(),
        name: "Second".into(),
        is_default: false,
        terminals: vec![],
    };
    let second_pid = second.id;
    s.projects.push(second);

    assert_eq!(s.projects[0].id, first_pid);
    s.move_project_to_front(second_pid);
    assert_eq!(s.projects[0].id, second_pid);
    assert_eq!(s.projects[1].id, first_pid);
}

#[test]
fn move_project_to_front_is_a_noop_when_already_at_front() {
    let (mut s, first_pid) = AppState::seeded();
    let second = Project {
        id: noriba_gui::state::ids::ProjectId::new(),
        name: "Second".into(),
        is_default: false,
        terminals: vec![],
    };
    s.projects.push(second);

    s.move_project_to_front(first_pid);
    assert_eq!(s.projects[0].id, first_pid);
    assert_eq!(s.projects.len(), 2);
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
    assert_eq!(s.projects[0].id, second_pid);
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
    assert_eq!(s.projects[0].id, second_pid);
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
    assert_eq!(s.projects[0].id, second_pid);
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
fn toggle_expanded_inserts_when_absent() {
    let (mut s, first_pid) = AppState::seeded();
    let second = Project {
        id: noriba_gui::state::ids::ProjectId::new(),
        name: "Second".into(),
        is_default: false,
        terminals: vec![],
    };
    let second_pid = second.id;
    s.projects.push(second);
    assert!(!s.expanded_projects.contains(&second_pid));

    s.toggle_expanded(second_pid);

    assert!(s.expanded_projects.contains(&second_pid));
    assert!(s.expanded_projects.contains(&first_pid));
}

#[test]
fn toggle_expanded_removes_when_present() {
    let (mut s, first_pid) = AppState::seeded();
    assert!(s.expanded_projects.contains(&first_pid));

    s.toggle_expanded(first_pid);

    assert!(!s.expanded_projects.contains(&first_pid));
}

#[test]
fn toggle_expanded_default_project_works_same_as_others() {
    let (mut s, default_pid) = AppState::seeded();
    let named = Project {
        id: noriba_gui::state::ids::ProjectId::new(),
        name: "Named".into(),
        is_default: false,
        terminals: vec![],
    };
    s.projects.push(named);
    assert!(s.projects[0].is_default);

    s.toggle_expanded(default_pid);
    s.toggle_expanded(default_pid);

    assert!(s.expanded_projects.contains(&default_pid));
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
fn set_active_project_auto_expands_when_switching_project() {
    let (mut s, p1) = AppState::seeded();
    let p2 = s.add_project("p2".into());

    s.set_active_project(p1);
    assert!(s.expanded_projects.contains(&p1));

    // Collapse p2 manually
    s.expanded_projects.remove(&p2);
    assert!(!s.expanded_projects.contains(&p2));

    // Switch to p2 -> should be auto-expanded
    s.set_active_project(p2);
    assert_eq!(s.active_project, Some(p2));
    assert!(s.expanded_projects.contains(&p2));
}

#[test]
fn set_active_project_preserves_manual_collapse_when_already_active() {
    let (mut s, p1) = AppState::seeded();

    s.set_active_project(p1);
    assert!(s.expanded_projects.contains(&p1));

    // Toggle collapse on the active project
    s.toggle_expanded(p1);
    assert!(!s.expanded_projects.contains(&p1));

    // Calling set_active_project on the same active project must NOT re-expand
    s.set_active_project(p1);
    assert_eq!(s.active_project, Some(p1));
    assert!(!s.expanded_projects.contains(&p1));
}

#[test]
fn cycle_step_auto_expands_project() {
    let (mut s, p1) = AppState::seeded();
    let p2 = s.add_project("p2".into());

    s.set_active_project(p1);
    s.expanded_projects.remove(&p2);
    assert!(!s.expanded_projects.contains(&p2));

    // Cycle step to p2
    s.cycle_step(p2);
    assert_eq!(s.active_project, Some(p2));
    assert!(s.expanded_projects.contains(&p2));
}

#[test]
fn set_active_project_preserves_other_expanded_projects() {
    let (mut s, p1) = AppState::seeded();
    let p2 = s.add_project("p2".into());
    let p3 = s.add_project("p3".into());

    s.set_active_project(p1);
    s.expanded_projects.insert(p2);
    s.expanded_projects.remove(&p3);

    assert!(s.expanded_projects.contains(&p1));
    assert!(s.expanded_projects.contains(&p2));
    assert!(!s.expanded_projects.contains(&p3));

    // Activate p3
    s.set_active_project(p3);

    // p1 and p2 must still be expanded, and p3 must now also be expanded
    assert!(s.expanded_projects.contains(&p1));
    assert!(s.expanded_projects.contains(&p2));
    assert!(s.expanded_projects.contains(&p3));
}

#[test]
fn toggle_expanded_does_not_affect_active_project() {
    let (mut s, p1) = AppState::seeded();
    let p2 = s.add_project("p2".into());

    s.set_active_project(p1);
    s.expanded_projects.remove(&p2);
    assert_eq!(s.active_project, Some(p1));
    assert!(!s.expanded_projects.contains(&p2));

    // Toggle expansion of inactive project p2
    s.toggle_expanded(p2);
    // p2 is now expanded, but active_project is still p1
    assert!(s.expanded_projects.contains(&p2));
    assert_eq!(s.active_project, Some(p1));

    // Toggle expansion of p2 again -> collapsed, active_project still p1
    s.toggle_expanded(p2);
    assert!(!s.expanded_projects.contains(&p2));
    assert_eq!(s.active_project, Some(p1));
}

fn setup_test_app_with_terminal(name: &str) -> (App, TerminalId) {
    let mut app = App::new_test_app().expect("new_test_app");
    let tid = TerminalId::new();
    let spec = TerminalSpec {
        id: tid,
        shell: ShellChoice::PowerShell5,
        name: name.to_string(),
        cwd: None,
        status: TerminalStatus::Alive,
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
fn abnormal_exit_transitions_to_dead_and_pushes_toast() {
    let (mut app, tid) = setup_test_app_with_terminal("crash_term");
    assert_eq!(app.terminal_status(tid), Some(TerminalStatus::Alive));

    app.simulate_session_exit(tid, Some(137), false);

    assert!(app.has_terminal(tid));
    assert_eq!(
        app.terminal_status(tid),
        Some(TerminalStatus::Dead {
            exit_code: Some(137)
        })
    );
    assert_eq!(
        app.toasts(),
        &[ToastItem {
            terminal_id: tid,
            terminal_name: "crash_term".into(),
            exit_code: Some(137),
        }]
    );
}

#[test]
fn toast_dismiss_clears_toast_but_keeps_dead_status() {
    let (mut app, tid) = setup_test_app_with_terminal("crash_term");
    app.simulate_session_exit(tid, Some(1), false);
    assert_eq!(app.toasts().len(), 1);

    app.dispatch(WidgetAction::ToastDismiss(tid));

    assert!(app.toasts().is_empty());
    assert!(app.has_terminal(tid));
    assert_eq!(
        app.terminal_status(tid),
        Some(TerminalStatus::Dead { exit_code: Some(1) })
    );
}

#[test]
fn toast_delete_closes_terminal_without_modal() {
    let (mut app, tid) = setup_test_app_with_terminal("crash_term");
    app.simulate_session_exit(tid, Some(1), false);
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
        Some(TerminalStatus::Dead { exit_code: Some(1) })
    );

    let char_handled = app.handle_char('x');
    assert!(!char_handled);

    let key_handled = app.handle_key(noriba_input::KeyEvent::char('y'));
    assert!(!key_handled);
}

#[test]
fn toast_reconnect_clears_toast_and_restores_alive() {
    let (mut app, tid) = setup_test_app_with_terminal("reconnect_term");
    app.simulate_session_exit(tid, Some(1), false);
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
        Some(TerminalStatus::Dead { exit_code: Some(1) })
    );

    app.reconnect_terminal_with_pty(tid, Box::new(FakePty::new()));

    assert_eq!(app.terminal_status(tid), Some(TerminalStatus::Alive));
    assert_eq!(app.active_terminal(), Some(tid));
}
