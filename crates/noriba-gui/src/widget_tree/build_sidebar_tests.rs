//! `build::sidebar_tests`: the v0.5.16 sidebar node (rail tiles, panel rows,
//! ELSEWHERE, scroll clamping and reveal).

use std::path::PathBuf;
use std::time::Duration;

use super::*;
use crate::attention::{Attention, AttentionSource};
use crate::state::project::TerminalSpec;
use crate::state::shell_choice::ShellChoice;
use noriba_gallery::widgets::{ProjectRail, SidebarPanel};

fn terminal(state: &mut AppState, project: usize) -> TerminalId {
    let id = TerminalId::new();
    state.projects[project].terminals.push(TerminalSpec {
        home: None,
        id,
        shell: ShellChoice::platform_default(),
        name: "t".into(),
        cwd: None,
        status: TerminalStatus::Alive,
        messaging: None,
    });
    id
}

/// General (2 terminals, active) and "b" (1).
fn state() -> (AppState, [TerminalId; 3]) {
    let (mut state, _) = AppState::seeded();
    state.add_project("b".into());
    let ids = [
        terminal(&mut state, 0),
        terminal(&mut state, 0),
        terminal(&mut state, 1),
    ];
    state.active_project = Some(state.projects[0].id);
    state.active_terminal = Some(ids[1]);
    (state, ids)
}

fn waiting(since: Instant) -> Attention {
    Attention::Waiting {
        since,
        source: AttentionSource::Title,
        kind: noriba_gallery::widgets::WaitKind::Permission,
    }
}

const VIEWPORT: Rect = Rect::new(0.0, 0.0, 1280.0, 720.0);

fn build(state: &mut AppState, now: Instant) -> WidgetTree {
    let home = PathBuf::from("/home/y");
    build_widget_tree_at(state, VIEWPORT, (8.0, 16.0), now, Some(&home))
}

struct SidebarView<'a> {
    rect: Rect,
    collapsed: bool,
    tiles: &'a [RailTileRow],
    current: &'a [TerminalRow],
    elsewhere: &'a [TerminalRow],
    current_heading: Option<&'a str>,
    elsewhere_heading: Option<&'a str>,
}

fn sidebar(tree: &WidgetTree) -> SidebarView<'_> {
    tree.nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::Sidebar {
                rect,
                collapsed,
                tiles,
                current,
                elsewhere,
                current_heading,
                elsewhere_heading,
                ..
            } => Some(SidebarView {
                rect: *rect,
                collapsed: *collapsed,
                tiles,
                current,
                elsewhere,
                current_heading: current_heading.as_deref(),
                elsewhere_heading: elsewhere_heading.as_deref(),
            }),
            _ => None,
        })
        .expect("a sidebar node")
}

/// #239: the `drag` field of the tree's Sidebar node.
fn tree_drag(tree: &WidgetTree) -> Option<noriba_gallery::widgets::RailDragView> {
    tree.nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::Sidebar { drag, .. } => Some(*drag),
            _ => None,
        })
        .expect("a sidebar node")
}

fn drag_view() -> noriba_gallery::widgets::RailDragView {
    noriba_gallery::widgets::RailDragView {
        source: 1,
        pointer_y: 90.0,
        grab_dy: 12.0,
    }
}

#[test]
fn the_build_leaves_the_rail_drag_empty() {
    let (mut state, _) = state();
    let tree = build(&mut state, Instant::now());
    assert_eq!(tree_drag(&tree), None);
}

#[test]
fn set_rail_drag_writes_and_clears_the_sidebar_drag() {
    let (mut state, _) = state();
    let mut tree = build(&mut state, Instant::now());
    tree.set_rail_drag(Some(drag_view()));
    assert_eq!(tree_drag(&tree), Some(drag_view()));
    tree.set_rail_drag(None);
    assert_eq!(tree_drag(&tree), None);
}

fn has_splitter(tree: &WidgetTree) -> bool {
    tree.nodes
        .iter()
        .any(|n| matches!(n, WidgetNode::Splitter { .. }))
}

fn rail_tile(name: &str) -> RailTile {
    RailTile {
        name: name.into(),
        active: false,
        waiting: 0,
        running: false,
        agent_idle: false,
        process: false,
        done: 0,
        errors: 0,
        appeal: false,
        attention: false,
    }
}

