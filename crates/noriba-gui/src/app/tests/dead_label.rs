//! #213: a shell that dies mid-command leaves nothing running. The dead
//! terminal's session no longer reports `Running` (so no sidebar running dot)
//! and its static dead header label arms no `StatusLabel` second tick.

use noriba_terminal::ShellIntegrationEvent;

use super::sidebar_motion::running_app;
use crate::app::{App, DeadlineKind};
use crate::state::ids::TerminalId;
use crate::state::run_kind::run_kind;
use crate::widget_tree::WidgetNode;

fn runs(app: &App, tid: TerminalId) -> bool {
    run_kind(&app.sessions, &app.state.remote, tid).is_some()
}

fn header_text(app: &App) -> Option<String> {
    app.last_tree.as_ref()?.nodes.iter().find_map(|n| match n {
        WidgetNode::MainTerminalContainer { status_label, .. } => {
            status_label.as_ref().map(|l| l.text())
        }
        _ => None,
    })
}

fn assert_dead_and_quiet(app: &App, tid: TerminalId) {
    assert!(app.terminal_is_dead(tid));
    assert!(!runs(app, tid), "a dead terminal runs nothing");
    assert!(
        app.shown_label_clock().is_none(),
        "the dead label counts nothing"
    );
    assert!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::StatusLabel)
            .is_none(),
        "no second tick for a static dead label"
    );
}

#[test]
fn a_shell_dead_mid_command_runs_nothing_and_arms_no_label_tick() {
    let mut app = App::new_test_app().unwrap();
    let (tid, _) = app.test_seed_fake_session();
    app.push_shell_event_for_test(tid, ShellIntegrationEvent::CommandExec { command: None });
    app.sync_shell_integration_events();
    assert!(runs(&app, tid), "precondition: the command runs");

    app.simulate_session_exit(tid, Some(1), false);
    app.render().unwrap();

    assert_dead_and_quiet(&app, tid);
    assert_eq!(
        header_text(&app).as_deref(),
        Some("Process exited with code 1")
    );
}

#[test]
fn an_agent_dead_mid_work_is_neither_working_nor_standing_by() {
    let mut app = running_app();
    let tid = app.state.active_terminal.expect("active terminal");
    assert!(runs(&app, tid), "precondition: the agent works");

    app.simulate_session_exit(tid, Some(1), false);
    app.render().unwrap();

    assert_dead_and_quiet(&app, tid);
    assert!(!app.sessions[&tid].is_osc7501_idle());
}

#[test]
fn shell_events_queued_before_the_death_do_not_revive_running() {
    let mut app = App::new_test_app().unwrap();
    let (tid, _) = app.test_seed_fake_session();
    // The shell's last bytes (a command start) are still unsynced when the
    // reap marks the terminal dead, as when `render` reaps before syncing.
    app.push_shell_event_for_test(tid, ShellIntegrationEvent::CommandExec { command: None });
    app.simulate_session_exit(tid, Some(1), false);
    app.sync_shell_integration_events();

    assert!(
        !runs(&app, tid),
        "a late command start must not run a dead terminal"
    );
}
