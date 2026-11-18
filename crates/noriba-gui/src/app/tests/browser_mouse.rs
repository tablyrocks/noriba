//! #169 Task 13: the router hands pointer input over the browser body to the
//! platform page through `InputHost::forward_browser_mouse` (never through
//! the viewer's path), and a press there asks for the page's keyboard focus.

use noriba_viewer::web::WebUrl;

use crate::app::input::router::{CursorShape, InputHost, InputRouter};
use crate::shortcut::ShortcutScheme;
use crate::viewer::mouse::{ViewerMouse, ViewerMouseKind};
use crate::widget_id::WidgetId;
use crate::window::MouseButton;

#[derive(Default)]
struct Rec {
    browser_shown: bool,
    viewer_sent: Vec<ViewerMouse>,
    browser_sent: Vec<ViewerMouse>,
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
        self.viewer_sent.push(ev);
    }
    fn forward_browser_mouse(&mut self, ev: ViewerMouse) {
        self.browser_sent.push(ev);
    }
    fn browser_page_shown(&self) -> bool {
        self.browser_shown
    }
}

fn centre((l, t, r, b): (i32, i32, i32, i32)) -> (i32, i32) {
    ((l + r) / 2, (t + b) / 2)
}

#[test]
fn a_press_on_the_browser_body_goes_to_the_browser_page_and_asks_for_focus() {
    let _guard = super::viewer_test_guard();
    let mut app = crate::app::App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .open_web(tid, WebUrl::parse("https://docs.example.org/").unwrap());
    app.resize(1600, 900);
    app.render().expect("render");
    // The platform declared the page visible (the focus rule needs it).
    let spec = app.browser_surface().expect("a surface");
    app.note_browser_declared_for_test(Some(&spec));
    let body = centre(
        app.test_widget_rect_px(&WidgetId::BrowserBody(tid))
            .expect("browser body drawn"),
    );
    let mut host = Rec {
        browser_shown: true,
        ..Rec::default()
    };
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    r.on_mouse_down(&mut app, &mut host, MouseButton::Left, body.0, body.1, 0);
    r.on_mouse_up(&mut app, &mut host, MouseButton::Left, body.0, body.1);
    let kinds: Vec<_> = host.browser_sent.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![
            ViewerMouseKind::Down(MouseButton::Left),
            ViewerMouseKind::Up(MouseButton::Left)
        ]
    );
    assert!(host.viewer_sent.is_empty(), "the viewer's path was used");
    assert!(
        app.test_browser_focused(),
        "a press on the page asks for focus"
    );
    // Without a shown page the press is the terminal's, not the page's.
    let mut host = Rec::default();
    r.on_mouse_down(&mut app, &mut host, MouseButton::Left, body.0, body.1, 0);
    assert!(host.browser_sent.is_empty());
}

/// #230: a horizontal wheel over the browser body goes to the browser page,
/// never through the viewer's path.
#[test]
fn the_horizontal_wheel_over_the_browser_goes_to_the_browser_page() {
    let _guard = super::viewer_test_guard();
    let mut app = crate::app::App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .open_web(tid, WebUrl::parse("https://docs.example.org/").unwrap());
    app.resize(1600, 900);
    app.render().expect("render");
    let spec = app.browser_surface().expect("a surface");
    app.note_browser_declared_for_test(Some(&spec));
    let body = centre(
        app.test_widget_rect_px(&WidgetId::BrowserBody(tid))
            .expect("browser body drawn"),
    );
    let mut host = Rec {
        browser_shown: true,
        ..Rec::default()
    };
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    r.on_hwheel(&mut app, &mut host, -120, body.0, body.1);
    let kinds: Vec<_> = host.browser_sent.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(kinds, vec![ViewerMouseKind::HWheel(-120)]);
    assert!(host.viewer_sent.is_empty(), "the viewer's path was used");
}
