//! v0.5.0 plan 2 Task 7: the router hands pointer input over the viewer
//! body to the platform page (Windows visual hosting) through `InputHost`.

use std::path::PathBuf;

use crate::app::App;
use crate::app::input::router::{CursorShape, InputHost, InputRouter};
use crate::shortcut::ShortcutScheme;
use crate::viewer::mouse::{ViewerMouse, ViewerMouseKind};
use crate::widget_id::WidgetId;
use crate::window::{MB_LEFT, MouseButton};

#[derive(Default)]
struct Rec {
    shown: bool,
    sent: Vec<ViewerMouse>,
    cursor: Option<CursorShape>,
}

impl InputHost for Rec {
    fn set_cursor(&mut self, shape: CursorShape) {
        self.cursor = Some(shape);
    }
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
    fn forward_viewer_mouse(&mut self, ev: ViewerMouse) {
        self.sent.push(ev);
    }
    fn viewer_page_shown(&self) -> bool {
        self.shown
    }
}

fn router() -> InputRouter {
    InputRouter::with_scheme(ShortcutScheme::Windows)
}

fn centre((l, t, r, b): (i32, i32, i32, i32)) -> (i32, i32) {
    ((l + r) / 2, (t + b) / 2)
}

/// An app with a viewer drawn, and a point (physical px) inside its body
/// and one inside the terminal body.
fn setup() -> (App, (i32, i32), (i32, i32)) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let (tid, _fake) = app.test_seed_fake_session();
    app.test_state_mut()
        .viewer
        .open(tid, PathBuf::from("/w/a.md"), true);
    app.render().unwrap();
    let body = centre(
        app.test_widget_rect_px(&WidgetId::ViewerBody(tid))
            .expect("viewer body drawn"),
    );
    let r = app.main_terminal_body_rect().expect("terminal body drawn");
    let s = app.present_scale();
    let term = (
        ((r.x + r.width / 2.0) * s) as i32,
        ((r.y + r.height / 2.0) * s) as i32,
    );
    (app, body, term)
}

#[test]
fn presses_moves_and_releases_over_the_body_go_to_the_page() {
    let _guard = super::viewer_test_guard();
    let (mut app, body, _) = setup();
    let mut host = Rec {
        shown: true,
        ..Rec::default()
    };
    let mut r = router();
    r.on_mouse_down(&mut app, &mut host, MouseButton::Left, body.0, body.1, 0);
    r.on_mouse_move(&mut app, &mut host, body.0 + 5, body.1, MB_LEFT, 0);
    r.on_mouse_up(&mut app, &mut host, MouseButton::Left, body.0 + 5, body.1);
    let kinds: Vec<_> = host.sent.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![
            ViewerMouseKind::Down(MouseButton::Left),
            ViewerMouseKind::Move,
            ViewerMouseKind::Up(MouseButton::Left),
        ]
    );
    assert_eq!(
        (host.sent[0].x, host.sent[0].y),
        body,
        "client physical pixels"
    );
    assert_eq!(host.cursor, Some(CursorShape::Page));
    assert!(
        app.test_viewer_focused(),
        "a press on the page focuses the viewer"
    );
}

#[test]
fn a_press_on_the_body_released_over_the_terminal_still_reaches_the_page() {
    let _guard = super::viewer_test_guard();
    let (mut app, body, term) = setup();
    let mut host = Rec {
        shown: true,
        ..Rec::default()
    };
    let mut r = router();
    r.on_mouse_down(&mut app, &mut host, MouseButton::Left, body.0, body.1, 0);
    r.on_mouse_move(&mut app, &mut host, term.0, term.1, MB_LEFT, 0);
    r.on_mouse_up(&mut app, &mut host, MouseButton::Left, term.0, term.1);
    let kinds: Vec<_> = host.sent.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![
            ViewerMouseKind::Down(MouseButton::Left),
            ViewerMouseKind::Move,
            ViewerMouseKind::Up(MouseButton::Left),
            // Released off the page: the hover ends with the release.
            ViewerMouseKind::Leave,
        ]
    );
    assert!(
        app.selected_text().is_none(),
        "the terminal did not start a selection"
    );
}

