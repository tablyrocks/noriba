//! #87 Task 15: while a remote terminal is active nothing typed, pasted or
//! clicked reaches anywhere, and a dropped key asks for no frame. Shortcuts
//! stay live.

use crate::app::{App, ClickRoute, CursorShape, InputHost, InputRouter, WheelOutcome};
use crate::shortcut::ShortcutScheme;
use crate::state::ids::TerminalId;
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetNode;
use crate::window::{MOD_CTRL, MOD_SHIFT};
use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::{HeaderAction, MainTerminalContainer};

use crate::app::DeadlineKind;

struct QuietHost;

impl InputHost for QuietHost {
    fn set_cursor(&mut self, _shape: CursorShape) {}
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

fn remote_app() -> (App, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    let rid = app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    assert_eq!(app.state().active_terminal, Some(rid));
    (app, rid)
}

#[cfg(target_os = "windows")]
fn invalidations(app: &App) -> u32 {
    app.window().test_invalidation_counts().0
}

#[cfg(not(target_os = "windows"))]
fn invalidations(_app: &App) -> u32 {
    0
}

#[test]
fn keys_chars_and_ime_to_a_remote_terminal_go_nowhere_and_ask_no_frame() {
    let (mut app, rid) = remote_app();
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    let mut host = QuietHost;
    let before = invalidations(&app);

    r.on_scalar(&mut app, 'a');
    let _ = r.route_key(&mut app, &mut host, 0x0D, 0, false, 1);
    app.send_key_repeated(
        crate::input::char_to_key_event('b', 0).expect("a key event"),
        3,
    );
    assert!(!app.handle_char('c'));
    app.begin_composition();
    assert!(app.composition.is_none(), "no preedit for a remote screen");
    app.update_composition_with_clauses("あ".into(), vec![0], &[], 1);
    app.commit_composition("あ".into());
    assert!(app.composition.is_none());
    app.test_send_user_input(rid, b"x");

    assert_eq!(invalidations(&app), before, "no frame for a dropped key");
    assert!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::EchoFallback)
            .is_none(),
        "no echo is awaited"
    );
    assert_eq!(app.frame_deadlines.earliest(), None);
}

#[test]
fn paste_and_right_click_to_a_remote_terminal_do_nothing() {
    let (mut app, rid) = remote_app();
    let before = invalidations(&app);
    app.send_as_paste("echo hi");
    assert!(!app.paste_into(rid, "echo hi", b"\r", true));
    assert!(!app.paste_clipboard() || app.frame_deadlines.earliest().is_none());

    app.set_clipboard_settings(noriba_config::settings::ClipboardSettings {
        right_click_paste: true,
        ..app.clipboard_settings()
    });
    assert!(app.window().write_clipboard_text("rm -rf /"));
    assert_eq!(app.handle_right_press(40, 40, 0), ClickRoute::Selection);
    assert_eq!(
        app.handle_right_press(40, 40, MOD_SHIFT),
        ClickRoute::Selection
    );

    assert_eq!(invalidations(&app), before);
    assert_eq!(app.frame_deadlines.earliest(), None);
    assert!(
        app.sessions.is_empty(),
        "no PTY was conjured for the remote"
    );
}

#[test]
fn mouse_press_drag_wheel_on_a_remote_body_select_nothing_and_send_nothing() {
    let (mut app, _rid) = remote_app();
    app.render().unwrap();
    assert_eq!(app.route_mouse(0), ClickRoute::Selection);
    assert_eq!(
        app.handle_mouse_click(crate::window::MouseButton::Left, 60, 200, 0),
        ClickRoute::Selection
    );
    app.begin_selection(60, 200, noriba_terminal::SelectionMode::Character);
    app.update_selection(160, 220);
    assert_eq!(app.handle_mouse_drag(160, 220, 1, 0), ClickRoute::Selection);
    assert_eq!(
        app.handle_mouse_release(
            crate::window::MouseButton::Left,
            160,
            220,
            0,
            ClickRoute::Selection
        ),
        ClickRoute::Selection
    );
    assert_eq!(app.selected_text(), None);
    // Over the terminal body (the sidebar scrolls on its own, v0.5.16).
    let body = app
        .last_tree
        .as_ref()
        .and_then(|t| {
            t.nodes.iter().find_map(|n| match n {
                WidgetNode::MainTerminalContainer { rect, .. } => Some(*rect),
                _ => None,
            })
        })
        .expect("a main terminal container");
    let s = app.present_scale();
    let (bx, by) = (
        ((body.x + body.width / 2.0) * s) as i32,
        ((body.y + body.height / 2.0) * s) as i32,
    );
    assert_eq!(app.handle_wheel(120, bx, by, 0), WheelOutcome::NoOp);
    assert_eq!(app.handle_wheel(-120, bx, by, 0), WheelOutcome::NoOp);
    assert_eq!(app.handle_wheel(120, bx, by, MOD_SHIFT), WheelOutcome::NoOp);
    assert!(app.sessions.is_empty());
}