#[test]
fn the_sidebar_node_lists_tiles_in_display_order_with_waiting_counts() {
    let (mut state, ids) = state();
    state.attention.insert(ids[0], waiting(Instant::now()));
    let tree = build(&mut state, Instant::now());
    assert!(has_splitter(&tree));
    let s = sidebar(&tree);
    assert!(!s.collapsed);
    assert_eq!(s.tiles.len(), 2);
    assert_eq!(s.tiles[0].name, "General");
    assert!(s.tiles[0].active);
    assert_eq!(s.tiles[0].waiting, 1);
    assert!(!s.tiles[0].running, "filled by apply_session_badges");
    assert_eq!(s.tiles[1].name, "b");
    assert!(!s.tiles[1].active);
    assert_eq!(s.tiles[1].waiting, 0);
    let rail = GallerySidebar::new(s.rect, false)
        .with_rail(
            ProjectRail::new(Rect::default())
                .with_tiles(vec![rail_tile("General"), rail_tile("b")]),
        )
        .rail;
    assert_eq!(Some(s.tiles[0].rect), rail.tile_rect(0));
    assert_eq!(Some(s.tiles[1].rect), rail.tile_rect(1));
    assert_eq!(s.current.len(), 2);
    assert_eq!(s.current[0].tid, ids[0]);
    assert!(s.current[0].is_waiting);
    assert!(s.current[1].active);
    assert_eq!(s.current_heading, Some("GENERAL · 2"));
    let panel = GallerySidebar::new(s.rect, false)
        .with_panel(
            SidebarPanel::new(Rect::default()).with_current(placeholder_section("GENERAL · 2", 2)),
        )
        .panel
        .unwrap();
    assert_eq!(
        Some(s.current[1].rect),
        panel.item_rect(SidebarPanelHit::Current(1))
    );
    assert!(s.elsewhere.is_empty());
    assert_eq!(s.elsewhere_heading, None);
}

#[test]
fn collapsed_has_tiles_but_no_rows_and_no_splitter() {
    let (mut state, ids) = state();
    state.attention.insert(ids[2], waiting(Instant::now()));
    state.sidebar_collapsed = true;
    let tree = build(&mut state, Instant::now());
    assert!(!has_splitter(&tree));
    let s = sidebar(&tree);
    assert!(s.collapsed);
    assert_eq!(s.rect.width, ProjectRail::WIDTH_PX);
    assert_eq!(s.tiles.len(), 2);
    assert_eq!(s.tiles[1].waiting, 1);
    assert!(s.current.is_empty());
    assert!(s.elsewhere.is_empty());
    assert_eq!(s.current_heading, None);
    assert_eq!(s.elsewhere_heading, None);
}

#[test]
fn elsewhere_rows_carry_the_project_name_and_the_wait_age() {
    let (mut state, ids) = state();
    let now = Instant::now();
    state
        .attention
        .insert(ids[2], waiting(now - Duration::from_secs(120)));
    let tree = build(&mut state, now);
    let s = sidebar(&tree);
    assert_eq!(s.elsewhere.len(), 1);
    let row = &s.elsewhere[0];
    assert_eq!(row.tid, ids[2]);
    assert_eq!(row.secondary.as_deref(), Some("b"));
    assert_eq!(row.secondary_truncate, TruncateMode::Middle);
    assert_eq!(row.trailing.as_deref(), Some("2m"));
    assert!(row.is_waiting);
    assert_eq!(s.elsewhere_heading, Some("ELSEWHERE · 1"));
    assert!(
        row.rect.y > s.current[1].rect.bottom(),
        "below the current rows"
    );
    assert!(s.current.iter().all(|r| r.trailing.is_none()));
}

#[test]
fn an_elsewhere_row_that_is_not_waiting_has_no_age() {
    let (mut state, ids) = state();
    state.unread_bells.insert(ids[2]);
    let tree = build(&mut state, Instant::now());
    let s = sidebar(&tree);
    assert_eq!(s.elsewhere.len(), 1);
    assert!(s.elsewhere[0].has_unread_bell);
    assert_eq!(s.elsewhere[0].trailing, None);
}

#[test]
fn current_rows_carry_the_cwd_path_or_host_and_role() {
    use noriba_messaging::mirror::HostOs;
    let (mut state, ids) = state();
    state.projects[0].terminals[0].cwd = Some(PathBuf::from("/home/y/x"));
    let rid = add_remote(&mut state, HostOs::MacOs, "claude", "mac");
    let tree = build(&mut state, Instant::now());
    let s = sidebar(&tree);
    assert_eq!(s.current.len(), 3);
    assert_eq!(s.current[0].tid, ids[0]);
    assert_eq!(s.current[0].secondary.as_deref(), Some("~/x"));
    assert_eq!(s.current[0].secondary_truncate, TruncateMode::Start);
    assert_eq!(s.current[1].secondary, None, "no cwd: no faint text");
    assert_eq!(s.current[2].tid, rid);
    assert_eq!(s.current[2].secondary.as_deref(), Some("penkichi · mac"));
    assert_eq!(s.current[2].secondary_truncate, TruncateMode::Middle);
    assert_eq!(s.current_heading, Some("GENERAL · 3"));
}

#[test]
fn wsl_terminal_row_cwd_abbreviates_linux_home() {
    let (mut state, ids) = state();
    let spec = &mut state.projects[0].terminals[0];
    spec.shell = ShellChoice::Wsl { distribution: None };
    spec.home = Some(PathBuf::from("/home/yoichiro"));
    spec.cwd = Some(PathBuf::from("/home/yoichiro/projects/noriba"));
    let win_home = PathBuf::from(r"C:\Users\yoichiro");
    let tree = build_widget_tree_at(
        &mut state,
        VIEWPORT,
        (8.0, 16.0),
        Instant::now(),
        Some(&win_home),
    );
    let s = sidebar(&tree);
    let row = s.current.iter().find(|r| r.tid == ids[0]).unwrap();
    assert_eq!(row.secondary.as_deref(), Some("~/projects/noriba"));
}

