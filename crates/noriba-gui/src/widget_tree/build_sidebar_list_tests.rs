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
        open: Some(ListOpen::File {
            path: PathBuf::from(label),
            line: None,
        }),
    }
}

fn url_row(label: &str) -> ListRow {
    ListRow {
        label: label.to_string(),
        insert: label.to_string(),
        open: Some(ListOpen::Url {
            url: "https://example.com".to_string(),
        }),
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
            openable: vec![true, true],
            scroll_y: 0.0,
            insert_enabled: true,
            display_only: false,
            closable: true,
        })
    );
}

#[test]
fn a_row_without_a_target_is_not_openable() {
    let (mut state, ids) = state();
    let plain = ListRow {
        label: "Mode  Length Name".to_string(),
        insert: "Mode  Length Name".to_string(),
        open: None,
    };
    state.lists.set(
        ids[1],
        None,
        vec![file_row("docs/a.md"), url_row("#1 Title"), plain],
    );
    let tree = build(&mut state, Instant::now());
    let WidgetNode::Sidebar { list, .. } = sidebar_node(&tree) else {
        unreachable!()
    };
    assert_eq!(
        list.as_ref().map(|l| l.openable.clone()),
        Some(vec![true, true, false])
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
        long_pane.row_rects().next().expect("row 0").1.height,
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

fn plain_row(label: &str) -> ListRow {
    ListRow {
        label: label.to_string(),
        insert: label.to_string(),
        open: None,
    }
}

fn list_node(tree: &WidgetTree) -> &SidebarListNode {
    let WidgetNode::Sidebar { list, .. } = sidebar_node(tree) else {
        unreachable!()
    };
    list.as_ref().expect("list node")
}

/// Draws `tree` the way a frame does, with `hovered` fully hovered, and
/// returns the draw command count and the hit map.
fn draw_with_hover(
    tree: &WidgetTree,
    hovered: Option<crate::widget_id::WidgetId>,
) -> (usize, crate::hit_test::HitTestMap) {
    use crate::animation::AnimationState;
    use crate::widget_tree::draw::walk_and_draw;
    use noriba_gallery::tokens::Palette;
    use noriba_gallery::ui_fonts::UiFonts;
    use noriba_render::{RecordingCanvas, ShadowFactory, ShadowId, ShadowSpec};

    struct DummyShadowFactory;
    impl ShadowFactory for DummyShadowFactory {
        fn create_shadow(
            &mut self,
            _spec: &ShadowSpec,
        ) -> Result<ShadowId, noriba_render::RenderError> {
            Ok(ShadowId(0))
        }
    }
    let now = Instant::now();
    let palette = Palette::cool_dark();
    let fonts =
        UiFonts::new(std::rc::Rc::new(noriba_render::FakeFontLoader::new())).expect("ui fonts");
    let shadows = crate::shadows::bake_all(&mut DummyShadowFactory, &palette).expect("shadows");
    let mut animations = AnimationState::new();
    if let Some(id) = hovered {
        animations.start_hover_in(id, now);
    }
    let mut canvas = RecordingCanvas::new(1.0);
    let mut hits = crate::hit_test::HitTestMap::new();
    walk_and_draw(
        tree,
        &mut canvas,
        now + std::time::Duration::from_millis(200),
        &palette,
        &fonts,
        &shadows,
        &animations,
        None,
        &mut hits,
        false,
        None,
    );
    (canvas.cmds.len(), hits)
}

#[test]
fn a_display_only_list_builds_a_display_only_node() {
    let (mut state, ids) = state();
    state.lists.replace(
        ids[1],
        None,
        vec![file_row("a.md"), plain_row("\u{2705} Task 1")],
        true,
    );
    let tree = build(&mut state, Instant::now());
    let node = list_node(&tree);
    assert!(node.display_only);
    assert_eq!(node.openable, vec![true, false]);
}

#[test]
fn a_display_only_list_has_no_insert_hits_and_no_hover_on_plain_rows() {
    use crate::widget_id::WidgetId;
    let (mut state, ids) = state();
    let rev = state.lists.replace(
        ids[1],
        None,
        vec![file_row("a.md"), plain_row("\u{2705} Task 1")],
        true,
    );
    let tree = build(&mut state, Instant::now());
    let (still, _) = draw_with_hover(&tree, None);
    let (plain_row_hover, hits) = draw_with_hover(&tree, Some(WidgetId::SidebarListRow(rev, 1)));
    let (open_row_hover, _) = draw_with_hover(&tree, Some(WidgetId::SidebarListRow(rev, 0)));
    assert!(hits.rect_of(&WidgetId::SidebarListRow(rev, 1)).is_some());
    for index in 0..2 {
        assert!(
            hits.rect_of(&WidgetId::SidebarListInsert(rev, index))
                .is_none(),
            "row {index} has an insert hit"
        );
    }
    assert_eq!(plain_row_hover, still, "a plain row shows no hover");
    assert!(open_row_hover > still, "an openable row still shows hover");
}

#[test]
fn build_and_draw_wrap_a_display_only_list_alike() {
    let (mut state, ids) = state();
    let active = ids[1];
    // Probe the pane width the tree really uses with a throwaway build.
    state
        .lists
        .replace(active, None, vec![file_row("a.md")], true);
    let probe = build(&mut state, Instant::now());
    let width = gallery_sidebar_from_node(sidebar_node(&probe), None, None)
        .expect("sidebar")
        .list
        .as_ref()
        .expect("pane")
        .rect
        .width;
    // Too long for a normal row, short enough once the button is gone.
    let len = SidebarListPane::cells_for_width(width) + 2;
    assert!(len <= SidebarListPane::cells_for_width_without_button(width));
    let label = "a".repeat(len);
    state
        .lists
        .replace(active, None, vec![file_row(&label); 20], true);
    state.lists.set_scroll_y(active, 1e9);

    let tree = build(&mut state, Instant::now());
    let node = sidebar_node(&tree);
    let gallery = gallery_sidebar_from_node(node, None, None).expect("sidebar");
    let pane = gallery.list.as_ref().expect("gallery pane");
    assert_eq!(pane.rows[0].lines.len(), 1, "draw wraps it as display-only");
    assert!(pane.max_scroll() > 0.0);
    assert_eq!(list_node(&tree).scroll_y, pane.max_scroll());
    assert_eq!(
        state.lists.get(active).expect("stored list").scroll_y,
        pane.max_scroll()
    );
}

#[test]
fn a_normal_list_still_has_insert_hits() {
    use crate::widget_id::WidgetId;
    let (mut state, ids) = state();
    let rev = state.lists.replace(
        ids[1],
        None,
        vec![file_row("a.md"), plain_row("plain")],
        false,
    );
    let tree = build(&mut state, Instant::now());
    assert!(!list_node(&tree).display_only);
    let (_, hits) = draw_with_hover(&tree, None);
    for index in 0..2 {
        assert!(
            hits.rect_of(&WidgetId::SidebarListInsert(rev, index))
                .is_some()
        );
    }
}

/// #474: a test app whose active terminal is a remote one.
fn remote_app() -> (crate::app::App, TerminalId) {
    let mut app = crate::app::App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    let tid = app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    (app, tid)
}

#[test]
fn a_remote_terminal_with_a_list_gets_a_pane_without_a_close_button() {
    let (mut app, tid) = remote_app();
    let rev = app.state_mut().lists.replace_remote(
        tid,
        Some("Tasks".into()),
        vec!["a".into(), "b".into()],
    );
    let tree = build(app.state_mut(), Instant::now());
    assert_eq!(
        list_node(&tree),
        &SidebarListNode {
            tid,
            rev,
            heading: "TASKS \u{00b7} 2".to_string(),
            rows: vec!["a".to_string(), "b".to_string()],
            openable: vec![false, false],
            scroll_y: 0.0,
            insert_enabled: false,
            display_only: true,
            closable: false,
        }
    );
}

#[test]
fn a_remote_terminal_without_a_list_has_no_pane() {
    let (mut app, _) = remote_app();
    let tree = build(app.state_mut(), Instant::now());
    let WidgetNode::Sidebar { list, .. } = sidebar_node(&tree) else {
        unreachable!()
    };
    assert!(list.is_none());
}

#[test]
fn a_local_list_is_still_closable() {
    let (mut state, ids) = state();
    state.lists.set(ids[1], None, vec![file_row("a.md")]);
    let tree = build(&mut state, Instant::now());
    assert!(list_node(&tree).closable);
    let sidebar = gallery_sidebar_from_node(sidebar_node(&tree), None, None).expect("sidebar");
    assert!(sidebar.list.expect("pane").close_rect().width > 0.0);
}

#[test]
fn the_drawn_pane_matches_the_node() {
    let (mut app, tid) = remote_app();
    app.state_mut()
        .lists
        .replace_remote(tid, None, vec!["a".into()]);
    let tree = build(app.state_mut(), Instant::now());
    let sidebar = gallery_sidebar_from_node(sidebar_node(&tree), None, None).expect("sidebar");
    let pane = sidebar.list.expect("pane");
    assert!(pane.display_only && !pane.closable && !pane.insert_enabled);
    assert_eq!(pane.close_rect().width, 0.0);
}