#[test]
fn a_terminal_selection_dragged_over_the_body_stays_a_selection() {
    let _guard = super::viewer_test_guard();
    let (mut app, body, term) = setup();
    let mut host = Rec {
        shown: true,
        ..Rec::default()
    };
    let mut r = router();
    r.on_mouse_down(&mut app, &mut host, MouseButton::Left, term.0, term.1, 0);
    r.on_mouse_move(&mut app, &mut host, body.0, body.1, MB_LEFT, 0);
    r.on_mouse_up(&mut app, &mut host, MouseButton::Left, body.0, body.1);
    assert!(host.sent.is_empty(), "{:?}", host.sent);
}

#[test]
fn the_second_quick_press_is_a_double_click_and_the_wheel_goes_to_the_page() {
    let _guard = super::viewer_test_guard();
    let (mut app, body, _) = setup();
    let mut host = Rec {
        shown: true,
        ..Rec::default()
    };
    let mut r = router();
    for _ in 0..2 {
        r.on_mouse_down(&mut app, &mut host, MouseButton::Left, body.0, body.1, 0);
        r.on_mouse_up(&mut app, &mut host, MouseButton::Left, body.0, body.1);
    }
    assert!(
        host.sent
            .iter()
            .any(|e| e.kind == ViewerMouseKind::DoubleClick(MouseButton::Left))
    );
    r.on_wheel(&mut app, &mut host, -120, body.0, body.1, 0);
    assert_eq!(host.sent.last().unwrap().kind, ViewerMouseKind::Wheel(-120));
}

#[test]
fn leaving_the_body_sends_one_leave_and_nothing_is_sent_while_the_page_is_hidden() {
    let _guard = super::viewer_test_guard();
    let (mut app, body, term) = setup();
    let mut host = Rec {
        shown: true,
        ..Rec::default()
    };
    let mut r = router();
    r.on_mouse_move(&mut app, &mut host, body.0, body.1, 0, 0);
    r.on_mouse_move(&mut app, &mut host, term.0, term.1, 0, 0);
    r.on_mouse_move(&mut app, &mut host, term.0 + 1, term.1, 0, 0);
    let leaves = host
        .sent
        .iter()
        .filter(|e| e.kind == ViewerMouseKind::Leave)
        .count();
    assert_eq!(leaves, 1);
    let mut hidden = Rec::default();
    r.on_mouse_down(&mut app, &mut hidden, MouseButton::Left, body.0, body.1, 0);
    r.on_wheel(&mut app, &mut hidden, -120, body.0, body.1, 0);
    assert!(hidden.sent.is_empty());
}

#[test]
fn leaving_the_window_from_the_body_sends_a_leave() {
    let _guard = super::viewer_test_guard();
    let (mut app, body, _) = setup();
    let mut host = Rec {
        shown: true,
        ..Rec::default()
    };
    let mut r = router();
    r.on_mouse_move(&mut app, &mut host, body.0, body.1, 0, 0);
    r.on_mouse_leave(&mut app, &mut host);
    r.on_mouse_leave(&mut app, &mut host);
    let leaves = host
        .sent
        .iter()
        .filter(|e| e.kind == ViewerMouseKind::Leave)
        .count();
    assert_eq!(leaves, 1);
}

