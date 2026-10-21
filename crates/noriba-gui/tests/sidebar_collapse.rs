//! v0.5.1 sidebar collapse against a headless test `App` (both OSes): the
//! toggle and its interaction with a splitter drag, the « / » buttons and
//! rail cells clicked through the OS-neutral `InputRouter`, the rail's hit
//! map and grid width, and the Ctrl+Shift+B / Cmd+B chords per scheme.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use noriba_gallery::widgets::ProjectRail;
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
    assert!(((r - l) as f32 - ProjectRail::WIDTH_PX * scale).abs() <= 1.0);

    f.click_widget(&WidgetId::SidebarExpandButton);
    assert!(!f.collapsed());
    f.frame();
    assert!(f.rect(&WidgetId::SidebarCollapseButton).is_some());
    assert!(f.rect(&WidgetId::SidebarExpandButton).is_none());
}

/// A rail tile click activates the project and its last-seen terminal; the
/// project order stays fixed and the sidebar stays collapsed.
#[test]
fn rail_tiles_activate_the_project_and_its_last_seen_terminal_and_keep_the_order() {
    let mut f = fixture(ShortcutScheme::Windows);
    let general = f.app.state().projects[0].id;
    let (other_pid, other_tid, _other_fake) = f.app.test_add_project_with_fake_terminal();
    // Give the other project a second terminal and make it the last seen
    // one, so the click below can tell last-seen from first.
    f.app.state_mut().set_active_project(other_pid);
    let (other_second, _second_fake) = f.app.test_seed_fake_session_inactive();
    f.app.state_mut().set_active_terminal(other_second);
    f.app.state_mut().set_active_terminal(f.tid);
    assert_eq!(f.app.state().active_project, Some(general));
    f.app.toggle_sidebar();

    f.click_widget(&WidgetId::SidebarProject(other_pid));
    assert_eq!(f.app.state().active_project, Some(other_pid));
    assert_eq!(
        f.app.state().active_terminal,
        Some(other_second),
        "the last-seen terminal, not the first"
    );
    assert_eq!(f.app.state().projects[0].id, general, "the order is fixed");
    assert_eq!(f.app.state().project_mru[0], other_pid, "MRU front");
    assert!(f.collapsed(), "a tile click does not expand the sidebar");

    f.frame();
    let (rl, _, rr, _) = f.rect(&WidgetId::Sidebar).expect("rail");
    let scale = f.app.present_scale();
    for pid in [general, other_pid] {
        let id = WidgetId::SidebarProject(pid);
        let (l, _, r, _) = f.rect(&id).unwrap_or_else(|| panic!("{id:?}"));
        assert!(l >= rl && r <= rr, "{id:?} sits inside the rail");
        assert!(
            ((r - l) as f32 - ProjectRail::CELL_PX * scale).abs() <= 1.0,
            "{id:?} is a tile wide"
        );
    }
    assert!(
        f.rect(&WidgetId::TerminalListItem(f.tid)).is_none()
            && f.rect(&WidgetId::TerminalListItem(other_tid)).is_none()
            && f.rect(&WidgetId::TerminalListItem(other_second)).is_none(),
        "the rail has no terminal cells"
    );
}

/// The collapse / expand toggle sits at the bottom of the card in both states.
#[test]
fn the_toggle_button_sits_at_the_bottom_of_the_rail_in_both_states() {
    let mut f = fixture(ShortcutScheme::Windows);
    let scale = f.app.present_scale();
    let check = |f: &Fixture, shown: &WidgetId, hidden: &WidgetId| {
        let (_, _, _, card_b) = f.rect(&WidgetId::Sidebar).expect("card");
        let (_, _, _, btn_b) = f.rect(shown).unwrap_or_else(|| panic!("{shown:?}"));
        assert!(
            btn_b <= card_b && (card_b - btn_b) as f32 <= 8.0 * scale + 1.0,
            "{shown:?} bottom {btn_b} vs card bottom {card_b}"
        );
        assert!(f.rect(hidden).is_none(), "{hidden:?} has no rect");
    };
    f.frame();
    check(
        &f,
        &WidgetId::SidebarCollapseButton,
        &WidgetId::SidebarExpandButton,
    );
    f.app.toggle_sidebar();
    f.frame();
    check(
        &f,
        &WidgetId::SidebarExpandButton,
        &WidgetId::SidebarCollapseButton,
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
