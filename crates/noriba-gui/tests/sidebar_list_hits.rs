//! #298: hit targets for the sidebar's list pane after a real frame.
#![cfg(target_os = "windows")]

use noriba_gui::app::App;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::{TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::ShellChoice;
use noriba_gui::widget_id::WidgetId;
use noriba_viewer::list::{ListOpen, ListRow};
use noriba_viewer::protocol::IpcRequest;

fn app_with_terminal() -> (App, TerminalId) {
    let mut app = App::new_test_app().expect("test app");
    let tid = TerminalId::new();
    app.state_mut().projects[0].terminals.push(TerminalSpec {
        home: None,
        id: tid,
        shell: ShellChoice::platform_default(),
        name: "t".into(),
        cwd: None,
        status: TerminalStatus::Alive,
        messaging: None,
    });
    app.state_mut().active_terminal = Some(tid);
    (app, tid)
}

fn frame(app: &mut App) {
    app.render().expect("a frame");
}

fn centre_dip(app: &App, id: &WidgetId) -> (f32, f32) {
    let px = app
        .test_widget_rect_px(id)
        .unwrap_or_else(|| panic!("missing hit rect for {id:?}"));
    let scale = app.present_scale();
    (
        (px.0 + px.2) as f32 * 0.5 / scale,
        (px.1 + px.3) as f32 * 0.5 / scale,
    )
}

fn file_row(label: &str) -> ListRow {
    ListRow {
        label: label.to_string(),
        insert: label.to_string(),
        open: Some(ListOpen::File {
            path: std::env::temp_dir().join(label),
            line: None,
        }),
    }
}

fn set_list(app: &mut App, rows: Vec<ListRow>) -> u64 {
    let tid = app.state().active_terminal.expect("active terminal");
    let resp = app.handle_ipc_request(IpcRequest::ListSet {
        terminal: tid.to_string(),
        title: None,
        rows,
        display_only: false,
    });
    assert!(resp.ok, "unexpected: {resp:?}");
    app.state().lists.get(tid).expect("stored list").rev
}

#[test]
fn the_pane_pushes_a_row_target_a_button_target_and_the_close_target() {
    let (mut app, _) = app_with_terminal();
    let rev = set_list(&mut app, vec![file_row("a.md"), file_row("b.md")]);
    frame(&mut app);

    let row0_px = app
        .test_widget_rect_px(&WidgetId::SidebarListRow(rev, 0))
        .expect("row 0 rect");
    let scale = app.present_scale();
    let row_hit_pt = (
        (row0_px.0 as f32 + 8.0 * scale) / scale,
        (row0_px.1 + row0_px.3) as f32 * 0.5 / scale,
    );
    assert_eq!(
        app.hit_test_at(row_hit_pt.0, row_hit_pt.1),
        Some(WidgetId::SidebarListRow(rev, 0))
    );

    let (bx, by) = centre_dip(&app, &WidgetId::SidebarListInsert(rev, 0));
    assert_eq!(
        app.hit_test_at(bx, by),
        Some(WidgetId::SidebarListInsert(rev, 0))
    );

    let (cx, cy) = centre_dip(&app, &WidgetId::SidebarListClose(rev));
    assert_eq!(
        app.hit_test_at(cx, cy),
        Some(WidgetId::SidebarListClose(rev))
    );
}

#[test]
fn a_row_scrolled_out_of_the_pane_has_no_target() {
    let (mut app, _) = app_with_terminal();
    let rows = (0..60)
        .map(|i| file_row(&format!("row-{i}.md")))
        .collect::<Vec<_>>();
    let rev = set_list(&mut app, rows);
    let tid = app.state().active_terminal.expect("active terminal");
    app.state_mut().lists.set_scroll_y(tid, 1e9);
    frame(&mut app);

    // Row 0 is scrolled above the rows view, so it has no hit target.
    assert!(
        app.test_widget_rect_px(&WidgetId::SidebarListRow(rev, 0))
            .is_none()
    );
    assert!(
        app.test_widget_rect_px(&WidgetId::SidebarListInsert(rev, 0))
            .is_none()
    );

    // A point in the heading band's text (left of the close button) hits Sidebar.
    let close_px = app
        .test_widget_rect_px(&WidgetId::SidebarListClose(rev))
        .expect("close rect");
    let scale = app.present_scale();
    let hx = (close_px.0 as f32 - 20.0 * scale) / scale;
    let hy = (close_px.1 + close_px.3) as f32 * 0.5 / scale;
    assert_eq!(app.hit_test_at(hx, hy), Some(WidgetId::Sidebar));
}

#[test]
fn without_a_list_the_hit_map_has_no_list_target_and_terminal_rows_still_hit() {
    let (mut app, _) = app_with_terminal();
    let tid = app.state().active_terminal.expect("active terminal");
    frame(&mut app);

    let card_px = app
        .test_widget_rect_px(&WidgetId::Sidebar)
        .expect("sidebar rect");
    let scale = app.present_scale();
    let px = (card_px.2 as f32 - 40.0 * scale) / scale;
    let py = (card_px.3 as f32 - 20.0 * scale) / scale;
    assert_eq!(app.hit_test_at(px, py), Some(WidgetId::Sidebar));

    let (tx, ty) = centre_dip(&app, &WidgetId::TerminalListItem(tid));
    assert_eq!(
        app.hit_test_at(tx, ty),
        Some(WidgetId::TerminalListItem(tid))
    );
}

#[test]
fn a_collapsed_sidebar_has_no_list_target() {
    let (mut app, _) = app_with_terminal();
    let rev = set_list(&mut app, vec![file_row("a.md")]);
    app.state_mut().sidebar_collapsed = true;
    frame(&mut app);

    assert!(
        app.test_widget_rect_px(&WidgetId::SidebarListRow(rev, 0))
            .is_none()
    );
    assert!(
        app.test_widget_rect_px(&WidgetId::SidebarListInsert(rev, 0))
            .is_none()
    );
    assert!(
        app.test_widget_rect_px(&WidgetId::SidebarListClose(rev))
            .is_none()
    );
}

/// #474: a remote terminal's pane has row targets only.
#[test]
fn a_remote_pane_pushes_row_targets_and_no_button_targets() {
    let mut app = App::new_test_app().expect("test app");
    let pid = app.state().active_project.expect("seeded project");
    let tid = app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    let rev = app.state_mut().lists.replace_remote(
        tid,
        None,
        vec!["a.md".to_string(), "b.md".to_string()],
    );
    frame(&mut app);

    for index in 0..2 {
        assert!(
            app.test_widget_rect_px(&WidgetId::SidebarListRow(rev, index))
                .is_some()
        );
        assert!(
            app.test_widget_rect_px(&WidgetId::SidebarListInsert(rev, index))
                .is_none()
        );
    }
    assert!(
        app.test_widget_rect_px(&WidgetId::SidebarListClose(rev))
            .is_none()
    );
}
