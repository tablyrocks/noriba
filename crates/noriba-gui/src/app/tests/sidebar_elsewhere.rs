//! v0.5.16 (#90): ELSEWHERE rows switch project and terminal on click, and
//! the wait age they show refreshes once a minute through a frame deadline.

use std::time::{Duration, Instant};

use crate::app::{App, DeadlineKind};
use crate::attention::{Attention, AttentionSource};
use crate::dispatch::WidgetAction;
use crate::state::ids::TerminalId;
use crate::widget_tree::WidgetNode;

fn wait(app: &mut App, tid: TerminalId) {
    app.state_mut().attention.insert(
        tid,
        Attention::Waiting {
            since: Instant::now(),
            source: AttentionSource::Title,
            kind: noriba_gallery::widgets::WaitKind::Permission,
        },
    );
}

fn sidebar_rows(app: &App) -> (Vec<TerminalId>, Vec<TerminalId>) {
    app.last_tree
        .as_ref()
        .expect("a tree")
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::Sidebar {
                current, elsewhere, ..
            } => Some((
                current.iter().map(|r| r.tid).collect(),
                elsewhere.iter().map(|r| r.tid).collect(),
            )),
            _ => None,
        })
        .expect("a sidebar")
}

fn age_deadline(app: &App) -> Option<Instant> {
    app.frame_deadlines.deadline_of(DeadlineKind::SidebarAge)
}

#[test]
fn clicking_an_elsewhere_row_switches_project_and_terminal_and_the_row_leaves_the_section() {
    let mut app = App::new_test_app().unwrap();
    let (general, _) = {
        let (tid, _) = app.test_seed_fake_session();
        (app.state().active_project.unwrap(), tid)
    };
    let (other, b1, _fake) = app.test_add_project_with_fake_terminal();
    wait(&mut app, b1);
    app.test_layout_frame();
    let (_, elsewhere) = sidebar_rows(&app);
    assert_eq!(elsewhere, vec![b1], "the waiting terminal is ELSEWHERE");

    app.dispatch(WidgetAction::SelectTerminal(b1));
    assert_eq!(app.state().active_project, Some(other));
    assert_eq!(app.state().active_terminal, Some(b1));
    assert_eq!(app.state().projects[0].id, general, "the order stays fixed");
    app.test_layout_frame();
    let (current, elsewhere) = sidebar_rows(&app);
    assert!(elsewhere.is_empty(), "{elsewhere:?}");
    assert!(current.contains(&b1));
}

#[test]
fn selecting_a_vanished_elsewhere_terminal_is_a_noop() {
    let mut app = App::new_test_app().unwrap();
    let before = (app.state().active_project, app.state().active_terminal);
    app.dispatch(WidgetAction::SelectTerminal(TerminalId::new()));
    assert_eq!(
        (app.state().active_project, app.state().active_terminal),
        before
    );
}

#[test]
fn the_age_deadline_is_armed_only_while_elsewhere_has_a_waiting_terminal() {
    let mut app = App::new_test_app().unwrap();
    app.test_seed_fake_session();
    let (_, b1, _fake) = app.test_add_project_with_fake_terminal();
    app.render().unwrap();
    assert_eq!(age_deadline(&app), None, "nothing waits");

    wait(&mut app, b1);
    let t0 = Instant::now();
    app.render().unwrap();
    let at = age_deadline(&app).expect("a waiting terminal elsewhere arms it");
    assert!(at > t0 + Duration::from_secs(55), "{:?}", at - t0);
    assert!(at <= Instant::now() + Duration::from_secs(60));

    app.set_active_terminal(b1);
    app.render().unwrap();
    assert_eq!(age_deadline(&app), None, "b is the active project now");
}

#[test]
fn a_waiting_terminal_of_the_active_project_arms_no_age_deadline() {
    let mut app = App::new_test_app().unwrap();
    let (tid, _) = app.test_seed_fake_session();
    let (_, _b1, _fake) = app.test_add_project_with_fake_terminal();
    wait(&mut app, tid);
    app.render().unwrap();
    assert_eq!(age_deadline(&app), None, "`current` shows no age");
}

#[test]
fn a_frame_run_for_the_due_age_deadline_is_full() {
    let mut app = App::new_test_app().unwrap();
    app.test_seed_fake_session();
    let (_, b1, _fake) = app.test_add_project_with_fake_terminal();
    wait(&mut app, b1);
    app.render().unwrap();
    app.frame_policy.frame_presented(false, false);
    assert!(!app.frame_policy.must_be_full());
    let due = Instant::now() + Duration::from_secs(61);
    let tree = app.last_tree.take().unwrap();
    app.sync_sidebar_age_deadline(&tree, due);
    assert!(app.frame_policy.must_be_full(), "the age is time-driven");
}
