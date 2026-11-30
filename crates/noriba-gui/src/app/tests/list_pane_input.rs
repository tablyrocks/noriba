//! End-to-end click-through tests for the sidebar list pane (#298),
//! routed through `InputRouter::on_mouse_down`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use noriba_config::browser::OpenLinksIn;
use noriba_pty::FakePty;
use noriba_viewer::link::ExternalKind;
use noriba_viewer::list::{ListOpen, ListRow};

use crate::app::{App, InputHost, InputRouter};
use crate::state::ids::TerminalId;
use crate::state::modal::ModalForm;
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetNode;
use crate::window::{MOD_SHIFT, MouseButton};

fn setup(rows: Vec<ListRow>) -> (App, TerminalId, Arc<Mutex<FakePty>>) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let (tid, fake) = app.test_seed_fake_session();
    app.state_mut().lists.set(tid, Some("List".into()), rows);
    app.render().unwrap();
    (app, tid, fake)
}

fn hit_centre(app: &App, id: &WidgetId) -> (i32, i32) {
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

struct QuietHost;
impl InputHost for QuietHost {
    fn set_cursor(&mut self, _: crate::app::CursorShape) {}
    fn double_click_interval(&self) -> std::time::Duration {
        std::time::Duration::from_millis(500)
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

fn click(app: &mut App, button: MouseButton, (x, y): (i32, i32), mods: u32) {
    let mut r = InputRouter::new();
    r.on_mouse_down(app, &mut QuietHost, button, x, y, mods);
}

#[test]
fn a_left_click_on_the_button_types_into_the_terminal() {
    let (mut app, tid, fake) = setup(vec![ListRow {
        label: "main.rs".into(),
        open: Some(ListOpen::Url {
            url: "https://example.com/main.rs".into(),
        }),
        insert: "src/main.rs".into(),
    }]);
    let rev = app.state().lists.get(tid).unwrap().rev;
    let pos = hit_centre(&app, &WidgetId::SidebarListInsert(rev, 0));
    click(&mut app, MouseButton::Left, pos, 0);

    let written = String::from_utf8_lossy(fake.lock().unwrap().outgoing()).into_owned();
    assert_eq!(written, "src/main.rs");
}

#[test]
fn a_left_click_on_the_row_body_starts_the_probe() {
    let (mut app, tid, _fake) = setup(vec![ListRow {
        label: "notes.md".into(),
        open: Some(ListOpen::File {
            path: PathBuf::from(if cfg!(windows) {
                r"C:\noriba-test\notes.md"
            } else {
                "/noriba-test/notes.md"
            }),
            line: None,
        }),
        insert: "notes.md".into(),
    }]);
    let rev = app.state().lists.get(tid).unwrap().rev;
    let pos = hit_centre(&app, &WidgetId::SidebarListRow(rev, 0));
    click(&mut app, MouseButton::Left, pos, 0);

    assert_eq!(app.link_probes.len(), 1);
}

#[test]
fn a_shift_click_on_a_url_row_asks_for_the_os_browser() {
    let (mut app, tid, _fake) = setup(vec![ListRow {
        label: "https://example.com/".into(),
        open: Some(ListOpen::Url {
            url: "https://example.com/".into(),
        }),
        insert: "https://example.com/".into(),
    }]);
    app.settings.browser.open_links_in = OpenLinksIn::Noriba;
    let rev = app.state().lists.get(tid).unwrap().rev;
    let pos = hit_centre(&app, &WidgetId::SidebarListRow(rev, 0));

    // Without Shift the click must not ask for the OS browser.
    click(&mut app, MouseButton::Left, pos, 0);
    assert!(!matches!(
        app.modal_stack().last().map(|m| &m.form),
        Some(ModalForm::OpenExternal { .. })
    ));
    assert!(app.state().browser.get(tid).is_some());

    click(&mut app, MouseButton::Left, pos, MOD_SHIFT);
    assert!(matches!(
        app.modal_stack().last().map(|m| &m.form),
        Some(ModalForm::OpenExternal {
            kind: ExternalKind::Url,
            ..
        })
    ));
}

#[test]
fn a_right_or_middle_click_on_a_row_does_nothing() {
    let (mut app, tid, fake) = setup(vec![ListRow {
        label: "notes.md".into(),
        open: Some(ListOpen::File {
            path: PathBuf::from(if cfg!(windows) {
                r"C:\noriba-test\notes.md"
            } else {
                "/noriba-test/notes.md"
            }),
            line: None,
        }),
        insert: "notes.md".into(),
    }]);
    let rev = app.state().lists.get(tid).unwrap().rev;
    let row_pos = hit_centre(&app, &WidgetId::SidebarListRow(rev, 0));
    let btn_pos = hit_centre(&app, &WidgetId::SidebarListInsert(rev, 0));

    click(&mut app, MouseButton::Right, row_pos, 0);
    click(&mut app, MouseButton::Middle, row_pos, 0);
    click(&mut app, MouseButton::Right, btn_pos, 0);
    click(&mut app, MouseButton::Middle, btn_pos, 0);
    let close_pos = hit_centre(&app, &WidgetId::SidebarListClose(rev));
    click(&mut app, MouseButton::Right, close_pos, 0);
    click(&mut app, MouseButton::Middle, close_pos, 0);

    assert_eq!(app.link_probes.len(), 0);
    assert!(fake.lock().unwrap().outgoing().is_empty());
    assert!(app.state().lists.get(tid).is_some());
}

#[test]
fn a_click_on_the_close_button_removes_the_pane_on_the_next_frame() {
    let (mut app, tid, _fake) = setup(vec![ListRow {
        label: "First".into(),
        open: Some(ListOpen::Url {
            url: "https://example.com/1".into(),
        }),
        insert: "1".into(),
    }]);
    let rev = app.state().lists.get(tid).unwrap().rev;
    let pos = hit_centre(&app, &WidgetId::SidebarListClose(rev));
    click(&mut app, MouseButton::Left, pos, 0);
    app.render().unwrap();

    let node = app.last_sidebar_node().expect("sidebar node");
    let WidgetNode::Sidebar { rect, list, .. } = node else {
        panic!("expected Sidebar node");
    };
    assert!(list.is_none());
    let sidebar = crate::widget_tree::draw::gallery_sidebar_from_node(node, None, None)
        .expect("gallery sidebar");
    assert_eq!(sidebar.panel_rect().unwrap().height, rect.height);
}

#[test]
fn a_click_after_the_list_was_replaced_hits_nothing_stale() {
    let (mut app, tid, fake) = setup(vec![ListRow {
        label: "Old".into(),
        open: Some(ListOpen::Url {
            url: "https://example.com/old".into(),
        }),
        insert: "old-text".into(),
    }]);
    let old_rev = app.state().lists.get(tid).unwrap().rev;
    let old_pos = hit_centre(&app, &WidgetId::SidebarListInsert(old_rev, 0));

    // Replace the list WITHOUT rendering, then click where the old button was.
    app.state_mut().lists.set(
        tid,
        Some("New".into()),
        vec![ListRow {
            label: "New".into(),
            open: Some(ListOpen::Url {
                url: "https://example.com/new".into(),
            }),
            insert: "new-text".into(),
        }],
    );
    click(&mut app, MouseButton::Left, old_pos, 0);

    assert!(fake.lock().unwrap().outgoing().is_empty());
}
