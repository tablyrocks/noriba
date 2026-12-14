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

// --- the repaint for a dial that ended, and the pointer routing over the list ---

use noriba_gallery::primitives::Rect;
use noriba_render::RecordingCanvas;

use crate::app::WheelOutcome;
use crate::dispatch::{ClickCtx, WidgetAction, widget_id_to_action};
use crate::hit_test::HitTestMap;
use crate::messaging::lan_peers::LanPeer;
use crate::messaging::link_outcomes::OutcomeKind;
use crate::widget_id::WidgetId;

/// A dial that ended in `BadTag` at a LAN PC's address changes that PC's row, and the next Phase A repaints the
/// open modal (the dial's wake is what makes Phase A run; `a_dial_that_records_an_outcome_wakes_the_ui_after_the_write`).
#[test]
fn an_outcome_recorded_for_the_projects_pc_repaints_the_open_modal() {
    let (mut app, pid) = app_with_net();
    let addr = std::net::SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 7), 41000);
    let net = &app.messaging_nets[&pid];
    net.lan_peers.set(
        0,
        vec![LanPeer {
            host: "penkichi".into(),
            addrs: vec![addr],
        }],
    );
    open_edit(&mut app, pid);
    assert!(app.sync_project_peers_modal());
    assert_eq!(
        rows_of_top(&app),
        [("penkichi".to_string(), PeerLink::Connecting)]
    );
    assert!(
        !app.sync_project_peers_modal(),
        "quiet until something changes"
    );
    let changed = app.messaging_nets[&pid].outcomes.record(
        0,
        addr,
        OutcomeKind::BadTag,
        std::time::Instant::now(),
    );
    assert!(changed);
    assert!(app.sync_project_peers_modal(), "the next Phase A repaints");
    assert_eq!(
        rows_of_top(&app),
        [("penkichi".to_string(), PeerLink::PasscodeMismatch)]
    );
}

/// An Edit project modal with `n` rows, drawn once so the App's hit map has its regions (as a paint leaves it).
fn app_with_drawn_list(n: usize) -> App {
    let (mut app, pid) = app_with_net();
    app.test_override_peer_rows(
        (0..n)
            .map(|i| crate::app::PeerLinkRow {
                label: format!("pc-{i}"),
                found_via: crate::app::FoundVia::Name,
                state: PeerLink::Connected,
                failures_in_a_row: 0,
            })
            .collect(),
    );
    app.test_force_inline_modals();
    open_edit(&mut app, pid);
    app.feed_modal_live();
    let modal = app.state.modal_stack.last_mut().unwrap();
    let size = modal.desired_size();
    let form = modal.build_form_view(&[], Rect::new(0.0, 0.0, size.0, size.1));
    let mut hits = HitTestMap::new();
    crate::widget_tree::draw::draw_modal_window(
        &mut RecordingCanvas::new(1.0),
        &app.fonts,
        &app.palette,
        &form,
        size,
        &mut hits,
    );
    app.hits = hits;
    app
}

fn scroll_top(app: &App) -> usize {
    app.state()
        .modal_stack
        .last()
        .unwrap()
        .project_peers()
        .unwrap()
        .scroll_top
}

fn center(hits: &HitTestMap, id: &WidgetId) -> (f32, f32) {
    let r = hits.rect_of(id).expect("a hit region");
    (r.x + r.width / 2.0, r.y + r.height / 2.0)
}

#[test]
fn the_wheel_over_the_list_scrolls_it_and_a_wheel_off_it_does_not() {
    let mut app = app_with_drawn_list(9);
    let s = app.input_scale();
    let (x, y) = center(&app.hits, &WidgetId::ModalProjectPeerRow(1));
    let (px, py) = ((x * s) as i32, (y * s) as i32);
    assert_eq!(
        app.handle_wheel(-120, px, py, 0),
        WheelOutcome::LocalScrolled
    );
    assert_eq!(
        scroll_top(&app),
        1,
        "a notch down moves the list down one row"
    );
    assert_eq!(
        app.handle_wheel(120, px, py, 0),
        WheelOutcome::LocalScrolled
    );
    assert_eq!(scroll_top(&app), 0, "and a notch up moves it back");
    // The title bar is not the list.
    let off = (app.hits.rect_of(&WidgetId::ModalTextField).unwrap().x * s) as i32;
    assert_eq!(app.handle_wheel(-120, off + 2, 4, 0), WheelOutcome::NoOp);
    assert_eq!(scroll_top(&app), 0);
}

#[test]
fn a_press_on_the_scrollbar_starts_a_drag_that_moves_and_ends_the_list() {
    let mut app = app_with_drawn_list(12);
    let (_, y) = center(&app.hits, &WidgetId::ModalProjectPeerScrollbar);
    let ctx = ClickCtx {
        button: crate::dispatch::MouseButton::Left,
        click_count: 1,
        mods: 0,
    };
    let action = widget_id_to_action(WidgetId::ModalProjectPeerScrollbar, 0.0, y, None, &ctx);
    assert_eq!(
        action,
        Some(WidgetAction::ProjectPeersScrollbarDown { at_y: y })
    );
    app.dispatch(action.unwrap());
    assert!(app.is_settings_scrollbar_dragging());
    app.drag_settings_scrollbar_to(10_000.0);
    assert_eq!(scroll_top(&app), 8, "dragged to the end of 12 rows");
    app.end_settings_scrollbar_drag();
    assert!(!app.is_settings_scrollbar_dragging());
    // A row and the frame route to a click on the list.
    assert_eq!(
        widget_id_to_action(WidgetId::ModalProjectPeerRow(2), 0.0, 0.0, None, &ctx),
        Some(WidgetAction::ProjectPeersClick(
            WidgetId::ModalProjectPeerRow(2)
        ))
    );
}
