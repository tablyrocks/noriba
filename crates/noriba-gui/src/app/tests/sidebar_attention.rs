//! #375: the sidebar's warning mark (spec 5.9, "The sidebar mark"): the rail tile and the panel heading of a
//! project carry it while one of its PCs cannot connect; the heading mark opens the project's Edit project
//! modal; the tile tooltip says how many PCs.

use std::time::{Duration, Instant};

use noriba_gallery::widgets::TooltipSide;

use crate::app::input::router::{CursorShape, InputHost, InputRouter};
use crate::app::{App, FoundVia, PeerLink, PeerLinkRow};
use crate::state::ids::ProjectId;
use crate::state::modal::ModalForm;
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetNode;
use crate::window::MouseButton;

struct Quiet;
impl InputHost for Quiet {
    fn set_cursor(&mut self, _: CursorShape) {}
    fn double_click_interval(&self) -> Duration {
        Duration::from_millis(500)
    }
    fn double_click_slop(&self) -> (i32, i32) {
        (4, 4)
    }
    fn live_modifiers(&self) -> u32 {
        0
    }
    fn arm_sync_watchdog(&mut self) {}
    fn cancel_sync_watchdog(&mut self) {}
}

fn pc(label: &str, state: PeerLink, failures: u32) -> PeerLinkRow {
    PeerLinkRow {
        label: label.into(),
        found_via: FoundVia::Name,
        state,
        failures_in_a_row: failures,
    }
}

fn broken(label: &str) -> PeerLinkRow {
    pc(label, PeerLink::PasscodeMismatch, 0)
}

/// An app whose active project is a non-default one with a terminal (so its panel heading shows).
fn fx(rows: Vec<PeerLinkRow>) -> (App, ProjectId) {
    let mut app = App::new_test_app().unwrap();
    let (pid, _tid, _fake) = app.test_add_project_with_fake_terminal();
    app.test_state_mut().set_active_project(pid);
    app.test_override_peer_rows(rows);
    app.render().unwrap();
    (app, pid)
}

fn sidebar_parts(app: &App) -> (Vec<(ProjectId, bool)>, Option<ProjectId>) {
    let tree = app.last_tree.as_ref().expect("a frame was laid out");
    tree.nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::Sidebar {
                tiles,
                current_attention,
                ..
            } => Some((
                tiles.iter().map(|t| (t.pid, t.needs_attention)).collect(),
                *current_attention,
            )),
            _ => None,
        })
        .expect("a sidebar node")
}

/// What the gallery rail draws: the `attention` flag of the tile of `pid`, as `gallery_sidebar_from_node` hands it.
fn gallery_tile_attention(app: &App, pid: ProjectId) -> bool {
    let tree = app.last_tree.as_ref().expect("a frame was laid out");
    let node = tree
        .nodes
        .iter()
        .find(|n| matches!(n, WidgetNode::Sidebar { .. }))
        .expect("a sidebar node");
    let WidgetNode::Sidebar { tiles, .. } = node else {
        unreachable!()
    };
    let index = tiles.iter().position(|t| t.pid == pid).expect("its tile");
    let sidebar = crate::widget_tree::draw::gallery_sidebar_from_node(node, None, None)
        .expect("a gallery sidebar");
    sidebar.rail.tiles[index].attention
}

fn centre(app: &App, id: &WidgetId) -> (i32, i32) {
    let rect = app
        .hits
        .rect_of(id)
        .unwrap_or_else(|| panic!("missing hit rect for {id:?}"));
    let scale = app.test_backend_dpi_scale();
    (
        ((rect.x + rect.width * 0.5) * scale).round() as i32,
        ((rect.y + rect.height * 0.5) * scale).round() as i32,
    )
}

fn shown_tooltip(app: &mut App) -> Option<(String, TooltipSide)> {
    let later = Instant::now() + Duration::from_secs(1);
    app.test_state_mut()
        .tooltip
        .visible_at(later)
        .map(|t| (t.text.clone(), t.side))
}

fn hover(app: &mut App, id: &WidgetId) {
    let (x, y) = centre(app, id);
    InputRouter::new().on_mouse_move(app, &mut Quiet, x, y, 0, 0);
}

#[test]
fn the_mark_shows_on_the_tile_and_the_heading_when_a_pc_cannot_connect() {
    let (app, pid) = fx(vec![broken("macbook.tail1a2b.ts.net")]);
    let (tiles, heading) = sidebar_parts(&app);
    assert!(tiles.iter().any(|&(p, marked)| p == pid && marked));
    assert_eq!(heading, Some(pid));
    assert!(
        gallery_tile_attention(&app, pid),
        "the gallery tile is flagged"
    );
    assert!(
        app.hits
            .rect_of(&WidgetId::SidebarHeadingAttention(pid))
            .is_some(),
        "the heading mark is a hit region"
    );
}

