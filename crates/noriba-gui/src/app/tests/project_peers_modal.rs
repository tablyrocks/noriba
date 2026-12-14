//! #375 (spec 5.9): an open Edit project modal reads its project's "Other PCs" list from the App: before each
//! paint, and a change of the list repaints it (once per change). New project has no list.

use std::net::Ipv4Addr;
use std::sync::Arc;

use noriba_messaging::named::NameState;

use crate::app::{App, NamedRowState, PeerLink};
use crate::messaging::ProjectNet;
use crate::messaging::guard::FakeClock;
use crate::messaging::named::{LookupNameState, NameStatus, PortState};
use crate::state::ids::ProjectId;
use crate::state::modal::Modal;
use crate::state::project::ProjectPasscode;

/// A test app whose seeded project has messaging state, and that project's id. The app's hub is replaced by one
/// no thread writes to: the lookup thread publishes "no names" on every idle turn and would undo the states a test sets.
fn app_with_net() -> (App, ProjectId) {
    let mut app = App::new_test_app().unwrap();
    app.named_hub = crate::messaging::named::NamedHub::new(Arc::new(|| {}));
    let pid = app.state().active_project.expect("seeded project");
    app.messaging_nets
        .insert(pid, ProjectNet::with_clock(Arc::new(FakeClock::new())));
    (app, pid)
}

fn open_edit(app: &mut App, pid: ProjectId) {
    let name = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == pid)
        .unwrap()
        .name
        .clone();
    app.push_modal(Modal::rename_project(pid, &name, &ProjectPasscode::None));
}

/// One name `pc-0` in the PC-layer state `lookup`, as the lookup thread publishes it.
fn pc_state(app: &App, lookup: LookupNameState) {
    app.named_hub.set_states(
        vec![NameStatus {
            name: "pc-0".into(),
            state: NameState::Resolved(vec![Ipv4Addr::new(100, 120, 19, 84)]),
            lookup,
            tags: Vec::new(),
        }],
        PortState::Listening,
    );
}

fn rows_of_top(app: &App) -> Vec<(String, PeerLink)> {
    app.state()
        .modal_stack
        .last()
        .and_then(|m| m.project_peers())
        .map(|p| {
            p.rows
                .iter()
                .map(|r| (r.label.clone(), r.state.clone()))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn an_open_edit_modal_is_fed_the_projects_rows_before_a_paint() {
    let (mut app, pid) = app_with_net();
    pc_state(&app, LookupNameState::Reachable);
    open_edit(&mut app, pid);
    assert!(rows_of_top(&app).is_empty(), "nothing fed yet");
    app.feed_modal_live();
    // Reachable with no handshake yet: found, no result.
    assert_eq!(
        rows_of_top(&app),
        [("pc-0".to_string(), PeerLink::Connecting)]
    );
}

#[test]
fn a_change_of_the_list_repaints_the_open_modal_once() {
    let (mut app, pid) = app_with_net();
    pc_state(&app, LookupNameState::Probing);
    open_edit(&mut app, pid);
    assert!(
        app.sync_project_peers_modal(),
        "the first rows are a change"
    );
    assert!(!app.sync_project_peers_modal(), "the same rows are not");
    pc_state(&app, LookupNameState::NoAnswer);
    assert!(
        app.sync_project_peers_modal(),
        "a PC that stopped answering is"
    );
    assert_eq!(
        rows_of_top(&app),
        [("pc-0".to_string(), PeerLink::Pc(NamedRowState::NoAnswer))]
    );
    assert!(!app.sync_project_peers_modal());
}

#[test]
fn nothing_is_fed_without_an_edit_modal_and_new_project_has_no_list() {
    let (mut app, _pid) = app_with_net();
    pc_state(&app, LookupNameState::Reachable);
    assert!(!app.sync_project_peers_modal(), "no modal open");
    app.push_modal(Modal::new_project());
    assert!(!app.sync_project_peers_modal(), "New project has no list");
    assert!(rows_of_top(&app).is_empty());
}

#[test]
fn a_project_without_messaging_state_shows_an_empty_list() {
    let mut app = App::new_test_app().unwrap();
    app.named_hub = crate::messaging::named::NamedHub::new(Arc::new(|| {}));
    let pid = app.state().active_project.expect("seeded project");
    pc_state(&app, LookupNameState::Reachable);
    open_edit(&mut app, pid);
    assert!(
        !app.sync_project_peers_modal(),
        "empty to empty is no change"
    );
    assert!(rows_of_top(&app).is_empty());
}
