//! `build::sidebar_list_tests`: #298 sidebar list pane in `build_sidebar_node`.

use std::path::PathBuf;

use super::*;
use crate::state::project::TerminalSpec;
use crate::state::shell_choice::ShellChoice;
use crate::widget_tree::draw::gallery_sidebar_from_node;
use noriba_gallery::widgets::SidebarListPane;
use noriba_viewer::list::{ListOpen, ListRow};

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

fn file_row(label: &str) -> ListRow {
    ListRow {
        label: label.to_string(),
        insert: label.to_string(),
        open: ListOpen::File {
            path: PathBuf::from(label),
            line: None,
        },
    }
}

fn url_row(label: &str) -> ListRow {
    ListRow {
        label: label.to_string(),
        insert: label.to_string(),
        open: ListOpen::Url {
            url: "https://example.com".to_string(),
        },
    }
}

const VIEWPORT: Rect = Rect::new(0.0, 0.0, 1280.0, 720.0);

fn build(state: &mut AppState, now: Instant) -> WidgetTree {
    let home = PathBuf::from("/home/y");
    build_widget_tree_at(state, VIEWPORT, (8.0, 16.0), now, Some(&home))
}

fn sidebar_node(tree: &WidgetTree) -> &WidgetNode {
    tree.nodes
        .iter()
        .find(|n| matches!(n, WidgetNode::Sidebar { .. }))
        .expect("sidebar node")
}

#[test]
fn the_active_terminals_list_becomes_the_pane_node() {
    let (mut state, ids) = state();
    let active = ids[1];
    let rev = state.lists.set(
        active,
        Some("Open issues".into()),
        vec![file_row("docs/a.md"), url_row("#1 Title")],
    );
    let tree = build(&mut state, Instant::now());
    let WidgetNode::Sidebar { list, .. } = sidebar_node(&tree) else {
        unreachable!()
    };
    assert_eq!(
        list.as_ref(),
        Some(&SidebarListNode {
            tid: active,
            rev,
            heading: "OPEN ISSUES \u{00b7} 2".to_string(),
            rows: vec!["docs/a.md".to_string(), "#1 Title".to_string()],
            scroll_y: 0.0,
            insert_enabled: true,
        })
    );
}

#[test]
fn no_list_no_active_terminal_or_a_collapsed_sidebar_builds_no_pane() {
    // (a) no list set -> None
    let (mut s, ids) = state();
    let tree = build(&mut s, Instant::now());
    let WidgetNode::Sidebar { list, .. } = sidebar_node(&tree) else {
        unreachable!()
    };
    assert!(list.is_none());

    // (b) list set on a background terminal only -> None
    let bg = ids[0];
    s.lists.set(bg, None, vec![file_row("bg.md")]);
    let tree = build(&mut s, Instant::now());
    let WidgetNode::Sidebar { list, .. } = sidebar_node(&tree) else {
        unreachable!()
    };
    assert!(list.is_none());

    // (c) list set on the active terminal + sidebar_collapsed = true -> None,
    // and state.lists.get(active) is still Some.
    let active = ids[1];
    s.lists.set(active, None, vec![file_row("active.md")]);
    s.sidebar_collapsed = true;
    let tree = build(&mut s, Instant::now());
    let WidgetNode::Sidebar { list, .. } = sidebar_node(&tree) else {
        unreachable!()
    };
    assert!(list.is_none());
    assert!(s.lists.get(active).is_some());

    // (d) expanded with a list stored, but no active terminal -> None
    s.sidebar_collapsed = false;
    s.active_terminal = None;
    let tree = build(&mut s, Instant::now());
    let WidgetNode::Sidebar { list, .. } = sidebar_node(&tree) else {
        unreachable!()
    };
    assert!(list.is_none());
}

#[test]
fn the_default_heading_is_list() {
    let (mut state, ids) = state();
    let active = ids[1];
    state.lists.set(
        active,
        None,
        vec![file_row("a.md"), file_row("b.md"), file_row("c.md")],
    );
    let tree = build(&mut state, Instant::now());
    let WidgetNode::Sidebar { list, .. } = sidebar_node(&tree) else {
        unreachable!()
    };
    let node = list.as_ref().expect("list node");
    assert_eq!(node.heading, "LIST \u{00b7} 3");
}