#[test]
fn a_remote_row_without_a_role_shows_the_host_alone() {
    use noriba_messaging::mirror::HostOs;
    let (mut state, _) = state();
    add_remote(&mut state, HostOs::Windows, "fmv", "");
    let tree = build(&mut state, Instant::now());
    assert_eq!(
        sidebar(&tree).current[2].secondary.as_deref(),
        Some("penkichi")
    );
}

#[test]
fn scroll_offsets_are_clamped_back_into_the_state_and_reveal_is_consumed() {
    let (mut state, _) = state();
    state.panel_scroll_y = 1e9;
    state.rail_scroll_y = 1e9;
    state.sidebar_reveal_pending = true;
    let tree = build(&mut state, Instant::now());
    assert_eq!(state.panel_scroll_y, 0.0);
    assert_eq!(state.rail_scroll_y, 0.0);
    assert!(!state.sidebar_reveal_pending);
    let WidgetNode::Sidebar {
        rail_scroll_y,
        panel_scroll_y,
        ..
    } = &tree.nodes[0]
    else {
        panic!("the sidebar comes first");
    };
    assert_eq!((*rail_scroll_y, *panel_scroll_y), (0.0, 0.0));
}

#[test]
fn reveal_scrolls_the_active_tile_and_the_active_row_into_view() {
    let (mut state, _) = state();
    for i in 0..30 {
        state.add_project(format!("p{i}"));
    }
    let last = state.projects.len() - 1;
    let tids: Vec<TerminalId> = (0..30).map(|_| terminal(&mut state, last)).collect();
    state.active_project = Some(state.projects[last].id);
    state.active_terminal = Some(tids[29]);
    state.sidebar_reveal_pending = true;
    let tree = build(&mut state, Instant::now());
    assert!(state.rail_scroll_y > 0.0);
    assert!(state.panel_scroll_y > 0.0);
    let s = sidebar(&tree);
    let rail = GallerySidebar::new(s.rect, false)
        .with_rail(
            ProjectRail::new(Rect::default())
                .with_tiles((0..s.tiles.len()).map(|_| rail_tile("x")).collect()),
        )
        .rail;
    let list = rail.list_rect();
    let tile = s.tiles[last].rect;
    assert!(tile.y >= list.y && tile.bottom() <= list.bottom());
    let row = s.current[29].rect;
    assert!(row.y >= s.rect.y && row.bottom() <= s.rect.bottom());

    // Without a reveal the offsets stay where they are.
    let (rail_y, panel_y) = (state.rail_scroll_y, state.panel_scroll_y);
    state.active_terminal = Some(tids[0]);
    build(&mut state, Instant::now());
    assert_eq!(
        (state.rail_scroll_y, state.panel_scroll_y),
        (rail_y, panel_y)
    );
}

fn add_remote(
    state: &mut AppState,
    os: noriba_messaging::mirror::HostOs,
    name: &str,
    role: &str,
) -> TerminalId {
    use crate::messaging::mirror_watch::PeerKey;
    use noriba_messaging::mirror::WireCursor;
    let peer = PeerKey { instance: [1; 16] };
    let tid = state.remote.id_for(&peer, [9; 16]);
    state.remote.insert(RemoteTerminal {
        id: tid,
        remote_id: [9; 16],
        project: state.projects[0].id,
        peer,
        host: "penkichi".into(),
        os,
        role: role.into(),
        name: name.into(),
        cols: 80,
        lines: 24,
        status: WireStatus::Idle,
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
        link: LinkState::Live,
    });
    tid
}

fn cards(tree: &WidgetTree) -> &Vec<PreviewCardLayout> {
    tree.nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::PreviewCarousel { cards, .. } => Some(cards),
            _ => None,
        })
        .expect("a carousel node")
}

#[test]
fn remote_terminals_follow_local_ones_in_rows_and_cards() {
    use noriba_messaging::mirror::HostOs;
    let (mut state, ids) = state();
    let rid = add_remote(&mut state, HostOs::MacOs, "claude", "mac");
    let tree = build(&mut state, Instant::now());
    let s = sidebar(&tree);
    assert_eq!(s.current.len(), 3);
    assert_eq!(s.current[0].tid, ids[0]);
    assert!(s.current[0].remote.is_none());
    assert_eq!(s.current[2].tid, rid);
    assert_eq!(s.current[2].name, "claude");
    assert_eq!(
        s.current[2].remote,
        Some(RemoteMark {
            os: HostOs::MacOs,
            stale: false
        })
    );
    let cs = cards(&tree);
    assert_eq!(cs.len(), 3);
    assert!(cs[0].remote.is_none());
    assert_eq!(cs[2].tid, rid);
    assert_eq!(cs[2].remote.map(|m| m.os), Some(HostOs::MacOs));
}
