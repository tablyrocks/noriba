//! v0.5.1 sidebar collapse against a headless test `App` (both OSes): the
//! toggle and its interaction with a splitter drag, the « / » buttons and
//! rail cells clicked through the OS-neutral `InputRouter`, the rail's hit
//! map and grid width, and the Ctrl+Shift+B / Cmd+B chords per scheme.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use noriba_gallery::widgets::SidebarRail;
use noriba_gui::app::{App, CursorShape, InputHost, InputRouter, KeyRouted};
use noriba_gui::dispatch::WidgetAction;
use noriba_gui::shortcut::ShortcutScheme;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::modal::Modal;
use noriba_gui::widget_id::WidgetId;
use noriba_gui::window::{MB_LEFT, MOD_CMD, MOD_CTRL, MOD_SHIFT, MouseButton};
use noriba_pty::FakePty;

const VK_B: u32 = 0x42;

#[test]
fn toggle_flips_the_flag_and_keeps_the_width() {
    let mut app = App::new_test_app().expect("test app");
    app.state_mut().sidebar_width = 333.0;
    assert!(!app.state().sidebar_collapsed);
    app.toggle_sidebar();
    assert!(app.state().sidebar_collapsed);
    assert_eq!(app.state().sidebar_width, 333.0);
    app.toggle_sidebar();
    assert!(!app.state().sidebar_collapsed);
    assert_eq!(app.state().sidebar_width, 333.0);
}

#[test]
fn dispatching_toggle_sidebar_toggles() {
    let mut app = App::new_test_app().expect("test app");
    app.dispatch(WidgetAction::ToggleSidebar);
    assert!(app.state().sidebar_collapsed);
    app.dispatch(WidgetAction::ToggleSidebar);
    assert!(!app.state().sidebar_collapsed);
}

/// Review Focus #3: a toggle during a splitter drag ends the drag, so the
/// pointer can no longer resize the hidden sidebar.
#[test]
fn toggling_ends_a_splitter_drag() {
    let mut app = App::new_test_app().expect("test app");
    let width = app.state().sidebar_width;
    app.start_splitter_drag(300.0);
    assert!(app.is_splitter_dragging());
    app.toggle_sidebar();
    assert!(!app.is_splitter_dragging());
    app.drag_splitter_to(380.0);
    assert_eq!(app.state().sidebar_width, width);
}

/// Answers the router's OS queries with fixed values (same as
/// `tests/input_router.rs`'s host).
#[derive(Default)]
struct Host {
    cursors: Vec<CursorShape>,
}