#[test]
fn the_scroll_is_clamped_and_written_back() {
    let (mut state, ids) = state();
    let active = ids[1];
    let rows = (0..50)
        .map(|i| file_row(&format!("row-{i}.md")))
        .collect::<Vec<_>>();
    state.lists.set(active, None, rows);
    state.lists.set_scroll_y(active, 1e9);
    let tree = build(&mut state, Instant::now());
    let node = sidebar_node(&tree);
    let gallery = gallery_sidebar_from_node(node, None, None).expect("sidebar");
    let expected_max = gallery.list.as_ref().expect("gallery pane").max_scroll();
    assert!(expected_max > 0.0);

    let WidgetNode::Sidebar { list, .. } = node else {
        unreachable!()
    };
    let list_node = list.as_ref().expect("list node");
    assert_eq!(list_node.scroll_y, expected_max);
    assert_eq!(
        state.lists.get(active).expect("stored list").scroll_y,
        expected_max
    );
}

#[test]
fn the_panel_rows_are_placed_in_the_shrunk_panel() {
    let (mut state, ids) = state();
    let active = ids[1];
    state.lists.set(
        active,
        None,
        vec![file_row("a.md"), file_row("b.md"), file_row("c.md")],
    );
    let now = Instant::now();
    let home = PathBuf::from("/home/y");
    let tree = build_widget_tree_at(
        &mut state,
        Rect::new(0.0, 0.0, 1280.0, 600.0),
        (8.0, 16.0),
        now,
        Some(&home),
    );
    let gallery = gallery_sidebar_from_node(sidebar_node(&tree), None, None).expect("sidebar");
    assert_eq!(
        gallery.panel_rect().expect("panel rect").height,
        600.0 - 133.0
    );
    assert_eq!(gallery.list_rect().expect("list rect").height, 133.0);
}

#[test]
fn an_exited_terminal_disables_the_insert_buttons() {
    let (mut state, ids) = state();
    let active = ids[1];
    state.lists.set(active, None, vec![file_row("a.md")]);
    state.projects[0].terminals[1].status = TerminalStatus::Dead {
        exit_code: Some(0),
        signal: None,
    };
    let tree = build(&mut state, Instant::now());
    let WidgetNode::Sidebar { list, .. } = sidebar_node(&tree) else {
        unreachable!()
    };
    let node = list.as_ref().expect("list node");
    assert!(!node.insert_enabled);
}

#[test]
fn a_long_label_makes_the_pane_taller_than_a_short_one() {
    let (mut short_state, short_ids) = state();
    short_state
        .lists
        .set(short_ids[1], None, vec![file_row("short.md")]);
    let short_tree = build(&mut short_state, Instant::now());
    let short_gallery =
        gallery_sidebar_from_node(sidebar_node(&short_tree), None, None).expect("short sidebar");
    let short_h = short_gallery.list_rect().expect("short list rect").height;

    let (mut long_state, long_ids) = state();
    let long_label = "very/long/path/that/wraps/across/multiple/lines/in/the/sidebar/list/pane/example_file_name.rs";
    long_state
        .lists
        .set(long_ids[1], None, vec![file_row(long_label)]);
    let long_tree = build(&mut long_state, Instant::now());
    let long_gallery =
        gallery_sidebar_from_node(sidebar_node(&long_tree), None, None).expect("long sidebar");
    let long_pane = long_gallery.list.as_ref().expect("long pane");
    let long_h = long_gallery.list_rect().expect("long list rect").height;

    assert!(long_h > short_h, "{long_h} should exceed {short_h}");
    assert_eq!(
        long_pane.row_rect(0).expect("row 0").height,
        SidebarListPane::row_height(3)
    );
}