#[test]
fn no_mark_without_a_pc_that_needs_attention() {
    // One failure in a row is not enough; a PC that is not there, and one still connecting, never count.
    for rows in [
        Vec::new(),
        vec![pc("a.ts.net", PeerLink::CannotConnect("Timed out"), 1)],
        vec![pc("a.ts.net", PeerLink::NotThere, 0)],
        vec![pc("a.ts.net", PeerLink::Connecting, 0)],
        vec![pc("a.ts.net", PeerLink::Connected, 0)],
    ] {
        let (app, pid) = fx(rows);
        let (tiles, heading) = sidebar_parts(&app);
        assert!(tiles.iter().all(|&(_, marked)| !marked));
        assert_eq!(heading, None);
        assert!(!gallery_tile_attention(&app, pid));
        assert!(
            app.hits
                .rect_of(&WidgetId::SidebarHeadingAttention(pid))
                .is_none()
        );
    }
}

#[test]
fn a_cannot_connect_twice_in_a_row_gets_the_mark() {
    let (app, pid) = fx(vec![pc(
        "a.ts.net",
        PeerLink::CannotConnect("Timed out"),
        2,
    )]);
    assert_eq!(sidebar_parts(&app).1, Some(pid));
}

#[test]
fn the_mark_follows_the_current_value_at_each_paint() {
    let (mut app, pid) = fx(vec![broken("a.ts.net")]);
    assert_eq!(sidebar_parts(&app).1, Some(pid));
    app.test_override_peer_rows(Vec::new());
    app.render().unwrap();
    assert_eq!(sidebar_parts(&app).1, None, "cleared at the next paint");
    app.test_override_peer_rows(vec![broken("a.ts.net")]);
    app.render().unwrap();
    assert_eq!(sidebar_parts(&app).1, Some(pid), "and back");
}

#[test]
fn clicking_the_heading_mark_opens_edit_project_for_that_project() {
    let (mut app, pid) = fx(vec![broken("a.ts.net")]);
    let pos = centre(&app, &WidgetId::SidebarHeadingAttention(pid));
    InputRouter::new().on_mouse_down(&mut app, &mut Quiet, MouseButton::Left, pos.0, pos.1, 0);
    match app.modal_stack().last().map(|m| &m.form) {
        Some(ModalForm::RenameProject { pid: got, .. }) => assert_eq!(*got, pid),
        other => panic!("expected the Edit project modal, got {:?}", other.is_some()),
    }
}

#[test]
fn the_tile_tooltip_keeps_the_name_first_and_counts_the_pcs() {
    let (mut app, pid) = fx(vec![broken("a.ts.net")]);
    let name = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == pid)
        .unwrap()
        .name
        .clone();
    hover(&mut app, &WidgetId::SidebarProject(pid));
    let (text, side) = shown_tooltip(&mut app).expect("a tooltip");
    assert_eq!(side, TooltipSide::Right);
    assert_eq!(
        text,
        format!("{name} · 1 PC can't connect — open the project to see why")
    );

    let (mut app, pid) = fx(vec![
        broken("a.ts.net"),
        pc("b.ts.net", PeerLink::CannotConnect("Timed out"), 3),
        pc("c.ts.net", PeerLink::NotThere, 0),
    ]);
    hover(&mut app, &WidgetId::SidebarProject(pid));
    let (text, _) = shown_tooltip(&mut app).expect("a tooltip");
    assert!(
        text.ends_with(" · 2 PCs can't connect — open the project to see why"),
        "{text}"
    );
}

#[test]
fn a_project_with_nothing_to_report_keeps_its_plain_tooltip() {
    let (mut app, pid) = fx(Vec::new());
    let name = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == pid)
        .unwrap()
        .name
        .clone();
    hover(&mut app, &WidgetId::SidebarProject(pid));
    assert_eq!(shown_tooltip(&mut app), Some((name, TooltipSide::Right)));
}

#[test]
fn the_collapsed_sidebar_still_shows_the_tile_mark_and_its_tooltip() {
    let (mut app, pid) = fx(vec![broken("a.ts.net")]);
    app.test_state_mut().sidebar_collapsed = true;
    app.render().unwrap();
    let (tiles, heading) = sidebar_parts(&app);
    assert!(tiles.iter().any(|&(p, marked)| p == pid && marked));
    assert_eq!(heading, None, "no panel while collapsed");
    assert!(
        app.hits
            .rect_of(&WidgetId::SidebarHeadingAttention(pid))
            .is_none()
    );
    hover(&mut app, &WidgetId::SidebarProject(pid));
    let (text, _) = shown_tooltip(&mut app).expect("a tooltip");
    assert!(text.contains("1 PC can't connect"), "{text}");
}