impl InputHost for Host {
    fn set_cursor(&mut self, shape: CursorShape) {
        self.cursors.push(shape);
    }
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

struct Fixture {
    app: App,
    router: InputRouter,
    host: Host,
    tid: TerminalId,
    fake: Arc<Mutex<FakePty>>,
}

fn fixture(scheme: ShortcutScheme) -> Fixture {
    let mut app = App::new_test_app().expect("test app");
    let (tid, fake) = app.test_seed_fake_session();
    Fixture {
        app,
        router: InputRouter::with_scheme(scheme),
        host: Host::default(),
        tid,
        fake,
    }
}

impl Fixture {
    fn frame(&mut self) {
        self.router.render_frame(&mut self.app, &mut self.host);
    }
    fn collapsed(&self) -> bool {
        self.app.state().sidebar_collapsed
    }
    /// The widget's hit rect from the last frame, in physical pixels.
    fn rect(&self, id: &WidgetId) -> Option<(i32, i32, i32, i32)> {
        self.app.test_widget_rect_px(id)
    }
    fn center(&self, id: &WidgetId) -> (i32, i32) {
        let (l, t, r, b) = self
            .rect(id)
            .unwrap_or_else(|| panic!("{id:?} has a hit rect"));
        ((l + r) / 2, (t + b) / 2)
    }
    fn click(&mut self, x: i32, y: i32) {
        self.router
            .on_mouse_down(&mut self.app, &mut self.host, MouseButton::Left, x, y, 0);
        self.router
            .on_mouse_up(&mut self.app, &mut self.host, MouseButton::Left, x, y);
    }
    /// Lay out a frame, then click the centre of `id`.
    fn click_widget(&mut self, id: &WidgetId) {
        self.frame();
        let (x, y) = self.center(id);
        self.click(x, y);
    }
    fn outgoing(&self) -> Vec<u8> {
        self.fake.lock().unwrap().outgoing().to_vec()
    }
    fn key(&mut self, vk: u32, mods: u32) -> KeyRouted {
        self.router
            .route_key(&mut self.app, &mut self.host, vk, mods, false, 1)
    }
    fn splitter_x(&self, y: i32) -> Option<i32> {
        (0..800).find(|&x| self.app.hit_test_at(x as f32, y as f32) == Some(WidgetId::Splitter))
    }
}

#[test]
fn collapse_and_expand_buttons_swap_and_toggle() {
    let mut f = fixture(ShortcutScheme::Windows);
    f.frame();
    assert!(f.rect(&WidgetId::SidebarExpandButton).is_none());
    f.click_widget(&WidgetId::SidebarCollapseButton);
    assert!(f.collapsed());

    f.frame();
    assert!(f.rect(&WidgetId::SidebarCollapseButton).is_none());
    let (l, _, r, _) = f.rect(&WidgetId::Sidebar).expect("the rail card");
    let scale = f.app.present_scale();
    assert!(((r - l) as f32 - SidebarRail::WIDTH_PX * scale).abs() <= 1.0);

    f.click_widget(&WidgetId::SidebarExpandButton);
    assert!(!f.collapsed());
    f.frame();
    assert!(f.rect(&WidgetId::SidebarCollapseButton).is_some());
    assert!(f.rect(&WidgetId::SidebarExpandButton).is_none());
}

/// Spec §0 #3: a rail cell click does what the expanded row does.
#[test]
fn rail_cells_activate_projects_and_terminals_like_the_rows() {
    let mut f = fixture(ShortcutScheme::Windows);
    let (other_pid, other_tid, _other_fake) = f.app.test_add_project_with_fake_terminal();
    f.app.toggle_sidebar();

    f.click_widget(&WidgetId::SidebarProject(other_pid));
    assert_eq!(f.app.state().active_project, Some(other_pid));
    assert_eq!(
        f.app.state().projects[0].id,
        other_pid,
        "moved to the front"
    );
    assert_eq!(f.app.state().active_terminal, Some(other_tid));

    f.click_widget(&WidgetId::TerminalListItem(f.tid));
    assert_eq!(f.app.state().active_terminal, Some(f.tid));
    assert!(f.collapsed(), "a cell click does not expand the sidebar");

    f.frame();
    let (rl, _, rr, _) = f.rect(&WidgetId::Sidebar).expect("rail");
    for id in [
        WidgetId::SidebarProject(other_pid),
        WidgetId::TerminalListItem(other_tid),
        WidgetId::TerminalListItem(f.tid),
    ] {
        let (l, _, r, _) = f.rect(&id).unwrap_or_else(|| panic!("{id:?}"));
        assert!(l >= rl && r <= rr, "{id:?} sits inside the rail");
        let scale = f.app.present_scale();
        assert!(
            ((r - l) as f32 - SidebarRail::CELL_PX * scale).abs() <= 1.0,
            "{id:?} is a rail cell wide"
        );
    }
    let general_pid = f.app.state().projects[1].id;
    for pid in [other_pid, general_pid] {
        assert!(
            f.rect(&WidgetId::SidebarProjectChevron(pid)).is_none(),
            "the rail has no chevrons"
        );
    }
}

/// The app registers the rail's hits itself (`draw_sidebar_rail`), so the
/// gallery's `SidebarRail::hit_test` does not prove the app's shapes: a
/// terminal circle's bounding-box corner misses, a project square's does not.
#[test]
fn rail_terminal_circle_corners_are_not_hits_in_the_app() {
    let mut f = fixture(ShortcutScheme::Windows);
    let pid = f.app.state().active_project.expect("active project");
    f.app.toggle_sidebar();
    f.frame();
    let scale = f.app.present_scale();
    let inset = (2.0 * scale).ceil() as i32;

    let terminal = WidgetId::TerminalListItem(f.tid);
    let (l, t, r, b) = f.rect(&terminal).expect("terminal cell");
    let (cx, cy) = f.center(&terminal);
    assert_eq!(
        f.app.hit_test_at(cx as f32, cy as f32),
        Some(terminal.clone())
    );
    for (x, y) in [(l + inset, t + inset), (r - inset, b - inset)] {
        assert_ne!(
            f.app.hit_test_at(x as f32, y as f32),
            Some(terminal.clone()),
            "({x}, {y}) is outside the terminal circle"
        );
    }

    let project = WidgetId::SidebarProject(pid);
    let (l, t, _, _) = f.rect(&project).expect("project cell");
    assert_eq!(
        f.app.hit_test_at((l + inset) as f32, (t + inset) as f32),
        Some(project),
        "a project square's corner is a hit"
    );
}

#[test]
fn collapsed_sidebar_has_no_splitter_hit_or_resize_cursor() {
    let mut f = fixture(ShortcutScheme::Windows);
    f.frame();
    let y = 300;
    assert!(f.splitter_x(y).is_some(), "expanded: the splitter is there");

    f.app.toggle_sidebar();
    f.frame();
    assert_eq!(f.splitter_x(y), None);
    let (_, _, r, _) = f.rect(&WidgetId::Sidebar).expect("rail");
    // The 6px gap right of the rail.
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, r + 3, y, 0, 0);
    assert_ne!(f.host.cursors.last(), Some(&CursorShape::ResizeLeftRight));
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, r + 3, y, 0);
    assert!(!f.app.is_splitter_dragging());
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, r + 3, y);
}