#[test]
fn reveal_and_subsequent_frames_clamp_panel_scroll_against_the_shrunk_slot() {
    let (mut state, _) = state();
    for _ in 0..16 {
        terminal(&mut state, 0);
    }
    let last_tid = state.projects[0]
        .terminals
        .last()
        .expect("last terminal")
        .id;
    state.active_terminal = Some(last_tid);

    let now = Instant::now();
    let home = PathBuf::from("/home/y");
    let rect = Rect::new(0.0, 0.0, 1280.0, 600.0);

    // Measure the unshrunk panel's max_scroll before attaching a list.
    let unshrunk_tree = build_widget_tree_at(&mut state, rect, (8.0, 16.0), now, Some(&home));
    let unshrunk_gallery =
        gallery_sidebar_from_node(sidebar_node(&unshrunk_tree), None, None).expect("sidebar");
    let unshrunk_max = unshrunk_gallery
        .panel
        .as_ref()
        .expect("unshrunk panel")
        .max_scroll();

    // Now attach the list and trigger reveal.
    state.lists.set(
        last_tid,
        None,
        vec![file_row("a.md"), file_row("b.md"), file_row("c.md")],
    );
    state.panel_scroll_y = 0.0;
    state.sidebar_reveal_pending = true;

    // Build with the list and reveal pending.
    let tree = build_widget_tree_at(&mut state, rect, (8.0, 16.0), now, Some(&home));
    let gallery = gallery_sidebar_from_node(sidebar_node(&tree), None, None).expect("sidebar");
    let shrunk_panel = gallery.panel.as_ref().expect("shrunk panel");
    let shrunk_max = shrunk_panel.max_scroll();
    assert!(
        shrunk_max > unshrunk_max,
        "shrunk_max ({shrunk_max}) should exceed unshrunk_max ({unshrunk_max})"
    );
    assert_eq!(state.panel_scroll_y, shrunk_max);
    assert_eq!(shrunk_panel.scroll_y, shrunk_max);

    // Subsequent build without reveal must preserve the shrunk-slot scroll.
    let next_tree = build_widget_tree_at(&mut state, rect, (8.0, 16.0), now, Some(&home));
    let next_gallery =
        gallery_sidebar_from_node(sidebar_node(&next_tree), None, None).expect("next sidebar");
    assert_eq!(state.panel_scroll_y, shrunk_max);
    assert_eq!(
        next_gallery.panel.as_ref().expect("next panel").scroll_y,
        shrunk_max
    );
}

#[test]
fn wrapped_list_scroll_is_not_truncated_to_one_line_heights() {
    let (mut state, ids) = state();
    let active = ids[1];
    let long_label = "very/long/path/that/wraps/across/multiple/lines/in/the/sidebar/list/pane/example_file_name.rs";
    let rows = vec![file_row(long_label); 20];
    state.lists.set(active, None, rows);
    state.lists.set_scroll_y(active, 1e9);

    let now = Instant::now();
    let home = PathBuf::from("/home/y");
    let tree = build_widget_tree_at(
        &mut state,
        Rect::new(0.0, 0.0, 1280.0, 600.0),
        (8.0, 16.0),
        now,
        Some(&home),
    );
    let node = sidebar_node(&tree);
    let gallery = gallery_sidebar_from_node(node, None, None).expect("sidebar");
    let gallery_pane = gallery.list.as_ref().expect("gallery pane");
    let expected_max = gallery_pane.max_scroll();

    assert!(
        expected_max > 30.0 * 20.0 + 6.0,
        "expected_max ({expected_max}) should exceed 1-line max_scroll"
    );

    let WidgetNode::Sidebar { list, .. } = node else {
        unreachable!()
    };
    let list_node = list.as_ref().expect("list node");
    assert_eq!(list_node.scroll_y, expected_max);
    assert_eq!(
        state.lists.get(active).expect("stored list").scroll_y,
        expected_max
    );
    assert_eq!(gallery_pane.scroll_y, expected_max);
}

/// The `sidebar-list` pixel scene (tests/pixel_snapshots.rs) shows these
/// three labels at the expanded sidebar's list pane width (288 - rail - divider).
/// Keep them in step: the scene is only worth blessing if they wrap to 1, 2
/// and 3 (elided) lines.
#[test]
fn the_pixel_scene_labels_wrap_to_one_two_and_three_lines() {
    use noriba_gallery::widgets::sidebar_list_pane::wrap_label;
    use noriba_gallery::widgets::{ProjectRail, Sidebar};

    let pane_width = Sidebar::DEFAULT_WIDTH_PX - ProjectRail::WIDTH_PX - Sidebar::DIVIDER_PX;
    let cells = SidebarListPane::cells_for_width(pane_width);
    let short = wrap_label("README.md", cells);
    let two = wrap_label("crates/noriba-gui/src/app/list_ops.rs", cells);
    let long = wrap_label(
        "#298 Sidebar: show a per-terminal list in the lower part of the panel, filled from noriba-cli",
        cells,
    );
    assert_eq!(short.len(), 1, "{short:?} at {cells} cells");
    assert_eq!(two.len(), 2, "{two:?} at {cells} cells");
    assert_eq!(long.len(), 3, "{long:?} at {cells} cells");
    assert_eq!(long.concat().matches('\u{2026}').count(), 1, "{long:?}");
}
