//! #474: a remote terminal's list in the sidebar pane is view-only: it
//! scrolls and shows tooltips, and no click reaches anything.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::SidebarListPane;
use noriba_messaging::mirror::InputKey;
use noriba_pty::FakePty;

use crate::app::{App, CursorShape, InputHost, InputRouter, WheelOutcome};
use crate::state::ids::TerminalId;
use crate::widget_id::WidgetId;
use crate::window::{MOD_SHIFT, MouseButton};

struct QuietHost;

impl InputHost for QuietHost {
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

struct Fx {
    app: App,
    /// The remote terminal, which is the active one.
    tid: TerminalId,
    /// The PTY of a local terminal beside it.
    fake: Arc<Mutex<FakePty>>,
    rev: u64,
}

/// A rendered app whose active remote terminal has a list of `labels`, with
/// every send toward the peer recorded. The terminal waits and its peer takes
/// `Seen` and replies, and one send of each kind is already recorded, so a
/// second one would show.
fn fx(labels: Vec<String>) -> Fx {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let (_, fake) = app.test_seed_fake_session();
    let pid = app.state().active_project.expect("seeded project");
    let tid = app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    app.test_record_remote_input_sends(true);
    app.test_record_remote_seen();
    app.state_mut()
        .remote
        .get_mut(tid)
        .expect("remote terminal")
        .wait_epoch = Some(1);
    let peer = app.state().remote.get(tid).unwrap().peer.clone();
    app.state_mut()
        .remote
        .peer_mut(&peer)
        .expect("peer")
        .app_version = "1.2.0".into();
    app.set_window_active_for_test(true);
    let rev = app
        .state_mut()
        .lists
        .replace_remote(tid, Some("Tasks".into()), labels);
    app.render().unwrap();
    assert_eq!(app.test_remote_seen_sent().len(), 1, "Seen can be recorded");
    app.test_open_remote_input(tid);
    app.test_send_remote_input_key(InputKey::Enter);
    assert_eq!(
        app.test_remote_input_sends().len(),
        1,
        "input can be recorded"
    );
    app.close_remote_input();
    app.render().unwrap();
    Fx {
        app,
        tid,
        fake,
        rev,
    }
}

fn two_rows() -> Vec<String> {
    vec!["README.md".into(), "https://example.com/".into()]
}

fn drawn_pane(app: &App) -> Option<SidebarListPane> {
    let node = app.last_sidebar_node().expect("sidebar node");
    crate::widget_tree::draw::gallery_sidebar_from_node(node, None, None)
        .expect("gallery sidebar")
        .list
}

fn centre_px(app: &App, rect: Rect) -> (i32, i32) {
    let scale = app.test_backend_dpi_scale();
    (
        ((rect.x + rect.width * 0.5) * scale).round() as i32,
        ((rect.y + rect.height * 0.5) * scale).round() as i32,
    )
}

/// Everything a click in the pane could change.
fn observed(f: &Fx) -> String {
    format!(
        "{:?}",
        (
            f.fake.lock().unwrap().outgoing().to_vec(),
            &f.app.state().viewer,
            &f.app.state().browser,
            f.app.state().lists.get(f.tid),
            f.app.test_remote_input_sends(),
            f.app.test_remote_seen_sent(),
            f.app.state().remote_input.is_some(),
            f.app.link_probes.len(),
            f.app.modal_stack().len(),
            f.app.state().active_terminal,
        )
    )
}

#[test]
fn a_remote_list_is_drawn_without_buttons_and_has_no_button_targets() {
    let f = fx(two_rows());
    let pane = drawn_pane(&f.app).expect("pane");
    assert_eq!(pane.heading, "TASKS \u{00b7} 2");
    assert!(pane.display_only);
    assert!(!pane.closable);
    assert!(!pane.insert_enabled);
    assert!(
        f.app
            .hits
            .rect_of(&WidgetId::SidebarListRow(f.rev, 0))
            .is_some()
    );
    assert!(
        f.app
            .hits
            .rect_of(&WidgetId::SidebarListClose(f.rev))
            .is_none()
    );
    for index in 0..2 {
        assert!(
            f.app
                .hits
                .rect_of(&WidgetId::SidebarListInsert(f.rev, index))
                .is_none()
        );
    }
}

#[test]
fn a_remote_terminal_without_rows_or_with_a_collapsed_sidebar_has_no_pane() {
    let mut f = fx(Vec::new());
    assert!(drawn_pane(&f.app).is_none(), "no rows");
    f.app.state_mut().lists.clear(f.tid);
    f.app.render().unwrap();
    assert!(drawn_pane(&f.app).is_none(), "no list");
    f.app
        .state_mut()
        .lists
        .replace_remote(f.tid, None, two_rows());
    f.app.render().unwrap();
    assert_eq!(drawn_pane(&f.app).expect("pane").heading, "LIST \u{00b7} 2");
    f.app.state_mut().sidebar_collapsed = true;
    f.app.render().unwrap();
    assert!(drawn_pane(&f.app).is_none(), "collapsed");
}

#[test]
fn clicks_on_a_remote_list_change_nothing() {
    let mut f = fx(two_rows());
    let pane = drawn_pane(&f.app).expect("pane");
    // Where the buttons of a local pane would be.
    let with_buttons = pane.clone().with_closable(true).with_display_only(false);
    let mut points = vec![centre_px(&f.app, with_buttons.close_rect())];
    for (_, _, insert) in with_buttons.row_rects() {
        points.push(centre_px(&f.app, insert));
    }
    for (_, row, _) in pane.row_rects() {
        points.push(centre_px(&f.app, row));
    }
    assert_eq!(points.len(), 5);
    let before = observed(&f);

    let mut router = InputRouter::new();
    for (x, y) in points {
        for mods in [0, MOD_SHIFT] {
            router.on_mouse_down(&mut f.app, &mut QuietHost, MouseButton::Left, x, y, mods);
            router.on_mouse_up(&mut f.app, &mut QuietHost, MouseButton::Left, x, y);
            f.app.render().unwrap();
            assert_eq!(observed(&f), before, "click at {x},{y} mods {mods}");
        }
    }
}

#[test]
fn stale_row_and_close_actions_on_a_remote_list_change_nothing() {
    let mut f = fx(two_rows());
    // With the reply panel open, a key sent by an action would be recorded.
    f.app.test_open_remote_input(f.tid);
    let before = observed(&f);
    for index in 0..2 {
        f.app.insert_list_row(f.rev, index);
        f.app.open_list_row(f.rev, index, false);
    }
    f.app.close_list(f.rev);
    assert_eq!(observed(&f), before);
}

#[test]
fn the_wheel_scrolls_a_remote_list_and_stops_at_the_end() {
    let mut f = fx((0..60).map(|i| format!("row {i}")).collect());
    let pane = drawn_pane(&f.app).expect("pane");
    let (x, y) = centre_px(&f.app, pane.rows_view());
    let scroll = |app: &App, tid| app.state().lists.get(tid).unwrap().scroll_y;

    assert_eq!(
        f.app.handle_wheel(-120, x, y, 0),
        WheelOutcome::LocalScrolled
    );
    assert_eq!(scroll(&f.app, f.tid), App::LIST_WHEEL_PX);
    for _ in 0..100 {
        f.app.handle_wheel(-120, x, y, 0);
    }
    f.app.render().unwrap();
    assert_eq!(scroll(&f.app, f.tid), pane.max_scroll());
}

#[test]
fn hovering_a_remote_row_shows_its_full_label() {
    let label = "Task 3: a very long label that will be elided in the sidebar pane";
    let mut f = fx(vec![label.into()]);
    let row = f
        .app
        .hits
        .rect_of(&WidgetId::SidebarListRow(f.rev, 0))
        .expect("row hit");
    let (x, y) = centre_px(&f.app, row);
    InputRouter::new().on_mouse_move(&mut f.app, &mut QuietHost, x, y, 0, 0);

    let later = Instant::now() + Duration::from_secs(1);
    let shown = f
        .app
        .test_state_mut()
        .tooltip
        .visible_at(later)
        .map(|t| t.text.clone());
    assert_eq!(shown.as_deref(), Some(label));
}