#[test]
fn shortcuts_still_work_while_a_remote_terminal_is_active() {
    let (mut app, rid) = remote_app();
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    let mut host = QuietHost;
    let was = app.state().sidebar_collapsed;
    let _ = r.route_key(&mut app, &mut host, 0x42, MOD_CTRL | MOD_SHIFT, false, 1);
    assert_eq!(app.state().sidebar_collapsed, !was, "Ctrl+Shift+B toggles");

    // Closing the active remote terminal is a no-op.
    app.dispatch(crate::dispatch::WidgetAction::CloseTerminal(rid));
    assert!(app.modal_stack().is_empty(), "no close confirmation either");
    app.close_terminal(rid);
    assert!(
        app.state().is_remote(rid),
        "a remote terminal is not ours to close"
    );
    assert_eq!(app.state().active_terminal, Some(rid));
}

#[test]
fn the_main_header_close_button_is_gone_for_a_remote_terminal_only() {
    let (mut app, _rid) = remote_app();
    app.render().unwrap();
    let tree = app.last_tree.as_ref().expect("a rendered frame");
    let (rect, action) = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::MainTerminalContainer {
                rect,
                header_action,
                ..
            } => Some((*rect, *header_action)),
            _ => None,
        })
        .expect("a main terminal container");
    assert_eq!(action, HeaderAction::Reply);
    let close: Rect = MainTerminalContainer::new(rect, "").close_button().rect;
    let centre = (close.x + close.width / 2.0, close.y + close.height / 2.0);
    assert_ne!(
        app.hit_test_at(centre.0, centre.1),
        Some(WidgetId::MainTerminalClose)
    );

    // A local active terminal keeps it.
    let mut app = App::new_test_app().unwrap();
    let _ = app.test_seed_fake_session();
    app.render().unwrap();
    let tree = app.last_tree.as_ref().expect("a rendered frame");
    let rect = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::MainTerminalContainer {
                rect,
                header_action,
                ..
            } => {
                assert_eq!(*header_action, HeaderAction::Close);
                Some(*rect)
            }
            _ => None,
        })
        .expect("a main terminal container");
    let close = MainTerminalContainer::new(rect, "").close_button().rect;
    assert_eq!(
        app.hit_test_at(close.x + close.width / 2.0, close.y + close.height / 2.0),
        Some(WidgetId::MainTerminalClose)
    );
}

#[test]
fn a_file_dragged_over_a_remote_body_is_refused_and_its_drop_sends_nothing() {
    let mut app = App::new_test_app().unwrap();
    let (local, fake) = app.test_seed_fake_session();
    let pid = app.state().active_project.expect("seeded project");
    let rid = app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    assert_eq!(app.state().active_terminal, Some(rid));
    app.render().unwrap();
    let body = app.main_terminal_body_rect().expect("a body rect");
    let scale = app.present_scale();
    let x = ((body.x + body.width / 2.0) * scale) as i32;
    let y = ((body.y + body.height / 2.0) * scale) as i32;
    let before = invalidations(&app);

    assert!(!app.drop_would_accept(x, y), "no Copy cursor over a remote");
    app.on_drop_files(vec![std::path::PathBuf::from("a.txt")], x, y);

    assert!(fake.lock().unwrap().outgoing().is_empty());
    assert_eq!(invalidations(&app), before);

    // The same point accepts a drop once a local terminal is active again.
    app.set_active_terminal(local);
    app.render().unwrap();
    assert!(app.drop_would_accept(x, y));
}

#[cfg(target_os = "windows")]
#[test]
fn the_paste_chord_to_a_remote_terminal_asks_no_frame() {
    let (mut app, _rid) = remote_app();
    assert!(app.window().write_clipboard_text("echo hi"));
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    let mut host = QuietHost;
    let before = invalidations(&app);

    let _ = r.route_key(&mut app, &mut host, 0x56, MOD_CTRL | MOD_SHIFT, false, 1);

    assert_eq!(
        invalidations(&app),
        before,
        "a dropped paste paints nothing"
    );
}