/// Review Focus #4: the PTY follows the wider body, and back.
#[test]
fn collapsing_widens_the_terminal_grid_and_expanding_restores_it() {
    let mut f = fixture(ShortcutScheme::Windows);
    f.frame();
    let before = f.app.test_session_dims(f.tid);
    f.app.toggle_sidebar();
    f.frame();
    let collapsed = f.app.test_session_dims(f.tid);
    assert!(collapsed.0 > before.0, "{collapsed:?} vs {before:?}");
    assert_eq!(collapsed.1, before.1);
    f.app.toggle_sidebar();
    f.frame();
    assert_eq!(f.app.test_session_dims(f.tid), before);
    assert!(f.outgoing().is_empty(), "nothing is typed into the shell");
}

#[test]
fn a_splitter_drag_cannot_survive_a_toggle_sidebar_dispatch() {
    let mut f = fixture(ShortcutScheme::Windows);
    f.frame();
    let y = 300;
    let x = f.splitter_x(y).expect("splitter");
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, x, y, 0);
    assert!(f.app.is_splitter_dragging());
    f.app.dispatch(WidgetAction::ToggleSidebar);
    let width = f.app.state().sidebar_width;
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x + 60, y, MB_LEFT, 0);
    assert_eq!(f.app.state().sidebar_width, width);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, x + 60, y);
}

#[test]
fn ctrl_shift_b_toggles_and_a_modal_blocks_it() {
    let mut f = fixture(ShortcutScheme::Windows);
    assert_eq!(f.key(VK_B, MOD_CTRL | MOD_SHIFT), KeyRouted::Consumed);
    assert!(f.collapsed());
    assert_eq!(f.key(VK_B, MOD_CTRL | MOD_SHIFT), KeyRouted::Consumed);
    assert!(!f.collapsed());
    f.app.push_modal(Modal::new_project());
    f.key(VK_B, MOD_CTRL | MOD_SHIFT);
    assert!(!f.collapsed(), "the modal owns all input");
    assert!(f.outgoing().is_empty());
}

#[test]
fn cmd_b_toggles_on_the_mac_scheme_and_ctrl_shift_b_does_not() {
    let mut f = fixture(ShortcutScheme::Mac);
    assert_eq!(f.key(VK_B, MOD_CMD), KeyRouted::Consumed);
    assert!(f.collapsed());
    assert_eq!(f.key(VK_B, MOD_CTRL | MOD_SHIFT), KeyRouted::NotConsumed);
    assert!(f.collapsed(), "Ctrl+Shift+B is the PTY's on the Mac");
    assert!(f.outgoing().is_empty(), "the keydown itself sends nothing");
    f.app.push_modal(Modal::new_project());
    f.key(VK_B, MOD_CMD);
    assert!(f.collapsed(), "the modal owns Cmd+B too");
    assert!(f.outgoing().is_empty());
}

/// Review Focus #3 through the keyboard.
#[test]
fn ctrl_shift_b_during_a_splitter_drag_ends_the_drag() {
    let mut f = fixture(ShortcutScheme::Windows);
    f.frame();
    let y = 300;
    let x = f.splitter_x(y).expect("splitter");
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, x, y, 0);
    assert!(f.app.is_splitter_dragging());
    assert_eq!(f.key(VK_B, MOD_CTRL | MOD_SHIFT), KeyRouted::Consumed);
    assert!(f.collapsed());
    assert!(!f.app.is_splitter_dragging());
    let width = f.app.state().sidebar_width;
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x + 60, y, MB_LEFT, 0);
    assert_eq!(f.app.state().sidebar_width, width);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, x + 60, y);
}
