//! #139: hiding a project's preview carousel gives its height to the main
//! terminal and the viewer, and a changed row set brings the carousel back.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use noriba_gui::app::{App, CursorShape, InputHost, InputRouter, KeyRouted};
use noriba_gui::dispatch::WidgetAction;
use noriba_gui::shortcut::ShortcutScheme;
use noriba_gui::state::ids::{ProjectId, TerminalId};
use noriba_gui::state::modal::Modal;
use noriba_gui::state::persist::snapshot;
use noriba_gui::state::project::{TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::ShellChoice;
use noriba_gui::widget_id::WidgetId;
use noriba_gui::window::{MOD_CMD, MOD_CTRL, MOD_SHIFT, MouseButton};
use noriba_pty::FakePty;

/// Answers the router's OS queries with fixed values.
#[derive(Default)]
struct Host;

impl InputHost for Host {
    fn set_cursor(&mut self, _shape: CursorShape) {}
    fn double_click_interval(&self) -> Duration {
        Duration::from_secs(10)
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

const VK_P: u32 = 0x50;

struct Fixture {
    app: App,
    router: InputRouter,
    host: Host,
    tid: TerminalId,
    fake: Arc<Mutex<FakePty>>,
}

/// An app whose active project holds `n` fake terminals (the first seeded one is active).
fn fixture(n: usize) -> Fixture {
    fixture_with(n, ShortcutScheme::Windows)
}

fn fixture_with(n: usize, scheme: ShortcutScheme) -> Fixture {
    let mut app = App::new_test_app().expect("test app");
    let (tid, fake) = app.test_seed_fake_session();
    for _ in 1..n {
        app.test_seed_fake_session_inactive();
    }
    Fixture {
        app,
        router: InputRouter::with_scheme(scheme),
        host: Host,
        tid,
        fake,
    }
}

impl Fixture {
    fn frame(&mut self) {
        self.router.render_frame(&mut self.app, &mut self.host);
    }
    fn carousel(&self) -> Option<(i32, i32, i32, i32)> {
        self.app.test_widget_rect_px(&WidgetId::PreviewCarousel)
    }
    fn rect(&self, id: &WidgetId) -> Option<(i32, i32, i32, i32)> {
        self.app.test_widget_rect_px(id)
    }
    /// Lay out a frame, then click the centre of `id`.
    fn click_widget(&mut self, id: &WidgetId) {
        self.frame();
        let (l, t, r, b) = self
            .rect(id)
            .unwrap_or_else(|| panic!("{id:?} has a hit rect"));
        let (x, y) = ((l + r) / 2, (t + b) / 2);
        self.router
            .on_mouse_down(&mut self.app, &mut self.host, MouseButton::Left, x, y, 0);
        self.router
            .on_mouse_up(&mut self.app, &mut self.host, MouseButton::Left, x, y);
    }
    fn dims(&self) -> (u16, u16) {
        self.app.test_session_dims(self.tid)
    }
    fn pid(&self) -> ProjectId {
        self.app.state().active_project.expect("project")
    }
    fn key(&mut self, vk: u32, mods: u32) -> KeyRouted {
        self.router
            .route_key(&mut self.app, &mut self.host, vk, mods, false, 1)
    }
    fn hidden(&self) -> bool {
        let pid = self.pid();
        self.app
            .state()
            .projects
            .iter()
            .find(|p| p.id == pid)
            .unwrap()
            .previews_hidden
            .is_some()
    }
    fn hidden_saved(&self) -> bool {
        snapshot(self.app.state())
            .projects
            .iter()
            .any(|p| p.previews_hidden)
    }
}

#[test]
fn toggling_hides_the_carousel_and_grows_the_terminal() {
    let mut f = fixture(2);
    f.frame();
    assert!(f.carousel().is_some());
    let before = f.dims();
    f.app.toggle_previews();
    f.frame();
    assert!(f.carousel().is_none());
    let hidden = f.dims();
    assert!(hidden.1 > before.1, "{hidden:?} vs {before:?}");
    assert_eq!(hidden.0, before.0);
    f.app.toggle_previews();
    f.frame();
    assert!(f.carousel().is_some());
    assert_eq!(f.dims(), before);
    assert!(f.fake.lock().unwrap().outgoing().is_empty());
}

#[test]
fn the_viewer_card_grows_with_the_terminal() {
    let mut f = fixture(2);
    let tid = f.tid;
    f.app.state_mut().viewer.open(tid, "/w/a.md".into(), true);
    f.frame();
    let body = WidgetId::ViewerBody(tid);
    let (_, t0, _, b0) = f.app.test_widget_rect_px(&body).expect("viewer body");
    f.app.toggle_previews();
    f.frame();
    let (_, t1, _, b1) = f.app.test_widget_rect_px(&body).expect("viewer body");
    let grown = (b1 - t1) - (b0 - t0);
    let expected = (140.0 * f.app.present_scale()) as i32;
    assert!((grown - expected).abs() <= 1, "{grown} vs {expected}");
}

#[test]
fn one_terminal_never_shows_the_carousel() {
    let mut f = fixture(1);
    f.frame();
    assert!(f.carousel().is_none());
    f.app.toggle_previews();
    let pid = f.pid();
    assert!(
        f.app
            .state()
            .projects
            .iter()
            .find(|p| p.id == pid)
            .unwrap()
            .previews_hidden
            .is_none()
    );
}

#[test]
fn adding_a_terminal_brings_the_carousel_back() {
    let mut f = fixture(2);
    f.app.toggle_previews();
    f.frame();
    assert!(f.carousel().is_none());
    f.app.test_seed_fake_session_inactive();
    f.frame();
    assert!(f.carousel().is_some());
}

#[test]
fn swapping_a_terminal_resets_the_hide() {
    let mut f = fixture(3);
    f.app.toggle_previews();
    f.frame();
    assert!(f.carousel().is_none());
    let rows = f.app.state().terminal_rows(f.pid());
    let victim = *rows.iter().find(|t| **t != f.tid).unwrap();
    f.app.test_close_terminal(victim);
    f.app.test_seed_fake_session_inactive();
    f.frame();
    assert!(f.carousel().is_some());
}

#[test]
fn switching_the_active_terminal_keeps_the_hide() {
    let mut f = fixture(2);
    f.app.toggle_previews();
    f.frame();
    let rows = f.app.state().terminal_rows(f.pid());
    let other = *rows.iter().find(|t| **t != f.tid).unwrap();
    f.app.set_active_terminal(other);
    f.frame();
    assert!(f.carousel().is_none());
}

#[test]
fn a_change_in_a_background_project_resets_on_return() {
    let mut f = fixture(2);
    let a = f.pid();
    f.app.toggle_previews();
    f.frame();
    let (b, _, _) = f.app.test_add_project_with_fake_terminal();
    f.app.state_mut().set_active_project(b);
    f.app.test_seed_fake_session_inactive();
    f.frame();
    assert!(f.carousel().is_some(), "project B shows its own carousel");
    f.app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == a)
        .unwrap()
        .terminals
        .push(TerminalSpec {
            home: None,
            id: TerminalId::new(),
            shell: ShellChoice::platform_default(),
            name: "late".into(),
            cwd: None,
            status: TerminalStatus::Alive,
            messaging: None,
        });
    f.app.state_mut().set_active_project(a);
    f.frame();
    assert!(f.carousel().is_some());
}

#[test]
fn carousel_scroll_survives_a_hidden_stretch() {
    let mut f = fixture(5);
    f.frame();
    f.app.state_mut().carousel_next(5);
    f.app.toggle_previews();
    f.frame();
    let tid = f.tid;
    f.app.state_mut().ensure_preview_visible(tid);
    f.app.state_mut().carousel_next(5);
    f.app.toggle_previews();
    f.frame();
    f.frame();
    assert!(f.carousel().is_some());
    assert!(f.app.state().preview_scroll_offset < 5);
}

#[test]
fn a_toggle_on_a_visibly_shown_stale_hide_hides() {
    let mut f = fixture(2);
    f.app.toggle_previews();
    f.app.test_seed_fake_session_inactive();
    // No frame in between: the stale hide still sits in the state.
    f.app.toggle_previews();
    f.frame();
    assert!(f.carousel().is_none());
}

#[test]
fn the_hide_is_saved_and_a_reset_is_saved_too() {
    let mut f = fixture(2);
    assert!(!f.hidden_saved());
    f.app.toggle_previews();
    assert!(f.hidden_saved());
    f.app.test_seed_fake_session_inactive();
    f.frame();
    assert!(!f.hidden_saved());
}

#[test]
fn clicking_the_button_hides_and_shows() {
    let mut f = fixture(2);
    f.frame();
    assert!(f.carousel().is_some());
    f.click_widget(&WidgetId::MainTerminalPreviews);
    f.frame();
    assert!(f.carousel().is_none());
    // The same button, now the Show arrow, is still in the header.
    f.click_widget(&WidgetId::MainTerminalPreviews);
    f.frame();
    assert!(f.carousel().is_some());
}

#[test]
fn one_terminal_has_no_previews_button() {
    let mut f = fixture(1);
    f.frame();
    assert!(f.rect(&WidgetId::MainTerminalPreviews).is_none());
}

#[test]
fn the_button_is_left_of_close_and_inside_the_header() {
    let mut f = fixture(2);
    f.frame();
    let (_, pt, pr, pb) = f.rect(&WidgetId::MainTerminalPreviews).expect("previews");
    let (cl, ct, _, cb) = f.rect(&WidgetId::MainTerminalClose).expect("close");
    assert!(pr < cl, "{pr} vs {cl}");
    assert!(((pt + pb) - (ct + cb)).abs() <= 2, "centres differ");
}

#[test]
fn dispatching_toggle_previews_toggles() {
    let mut f = fixture(2);
    f.frame();
    f.app.dispatch(WidgetAction::TogglePreviews);
    f.frame();
    assert!(f.carousel().is_none());
    f.app.dispatch(WidgetAction::TogglePreviews);
    f.frame();
    assert!(f.carousel().is_some());
}

#[test]
fn ctrl_shift_p_toggles_and_a_modal_blocks_it() {
    let mut f = fixture(2);
    assert_eq!(f.key(VK_P, MOD_CTRL | MOD_SHIFT), KeyRouted::Consumed);
    assert!(f.hidden());
    assert_eq!(f.key(VK_P, MOD_CTRL | MOD_SHIFT), KeyRouted::Consumed);
    assert!(!f.hidden());
    f.app.push_modal(Modal::new_project());
    f.key(VK_P, MOD_CTRL | MOD_SHIFT);
    assert!(!f.hidden(), "the modal owns all input");
    assert!(f.fake.lock().unwrap().outgoing().is_empty());
}

#[test]
fn cmd_p_toggles_on_the_mac_scheme_and_ctrl_shift_p_does_not() {
    let mut f = fixture_with(2, ShortcutScheme::Mac);
    assert_eq!(f.key(VK_P, MOD_CMD), KeyRouted::Consumed);
    assert!(f.hidden());
    assert_eq!(f.key(VK_P, MOD_CTRL | MOD_SHIFT), KeyRouted::NotConsumed);
    assert!(f.hidden(), "Ctrl+Shift+P is the PTY's on the Mac");
    assert!(f.fake.lock().unwrap().outgoing().is_empty());
    f.app.push_modal(Modal::new_project());
    f.key(VK_P, MOD_CMD);
    assert!(f.hidden(), "the modal owns Cmd+P too");
}

#[test]
fn ctrl_shift_p_is_a_no_op_with_one_row_and_types_nothing() {
    let mut f = fixture(1);
    assert_eq!(f.key(VK_P, MOD_CTRL | MOD_SHIFT), KeyRouted::Consumed);
    assert!(!f.hidden());
    assert!(f.fake.lock().unwrap().outgoing().is_empty());
    f.router.on_char(&mut f.app, 0x10, 1);
    assert!(f.fake.lock().unwrap().outgoing().is_empty());
}