#[test]
fn a_leave_during_a_page_press_is_held_until_the_release() {
    let _guard = super::viewer_test_guard();
    // Win32 posts WM_MOUSELEAVE when SetCapture runs with TME_LEAVE armed,
    // so a leave can arrive between the page's Down and its drag moves.
    let (mut app, body, _) = setup();
    let mut host = Rec {
        shown: true,
        ..Rec::default()
    };
    let mut r = router();
    r.on_mouse_move(&mut app, &mut host, body.0, body.1, 0, 0);
    r.on_mouse_down(&mut app, &mut host, MouseButton::Left, body.0, body.1, 0);
    r.on_mouse_leave(&mut app, &mut host);
    r.on_mouse_move(&mut app, &mut host, body.0 + 5, body.1, MB_LEFT, 0);
    r.on_mouse_up(&mut app, &mut host, MouseButton::Left, body.0 + 5, body.1);
    let kinds: Vec<_> = host.sent.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![
            ViewerMouseKind::Move,
            ViewerMouseKind::Down(MouseButton::Left),
            ViewerMouseKind::Move,
            ViewerMouseKind::Up(MouseButton::Left),
        ]
    );
    host.sent.clear();
    r.on_mouse_leave(&mut app, &mut host);
    r.on_mouse_leave(&mut app, &mut host);
    let kinds: Vec<_> = host.sent.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(kinds, vec![ViewerMouseKind::Leave]);
}

#[test]
fn a_page_press_released_outside_after_a_held_leave_ends_the_hover() {
    let _guard = super::viewer_test_guard();
    let (mut app, body, _) = setup();
    let mut host = Rec {
        shown: true,
        ..Rec::default()
    };
    let mut r = router();
    r.on_mouse_down(&mut app, &mut host, MouseButton::Left, body.0, body.1, 0);
    r.on_mouse_move(&mut app, &mut host, body.0 + 5, body.1, MB_LEFT, 0);
    r.on_mouse_leave(&mut app, &mut host);
    // Captured release outside the client area: the release itself ends the
    // page hover (Leave after Up), not the WM_MOUSELEAVE that follows it.
    r.on_mouse_up(&mut app, &mut host, MouseButton::Left, -50, -50);
    let kinds: Vec<_> = host.sent.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![
            ViewerMouseKind::Down(MouseButton::Left),
            ViewerMouseKind::Move,
            ViewerMouseKind::Up(MouseButton::Left),
            ViewerMouseKind::Leave,
        ]
    );
}

#[test]
fn a_page_press_whose_release_was_lost_stops_owning_the_moves() {
    let _guard = super::viewer_test_guard();
    let (mut app, body, term) = setup();
    let mut host = Rec {
        shown: true,
        ..Rec::default()
    };
    let mut r = router();
    r.on_mouse_down(&mut app, &mut host, MouseButton::Left, body.0, body.1, 0);
    // Capture lost (Alt+Tab): the release never arrives, and the next move
    // reports no button held.
    r.on_mouse_move(&mut app, &mut host, term.0, term.1, 0, 0);
    let kinds: Vec<_> = host.sent.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(kinds, vec![ViewerMouseKind::Down(MouseButton::Left)]);
    assert_eq!(host.cursor, Some(CursorShape::Arrow), "terminal path");
    // The page's claim is gone: a stray release does not reach the page.
    r.on_mouse_up(&mut app, &mut host, MouseButton::Left, term.0, term.1);
    assert_eq!(host.sent.len(), 1, "{:?}", host.sent);
}

/// #230: a horizontal wheel over the body goes to the page; over the
/// terminal, or with the page hidden, it is dropped.
#[test]
fn the_horizontal_wheel_goes_to_the_page_and_nothing_else() {
    let _guard = super::viewer_test_guard();
    let (mut app, body, term) = setup();
    let mut host = Rec {
        shown: true,
        ..Rec::default()
    };
    let mut r = router();
    r.on_hwheel(&mut app, &mut host, 120, body.0, body.1);
    r.on_hwheel(&mut app, &mut host, -30, body.0, body.1);
    let kinds: Vec<_> = host.sent.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![ViewerMouseKind::HWheel(120), ViewerMouseKind::HWheel(-30)]
    );
    host.sent.clear();
    r.on_hwheel(&mut app, &mut host, 120, term.0, term.1);
    assert!(
        host.sent.is_empty(),
        "the terminal has no horizontal scroll"
    );
    let mut hidden = Rec::default();
    r.on_hwheel(&mut app, &mut hidden, 120, body.0, body.1);
    assert!(hidden.sent.is_empty());
}
