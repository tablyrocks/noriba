//! `InputRouter` contract tests (spec §2.7). The router is the
//! OS-neutral half of the former Windows `Runner`, so these
//! pin the Windows semantics it was moved from — key routing order, click
//! counting, `pressed_route` pinning, swallow-next-char, project cycling,
//! splitter drag, sync watchdog — and run on both Windows and macOS
//! against a headless test `App` with a `FakePty`-backed session.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use noriba_config::settings::ClipboardSettings;
use noriba_gui::app::{App, CursorShape, InputHost, InputRouter, KeyRouted};
use noriba_gui::shortcut::ShortcutScheme;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::modal::{Modal, ModalAnimation};
use noriba_gui::widget_id::WidgetId;
use noriba_gui::window::{MB_LEFT, MB_RIGHT, MOD_ALT, MOD_CMD, MOD_CTRL, MOD_SHIFT, MouseButton};
use noriba_pty::FakePty;

const VK_BACK: u32 = 0x08;
const VK_RETURN: u32 = 0x0D;
const VK_LEFT: u32 = 0x25;
const VK_F4: u32 = 0x73;
const VK_F10: u32 = 0x79;
const VK_CONTROL: u32 = 0x11;
const VK_ESCAPE: u32 = 0x1B;
const VK_PRIOR: u32 = 0x21;
const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;
const VK_A: u32 = 0x41;
const VK_B: u32 = 0x42;
const VK_2: u32 = 0x32;
const VK_T: u32 = 0x54;
const VK_V: u32 = 0x56;
const VK_HOME: u32 = 0x24;
const VK_C: u32 = 0x43;
const VK_N: u32 = 0x4E;
const VK_Q: u32 = 0x51;
const VK_LWIN: u32 = 0x5B;

/// Records what the router asked of the OS and answers its queries with
/// fixed values, so click counting and the watchdog are deterministic.
struct FakeInputHost {
    cursors: Vec<CursorShape>,
    armed: u32,
    cancelled: u32,
    interval: Duration,
    slop: (i32, i32),
    mods: u32,
}

impl Default for FakeInputHost {
    fn default() -> Self {
        Self {
            cursors: Vec::new(),
            armed: 0,
            cancelled: 0,
            interval: Duration::from_secs(10),
            slop: (4, 4),
            mods: 0,
        }
    }
}

impl InputHost for FakeInputHost {
    fn set_cursor(&mut self, shape: CursorShape) {
        self.cursors.push(shape);
    }
    fn double_click_interval(&self) -> Duration {
        self.interval
    }
    fn double_click_slop(&self) -> (i32, i32) {
        self.slop
    }
    fn live_modifiers(&self) -> u32 {
        self.mods
    }
    fn arm_sync_watchdog(&mut self) {
        self.armed += 1;
    }
    fn cancel_sync_watchdog(&mut self) {
        self.cancelled += 1;
    }
}

struct Fixture {
    app: App,
    router: InputRouter,
    host: FakeInputHost,
    fake: Arc<Mutex<FakePty>>,
    _tid: TerminalId,
}

fn fixture() -> Fixture {
    let mut app = App::new_test_app().expect("test app");
    let (tid, fake) = app.test_seed_fake_session();
    Fixture {
        app,
        router: InputRouter::with_scheme(ShortcutScheme::Windows),
        host: FakeInputHost::default(),
        fake,
        _tid: tid,
    }
}

impl Fixture {
    fn outgoing(&self) -> Vec<u8> {
        self.fake.lock().unwrap().outgoing().to_vec()
    }
    fn feed(&mut self, bytes: &[u8]) {
        self.fake.lock().unwrap().push_incoming(bytes);
        self.app.test_pump_all_sessions();
    }
    fn key(&mut self, vk: u32, mods: u32) -> KeyRouted {
        self.router
            .route_key(&mut self.app, &mut self.host, vk, mods, false, 1)
    }
    fn syskey(&mut self, vk: u32, mods: u32) -> KeyRouted {
        self.router
            .route_key(&mut self.app, &mut self.host, vk, mods, true, 1)
    }
    fn top_modal_kind(&self) -> Option<&'static str> {
        self.app.modal_stack().last().map(|m| m.form.kind_name())
    }
    /// Lay out a frame and return the physical pixel of grid cell
    /// `(col, row)` in the main terminal body.
    fn cell(&mut self, col: u16, row: u16) -> (i32, i32) {
        self.router.render_frame(&mut self.app, &mut self.host);
        self.app
            .test_cell_center_px(col, row)
            .expect("main terminal laid out")
    }
    fn right_click(&mut self, x: i32, y: i32, mods: u32) {
        self.router.on_mouse_down(
            &mut self.app,
            &mut self.host,
            MouseButton::Right,
            x,
            y,
            mods,
        );
        self.router
            .on_mouse_up(&mut self.app, &mut self.host, MouseButton::Right, x, y);
    }
}

#[test]
fn scalar_without_modal_reaches_pty() {
    let mut f = fixture();
    f.router.on_scalar(&mut f.app, 'a');
    assert_eq!(f.outgoing(), b"a");
}

#[test]
fn modal_consumes_scalar_and_escape_without_pty_bytes() {
    let mut f = fixture();
    f.app.push_modal(Modal::new_project());
    f.router.on_scalar(&mut f.app, 'a');
    let typed = f.app.modal_stack()[0]
        .text_field()
        .map(|tf| tf.text.clone());
    assert_eq!(typed.as_deref(), Some("a"));
    assert_eq!(f.key(VK_ESCAPE, 0), KeyRouted::Consumed);
    assert!(f.outgoing().is_empty(), "modal must trap all input");
}

#[test]
fn modal_letter_keydown_is_not_consumed_but_enter_and_escape_are() {
    let mut f = fixture();
    f.app.push_modal(Modal::new_project());
    // Letters arrive with `ch = None` on keydown → `ModalKeyAction::Ignore`
    // → the caller must still run its character path (macOS
    // `interpretKeyEvents:`).
    assert_eq!(f.key(VK_A, 0), KeyRouted::NotConsumed);
    assert_eq!(f.key(VK_RETURN, 0), KeyRouted::Consumed);

    let mut f = fixture();
    f.app.push_modal(Modal::new_project());
    assert_eq!(f.key(VK_ESCAPE, 0), KeyRouted::Consumed);
    assert!(f.outgoing().is_empty());
}

#[test]
fn unmapped_key_without_modal_is_not_consumed() {
    let mut f = fixture();
    assert_eq!(f.key(VK_A, 0), KeyRouted::NotConsumed);
    assert!(f.outgoing().is_empty());
    assert_eq!(f.key(VK_RETURN, 0), KeyRouted::Consumed);
    assert_eq!(f.outgoing(), b"\r");
}

#[cfg(target_os = "windows")]
#[test]
fn ctrl_shift_t_opens_shell_picker() {
    let mut f = fixture();
    assert_eq!(f.key(VK_T, MOD_CTRL | MOD_SHIFT), KeyRouted::Consumed);
    assert_eq!(f.top_modal_kind(), Some("ShellPicker"));
    assert!(f.outgoing().is_empty());
}

#[test]
fn alt_syskeys_without_a_character_reach_pty_with_the_meta_prefix() {
    // Keys TranslateMessage turns into no printable WM_SYSCHAR are encoded
    // from WM_SYSKEYDOWN (readline backward-kill-word, word motion, ...).
    for (vk, mods, expected) in [
        (VK_BACK, MOD_ALT, b"\x1b\x7f".as_slice()),
        (VK_RETURN, MOD_ALT, b"\x1b\r"),
        (VK_LEFT, MOD_ALT, b"\x1b[1;3D"),
        (VK_HOME, MOD_ALT, b"\x1b[1;3H"),
        // F10 arrives as WM_SYSKEYDOWN even without Alt (htop / mc quit).
        (VK_F10, 0, b"\x1b[21~"),
    ] {
        let mut f = fixture();
        assert_eq!(f.syskey(vk, mods), KeyRouted::Consumed, "vk {vk:#x}");
        assert_eq!(f.outgoing(), expected, "vk {vk:#x}");
    }
}

#[test]
fn alt_f4_and_letter_syskeys_send_nothing_from_the_keydown() {
    let mut f = fixture();
    // Alt+F4 stays the window's close chord.
    assert_eq!(f.syskey(VK_F4, MOD_ALT), KeyRouted::Consumed);
    // A letter is sent from its WM_SYSCHAR, not from the keydown.
    assert_eq!(f.syskey(VK_A, MOD_ALT), KeyRouted::Consumed);
    assert!(f.outgoing().is_empty());
}

#[test]
fn sys_char_reaches_pty_with_the_meta_prefix_and_drops_control_chars() {
    let mut f = fixture();
    f.router.on_sys_char(&mut f.app, u16::from(b'b'), 1);
    f.router.on_sys_char(&mut f.app, u16::from(b'.'), 1);
    f.router.on_sys_char(&mut f.app, u16::from(b'B'), 1);
    // Alt+Backspace / Alt+Enter also produce WM_SYSCHAR 0x08 / 0x0D; their
    // keydown already sent them.
    f.router.on_sys_char(&mut f.app, 0x08, 1);
    f.router.on_sys_char(&mut f.app, 0x0d, 1);
    assert_eq!(f.outgoing(), b"\x1bb\x1b.\x1bB");
}

#[test]
fn modal_drops_alt_syskeys_and_sys_chars() {
    let mut f = fixture();
    f.app.push_modal(Modal::new_project());
    assert_eq!(f.syskey(VK_BACK, MOD_ALT), KeyRouted::Consumed);
    f.router.on_sys_char(&mut f.app, u16::from(b'b'), 1);
    assert!(f.outgoing().is_empty());
    let typed = f.app.modal_stack()[0]
        .text_field()
        .map(|tf| tf.text.clone());
    assert_eq!(typed.as_deref(), Some(""));
}

#[test]
fn paste_shortcut_swallows_following_control_char() {
    let mut f = fixture();
    f.key(VK_V, MOD_CTRL | MOD_SHIFT);
    assert!(f.router.test_char_expectation_pending());
    // Whatever the real clipboard held (Windows) was pasted above; only
    // the WM_CHAR that TranslateMessage generates must be dropped.
    let before = f.outgoing().len();
    f.router.on_char(&mut f.app, 0x16, 1);
    assert_eq!(f.outgoing().len(), before, "SYN must not reach the PTY");
    assert!(!f.router.test_char_expectation_pending());
    // The flag is one-shot.
    f.router.on_char(&mut f.app, u16::from(b'x'), 1);
    assert_eq!(f.outgoing().last(), Some(&b'x'));
}

#[test]
fn a_letter_shortcut_drops_only_its_own_control_char() {
    let mut f = fixture();
    // Ctrl+Shift+B (ToggleSidebar) expects its WM_CHAR, 0x02.
    assert_eq!(f.key(VK_B, MOD_CTRL | MOD_SHIFT), KeyRouted::Consumed);
    assert!(f.app.state().sidebar_collapsed);
    assert!(f.router.test_char_expectation_pending());
    // A layout that produced no WM_CHAR: the next real character is not
    // dropped, and the expectation is gone.
    f.router.on_char(&mut f.app, u16::from(b'x'), 1);
    assert_eq!(f.outgoing(), b"x");
    assert!(!f.router.test_char_expectation_pending());
    // A later 0x02 (a real Ctrl+B) reaches the shell.
    f.router.on_char(&mut f.app, 0x02, 1);
    assert_eq!(f.outgoing(), b"x");
}

#[test]
fn ctrl_shift_p_drops_only_its_own_control_char() {
    let mut f = fixture();
    // Ctrl+Shift+P (TogglePreviews) expects its WM_CHAR, 0x10.
    assert_eq!(f.key(0x50, MOD_CTRL | MOD_SHIFT), KeyRouted::Consumed);
    assert!(f.router.test_char_expectation_pending());
    f.router.on_char(&mut f.app, u16::from(b'x'), 1);
    assert_eq!(f.outgoing(), b"x");
    assert!(!f.router.test_char_expectation_pending());
    // A later 0x10 (a real Ctrl+P) reaches the shell.
    f.router.on_char(&mut f.app, 0x10, 1);
    assert_eq!(f.outgoing(), b"x");
}

#[test]
fn an_unmet_expectation_is_cleared_by_the_next_keydown() {
    let mut f = fixture();
    f.key(VK_B, MOD_CTRL | MOD_SHIFT);
    assert!(f.router.test_char_expectation_pending());
    // Plain keydown that is routed (and produces its own WM_CHAR later).
    f.key(VK_A, 0);
    assert!(!f.router.test_char_expectation_pending());
    f.router.on_char(&mut f.app, 0x02, 1);
    assert_eq!(f.outgoing(), b"");
}

#[test]
fn digit_and_arrow_shortcuts_arm_no_char_swallow() {
    let mut f = fixture();
    f.key(VK_2, MOD_CTRL | MOD_SHIFT);
    assert!(!f.router.test_char_expectation_pending());
    f.key(VK_DOWN, MOD_CTRL | MOD_SHIFT);
    assert!(!f.router.test_char_expectation_pending());
}

#[test]
fn shift_page_up_scrolls_locally() {
    let mut f = fixture();
    assert_eq!(f.key(VK_PRIOR, MOD_SHIFT), KeyRouted::Consumed);
    assert!(f.outgoing().is_empty());
    // Control: bare PageUp goes to the shell.
    f.key(VK_PRIOR, 0);
    assert!(!f.outgoing().is_empty());
}

#[test]
fn click_count_respects_interval_and_slop() {
    let mut f = fixture();
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, 100, 100, 0);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, 100, 100);
    assert_eq!(f.router.test_click_count(), 1);
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, 102, 103, 0);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, 102, 103);
    assert_eq!(f.router.test_click_count(), 2);
    // Outside the 4px slop resets the run.
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, 110, 103, 0);
    assert_eq!(f.router.test_click_count(), 1);
}

#[test]
fn click_count_resets_after_interval() {
    let mut f = fixture();
    f.host.interval = Duration::ZERO;
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, 100, 100, 0);
    std::thread::sleep(Duration::from_millis(2));
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, 100, 100, 0);
    assert_eq!(f.router.test_click_count(), 1);
}

#[test]
fn release_route_is_pinned_to_press_route() {
    // SGR mouse tracking on: a plain press is forwarded to the PTY.
    let mut f = fixture();
    f.feed(b"\x1b[?1000h\x1b[?1006h");
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, 50, 50, 0);
    let after_press = f.outgoing();
    assert!(after_press.ends_with(b"M"), "SGR press: {after_press:?}");
    // Shift held at release would route to Selection if re-derived; the
    // pinned Pty route still sends the matching release.
    f.host.mods = MOD_SHIFT;
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, 50, 50);
    let after_release = f.outgoing();
    assert!(after_release.len() > after_press.len());
    assert!(
        after_release.ends_with(b"m"),
        "SGR release: {after_release:?}"
    );

    // Reverse: a Shift press goes to Selection, and a release without
    // Shift must not emit an orphaned SGR release.
    let mut f = fixture();
    f.feed(b"\x1b[?1000h\x1b[?1006h");
    f.router.on_mouse_down(
        &mut f.app,
        &mut f.host,
        MouseButton::Left,
        50,
        50,
        MOD_SHIFT,
    );
    f.host.mods = 0;
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, 50, 50);
    assert!(f.outgoing().is_empty());
}

#[test]
fn splitter_drag_updates_sidebar_width_and_cursor() {
    let mut f = fixture();
    f.router.render_frame(&mut f.app, &mut f.host);
    let y = 300;
    let x = (0..800)
        .find(|&x| f.app.hit_test_at(x as f32, y as f32) == Some(WidgetId::Splitter))
        .expect("splitter hit region after first frame");
    let width_before = f.app.state().sidebar_width;

    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, x, y, 0);
    assert!(f.app.is_splitter_dragging());
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x + 40, y, MB_LEFT, 0);
    assert_eq!(f.host.cursors.last(), Some(&CursorShape::ResizeLeftRight));
    assert!((f.app.state().sidebar_width - (width_before + 40.0)).abs() < 0.5);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, x + 40, y);
    assert!(!f.app.is_splitter_dragging());
}

#[test]
fn hover_over_the_viewer_splitter_sets_the_resize_cursor() {
    let mut f = fixture();
    let tid = f.app.test_seed_active_terminal();
    f.app
        .test_state_mut()
        .viewer
        .open(tid, std::path::PathBuf::from("/w/a.md"), true);
    f.router.render_frame(&mut f.app, &mut f.host);
    let y = 300;
    let x = (0..800)
        .find(|&x| f.app.hit_test_at(x as f32, y as f32) == Some(WidgetId::ViewerSplitter))
        .expect("viewer splitter hit region after first frame");
    f.router.on_mouse_move(&mut f.app, &mut f.host, x, y, 0, 0);
    assert_eq!(f.host.cursors.last(), Some(&CursorShape::ResizeLeftRight));
}

#[test]
fn hover_move_off_splitter_sets_arrow_cursor() {
    let mut f = fixture();
    f.router.render_frame(&mut f.app, &mut f.host);
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, 600, 300, 0, 0);
    assert_eq!(f.host.cursors.last(), Some(&CursorShape::Arrow));
}

#[test]
fn project_cycle_commits_on_ctrl_release() {
    let mut f = fixture();
    f.app.test_state_mut().add_project("B".into());
    f.app.test_state_mut().add_project("C".into());
    let snapshot = f.app.project_mru();
    let order = f.app.project_cycle_order();
    assert_eq!(order.len(), 3);
    let start = f.app.state().active_project.expect("active project");
    let start_idx = order.iter().position(|p| *p == start).unwrap();
    let target = order[(start_idx + 2) % 3];
    assert_ne!(target, start);

    f.key(VK_DOWN, MOD_CTRL | MOD_SHIFT);
    f.key(VK_DOWN, MOD_CTRL | MOD_SHIFT);
    assert_eq!(f.app.state().active_project, Some(target));
    // Not yet MRU-committed while cycling.
    assert_eq!(f.app.project_mru(), snapshot);

    f.router.on_key_up(&mut f.app, VK_CONTROL);
    assert_eq!(f.app.project_mru()[0], target);
    assert!(f.outgoing().is_empty());
}

#[test]
fn project_cycle_follows_the_display_order_after_a_commit() {
    // [A, B, C, D]: two steps to C and a release make C MRU-first, yet the
    // next Down still goes to D (the row below), never back to the MRU.
    let mut f = fixture();
    let a = f.app.state().projects[0].id;
    let b = f.app.test_state_mut().add_project("B".into());
    let c = f.app.test_state_mut().add_project("C".into());
    let d = f.app.test_state_mut().add_project("D".into());
    f.app.test_state_mut().set_active_project(a);

    f.key(VK_DOWN, MOD_CTRL | MOD_SHIFT);
    f.key(VK_DOWN, MOD_CTRL | MOD_SHIFT);
    assert_eq!(f.app.state().active_project, Some(c));
    f.router.on_key_up(&mut f.app, VK_CONTROL);

    for want in [d, a, b, c] {
        f.key(VK_DOWN, MOD_CTRL | MOD_SHIFT);
        assert_eq!(f.app.state().active_project, Some(want), "down");
    }
    for want in [b, a, d] {
        f.key(VK_UP, MOD_CTRL | MOD_SHIFT);
        assert_eq!(f.app.state().active_project, Some(want), "up");
    }
    f.router.on_key_up(&mut f.app, VK_CONTROL);
    let order: Vec<_> = f.app.state().projects.iter().map(|p| p.id).collect();
    assert_eq!(order, vec![a, b, c, d], "display order unchanged");
}

#[test]
fn render_frame_arms_and_cancels_sync_watchdog() {
    let mut f = fixture();
    // Begin synchronized output (DEC ?2026): the paint is skipped.
    f.fake.lock().unwrap().push_incoming(b"\x1b[?2026h");
    f.router.render_frame(&mut f.app, &mut f.host);
    assert_eq!((f.host.armed, f.host.cancelled), (1, 0));
    // End it: the frame draws and the watchdog is cancelled.
    f.fake.lock().unwrap().push_incoming(b"\x1b[?2026l");
    f.router.render_frame(&mut f.app, &mut f.host);
    assert_eq!((f.host.armed, f.host.cancelled), (1, 1));
}

/// Same fixture with the macOS table, runnable on any host.
fn mac_fixture() -> Fixture {
    let mut f = fixture();
    f.router = InputRouter::with_scheme(ShortcutScheme::Mac);
    f
}

#[test]
fn new_router_uses_the_build_targets_scheme() {
    assert_eq!(InputRouter::new().scheme(), ShortcutScheme::current());
}

#[test]
fn mac_scheme_cmd_n_opens_new_project() {
    let mut f = mac_fixture();
    assert_eq!(f.key(VK_N, MOD_CMD), KeyRouted::Consumed);
    assert_eq!(f.top_modal_kind(), Some("NewProject"));
    assert!(f.outgoing().is_empty());
}

#[test]
fn mac_scheme_ctrl_shift_letter_is_not_a_shortcut() {
    let mut f = mac_fixture();
    // Q3: the router leaves it to the adapter's control-character path.
    assert_eq!(f.key(VK_T, MOD_CTRL | MOD_SHIFT), KeyRouted::NotConsumed);
    assert_eq!(f.top_modal_kind(), None);
    assert!(f.outgoing().is_empty());
}

#[test]
fn mac_scheme_cmd_v_pastes_and_cmd_c_copies() {
    let mut f = mac_fixture();
    assert_eq!(f.key(VK_V, MOD_CMD), KeyRouted::Consumed);
    // No TranslateMessage on the Mac: nothing is armed to be swallowed.
    assert!(!f.router.test_char_expectation_pending());
    assert_eq!(f.key(VK_C, MOD_CMD), KeyRouted::Consumed);
    // Ctrl+Shift+V is no paste chord on the Mac.
    let mut g = mac_fixture();
    assert_eq!(g.key(VK_V, MOD_CTRL | MOD_SHIFT), KeyRouted::NotConsumed);
    assert!(!g.router.test_char_expectation_pending());
}

#[test]
fn unbound_cmd_keys_never_reach_the_pty() {
    let mut f = mac_fixture();
    // Special keys would otherwise be encoded by `vk_to_key_event`.
    assert_eq!(f.key(VK_HOME, MOD_CMD), KeyRouted::NotConsumed);
    assert_eq!(f.key(VK_RETURN, MOD_CMD), KeyRouted::NotConsumed);
    // ⌘Q is left for AppKit's Quit menu item (spec §2-3).
    assert_eq!(f.key(VK_Q, MOD_CMD), KeyRouted::NotConsumed);
    assert!(f.outgoing().is_empty());
}

#[test]
fn mac_scheme_project_cycle_commits_on_command_release() {
    let mut f = mac_fixture();
    f.app.test_state_mut().add_project("B".into());
    f.app.test_state_mut().add_project("C".into());
    let snapshot = f.app.project_mru();
    let order = f.app.project_cycle_order();
    let start = f.app.state().active_project.expect("active project");
    let start_idx = order.iter().position(|p| *p == start).unwrap();
    let target = order[(start_idx + 2) % 3];

    f.key(VK_DOWN, MOD_CMD);
    f.key(VK_DOWN, MOD_CMD);
    assert_eq!(f.app.state().active_project, Some(target));
    // A Control release is not the Mac scheme's primary release.
    f.router.on_key_up(&mut f.app, VK_CONTROL);
    assert_eq!(f.app.project_mru(), snapshot);
    f.router.on_key_up(&mut f.app, VK_LWIN);
    assert_eq!(f.app.project_mru()[0], target);
}

#[test]
fn windows_scheme_does_not_commit_on_command_release() {
    let mut f = fixture();
    f.app.test_state_mut().add_project("B".into());
    let snapshot = f.app.project_mru();
    f.key(VK_DOWN, MOD_CTRL | MOD_SHIFT);
    f.router.on_key_up(&mut f.app, VK_LWIN);
    assert_eq!(f.app.project_mru(), snapshot);
}

#[test]
fn mac_scheme_cmd_v_during_composition_keeps_the_preedit_out_of_the_pty() {
    // A ⌘ chord typed while IME marked text exists (AppKit delivers it
    // through performKeyEquivalent: before the input context sees it).
    // Router semantics: the chord acts (paste), the preedit is neither
    // written to the PTY nor dropped — `App.composition` is left for the
    // IME to commit or cancel later. The clipboard payload itself is
    // pinned on the Mac host by
    // `mac_host_cmd_v_during_marked_text_pastes_and_keeps_the_preedit`
    // (Task 2b); this test reads whatever the host clipboard holds.
    let mut f = mac_fixture();
    f.app.begin_composition();
    f.app.update_composition("かな".into(), vec![0, 0], 2);
    assert_eq!(f.key(VK_V, MOD_CMD), KeyRouted::Consumed);
    let preedit = "かな".as_bytes();
    assert!(
        !f.outgoing().windows(preedit.len()).any(|w| w == preedit),
        "the preedit must not reach the PTY"
    );
    assert_eq!(
        f.app.composition().map(|c| c.text.as_str()),
        Some("かな"),
        "the composition must survive the chord"
    );
}

#[test]
fn mac_scheme_modal_text_field_selects_all_on_cmd_a_via_the_router() {
    // Task 2a fix round 1 (Important): this must go through
    // `InputRouter::route_key` with an actually-open modal, not
    // `handle_modal_key_with` directly (that's already covered by
    // `text_field_cmd_chords_edit_on_the_mac_scheme` in
    // modal_input_routing.rs) — otherwise a regression back to
    // `ShortcutScheme::current()` in `route_key`'s
    // `dispatch_key_maybe_modal_outcome_with` call would not be caught.
    let mut f = mac_fixture();
    f.app.push_modal(Modal::new_project());
    f.router.on_scalar(&mut f.app, 'a');
    f.router.on_scalar(&mut f.app, 'b');
    f.router.on_scalar(&mut f.app, 'c');
    let text_field = |f: &Fixture| {
        f.app.modal_stack()[0]
            .text_field()
            .and_then(|tf| tf.selection.clone())
    };
    assert_eq!(text_field(&f), None);
    // Ctrl alone is not the Mac scheme's primary modifier.
    assert_eq!(f.key(VK_A, MOD_CTRL), KeyRouted::NotConsumed);
    assert_eq!(text_field(&f), None);
    assert_eq!(f.key(VK_A, MOD_CMD), KeyRouted::Consumed);
    assert_eq!(text_field(&f), Some(0..3));
}

const VK_RIGHT: u32 = 0x27;

#[test]
fn meta_scalar_sends_esc_prefixed_char() {
    let mut f = fixture();
    f.router.on_meta_scalar(&mut f.app, 'b');
    f.router.on_meta_scalar(&mut f.app, '.');
    assert_eq!(f.outgoing(), b"\x1bb\x1b.");
}

#[test]
fn meta_scalar_in_a_modal_types_into_its_text_field() {
    let mut f = fixture();
    f.app.push_modal(Modal::new_project());
    f.router.on_meta_scalar(&mut f.app, 'x');
    let typed = f.app.modal_stack()[0]
        .text_field()
        .map(|tf| tf.text.clone());
    assert_eq!(typed.as_deref(), Some("x"));
    assert!(f.outgoing().is_empty());
}

#[test]
fn word_motion_sends_readline_sequences() {
    let mut f = fixture();
    assert_eq!(
        f.router
            .route_word_motion(&mut f.app, &mut f.host, VK_LEFT, MOD_ALT),
        KeyRouted::Consumed
    );
    assert_eq!(
        f.router
            .route_word_motion(&mut f.app, &mut f.host, VK_RIGHT, MOD_ALT),
        KeyRouted::Consumed
    );
    assert_eq!(f.outgoing(), b"\x1bb\x1bf");
}

#[test]
fn word_motion_in_a_modal_moves_the_caret() {
    let mut f = fixture();
    f.app.push_modal(Modal::new_project());
    f.router.on_scalar(&mut f.app, 'a');
    f.router.on_scalar(&mut f.app, 'b');
    assert_eq!(
        f.router
            .route_word_motion(&mut f.app, &mut f.host, VK_LEFT, MOD_ALT),
        KeyRouted::Consumed
    );
    let caret = f.app.modal_stack()[0].text_field().map(|tf| tf.cursor_pos);
    assert_eq!(caret, Some(1));
    assert!(f.outgoing().is_empty());
}

#[test]
fn test_app_starts_with_mouse_clipboard_features_off() {
    // v0.4.15: router tests must never touch the real Windows clipboard.
    let app = App::new_test_app().expect("test app");
    assert_eq!(
        app.clipboard_settings(),
        ClipboardSettings {
            copy_on_select: false,
            right_click_paste: false,
        }
    );
}

#[test]
fn set_clipboard_settings_is_read_back() {
    let mut app = App::new_test_app().expect("test app");
    let on = ClipboardSettings {
        copy_on_select: true,
        right_click_paste: false,
    };
    app.set_clipboard_settings(on);
    assert_eq!(app.clipboard_settings(), on);
}

#[test]
fn cell_center_hits_the_main_terminal_after_a_frame() {
    let mut f = fixture();
    assert_eq!(f.app.test_cell_center_px(0, 0), None, "no layout yet");
    f.router.render_frame(&mut f.app, &mut f.host);
    let (x, y) = f
        .app
        .test_cell_center_px(0, 0)
        .expect("layout after a frame");
    let s = f.app.present_scale();
    assert_eq!(
        f.app.hit_test_at(x as f32 / s, y as f32 / s),
        Some(WidgetId::MainTerminal)
    );
}

#[test]
fn right_click_in_a_mouse_app_forwards_button_2_press_and_release() {
    let mut f = fixture();
    f.feed(b"\x1b[?1000h\x1b[?1006h");
    let (x, y) = f.cell(2, 1);
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Right, x, y, 0);
    let press = f.outgoing();
    assert!(
        press.starts_with(b"\x1b[<2;"),
        "SGR button 2 press: {press:?}"
    );
    assert!(press.ends_with(b"M"), "{press:?}");
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Right, x, y);
    let all = f.outgoing();
    assert!(all.len() > press.len());
    assert!(all.ends_with(b"m"), "SGR button 2 release: {all:?}");
}

#[test]
fn shift_right_click_in_a_mouse_app_is_not_forwarded() {
    let mut f = fixture();
    f.feed(b"\x1b[?1000h\x1b[?1006h");
    let (x, y) = f.cell(2, 1);
    f.right_click(x, y, MOD_SHIFT);
    assert!(f.outgoing().is_empty(), "Shift keeps the click for noriba");
}

#[test]
fn right_click_with_paste_off_and_no_mouse_app_sends_nothing() {
    let mut f = fixture();
    let (x, y) = f.cell(2, 1);
    f.right_click(x, y, 0);
    assert!(f.outgoing().is_empty());
}

#[test]
fn right_click_outside_the_terminal_body_changes_nothing() {
    // Review Focus 1: widget actions ignore the button, so the router
    // must drop a right press on anything but the terminal body.
    let mut f = fixture();
    f.app.test_state_mut().add_project("B".into());
    f.feed(b"\x1b[?1000h\x1b[?1006h");
    f.router.render_frame(&mut f.app, &mut f.host);
    let project_before = f.app.state().active_project;
    let terminal_before = f.app.state().active_terminal;
    let width_before = f.app.state().sidebar_width;
    let mut seen = Vec::new();
    for y in (0..600).step_by(6) {
        for x in (0..800).step_by(6) {
            let Some(hit) = f.app.hit_test_at(x as f32, y as f32) else {
                continue;
            };
            if hit == WidgetId::MainTerminal || seen.contains(&hit) {
                continue;
            }
            seen.push(hit);
            f.right_click(x, y, 0);
        }
    }
    assert!(
        seen.iter()
            .any(|w| matches!(w, WidgetId::SidebarProject(_))),
        "the scan must reach a sidebar project row: {seen:?}"
    );
    assert!(seen.contains(&WidgetId::Splitter), "{seen:?}");
    assert_eq!(f.app.state().active_project, project_before);
    assert_eq!(f.app.state().active_terminal, terminal_before);
    assert_eq!(f.app.state().sidebar_width, width_before);
    assert!(!f.app.is_splitter_dragging());
    assert!(
        f.app.modal_stack().is_empty(),
        "no modal opened by a right click"
    );
    assert!(
        f.outgoing().is_empty(),
        "nothing forwarded to the mouse app"
    );
}

#[test]
fn right_click_on_a_modal_scrim_keeps_the_modal_open() {
    let mut f = fixture();
    // The scrim belongs to the inline modal (macOS; the Windows fallback).
    f.app.test_force_inline_modals();
    f.app.push_modal(Modal::new_project());
    let kind_before = f.top_modal_kind();
    f.router.render_frame(&mut f.app, &mut f.host);
    // Find a scrim pixel by scanning: a terminal cell such as (2, 1) can
    // sit under the modal's text field instead of the scrim.
    let s = f.app.present_scale();
    let (x, y) = (0..600)
        .step_by(4)
        .flat_map(|y| (0..800).step_by(4).map(move |x| (x, y)))
        .find(|&(x, y)| f.app.hit_test_at(x as f32 / s, y as f32 / s) == Some(WidgetId::ModalScrim))
        .expect("modal scrim hit region");
    f.right_click(x, y, 0);
    assert_eq!(f.top_modal_kind(), kind_before);
    assert_eq!(f.app.modal_stack().len(), 1);
    // A scrim close only starts the Closing animation; the modal stays on
    // the stack until the animation ends, so check the animation too.
    assert!(
        !matches!(
            f.app.modal_stack()[0].animation,
            ModalAnimation::Closing { .. }
        ),
        "a right click must not start closing the modal"
    );
    assert!(f.outgoing().is_empty());
}

#[test]
fn right_click_during_a_splitter_drag_keeps_the_drag_alive() {
    // Review Focus 2.
    let mut f = fixture();
    let (tx, ty) = f.cell(2, 1);
    let y = 300;
    let x = (0..800)
        .find(|&x| f.app.hit_test_at(x as f32, y as f32) == Some(WidgetId::Splitter))
        .expect("splitter hit region");
    let width_before = f.app.state().sidebar_width;
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, x, y, 0);
    assert!(f.app.is_splitter_dragging());
    f.right_click(tx, ty, 0);
    assert!(
        f.app.is_splitter_dragging(),
        "a right click must not end the drag"
    );
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x + 30, y, MB_LEFT, 0);
    assert!((f.app.state().sidebar_width - (width_before + 30.0)).abs() < 0.5);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, x + 30, y);
    assert!(!f.app.is_splitter_dragging());
}

#[test]
fn right_click_during_a_left_selection_drag_is_ignored() {
    let mut f = fixture();
    f.feed(b"\x1b[?1000h\x1b[?1006h");
    let (x0, y0) = f.cell(1, 1);
    let (x1, y1) = f.cell(5, 1);
    // Shift+left drag selects locally even inside a mouse app.
    f.router.on_mouse_down(
        &mut f.app,
        &mut f.host,
        MouseButton::Left,
        x0,
        y0,
        MOD_SHIFT,
    );
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x1, y1, MB_LEFT, MOD_SHIFT);
    // Without the gate this plain right press would be forwarded.
    f.right_click(x1, y1, 0);
    assert!(f.outgoing().is_empty());
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, x1, y1);
}

#[test]
fn releasing_shift_mid_drag_keeps_extending_the_local_selection() {
    // Spec §3.3.3 left-button change case 1: a Shift-started selection in a
    // mouse app is pinned to the local route; the Shift state at motion
    // time must not hand the drag over to the app.
    let mut f = fixture();
    f.feed(b"hello world");
    f.feed(b"\x1b[?1002h\x1b[?1006h");
    let (x0, y0) = f.cell(1, 0);
    let (x1, y1) = f.cell(3, 0);
    let (x2, y2) = f.cell(6, 0);
    f.router.on_mouse_down(
        &mut f.app,
        &mut f.host,
        MouseButton::Left,
        x0,
        y0,
        MOD_SHIFT,
    );
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x1, y1, MB_LEFT, MOD_SHIFT);
    let short = f.app.selected_text().expect("selection while Shift held");
    // Shift released mid-drag.
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x2, y2, MB_LEFT, 0);
    let long = f
        .app
        .selected_text()
        .expect("selection after Shift release");
    assert!(long.len() > short.len(), "{short:?} -> {long:?}");
    assert!(f.outgoing().is_empty(), "nothing reached the PTY");
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, x2, y2);
}

#[test]
fn a_right_click_does_not_break_a_double_click_run() {
    // Spec §3.3.3: right clicks are not counted and do not reset the run.
    let mut f = fixture();
    let (x, y) = f.cell(2, 1);
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, x, y, 0);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, x, y);
    f.right_click(x, y, 0);
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, x, y, 0);
    assert_eq!(f.router.test_click_count(), 2);
}

#[test]
fn right_drag_in_a_mouse_app_reports_button_2_motion() {
    let mut f = fixture();
    f.feed(b"\x1b[?1002h\x1b[?1006h");
    let (x0, y0) = f.cell(1, 1);
    let (x1, y1) = f.cell(4, 1);
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Right, x0, y0, 0);
    let press_len = f.outgoing().len();
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x1, y1, MB_RIGHT, 0);
    let motion = f.outgoing()[press_len..].to_vec();
    // 2 (right) + 32 (motion) = 34.
    assert!(
        motion.starts_with(b"\x1b[<34;"),
        "right-drag motion: {motion:?}"
    );
}

#[test]
fn a_right_press_kept_by_noriba_sends_no_motion() {
    let mut f = fixture();
    f.feed(b"\x1b[?1002h\x1b[?1006h");
    let (x0, y0) = f.cell(1, 1);
    let (x1, y1) = f.cell(4, 1);
    f.router.on_mouse_down(
        &mut f.app,
        &mut f.host,
        MouseButton::Right,
        x0,
        y0,
        MOD_SHIFT,
    );
    // Shift released mid-drag: the app never saw the press.
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x1, y1, MB_RIGHT, 0);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Right, x1, y1);
    assert!(f.outgoing().is_empty());
}

#[test]
fn a_left_press_outside_the_terminal_sends_no_motion_over_a_mouse_app() {
    // Spec §3.3.3 behaviour change 2.
    //
    // The brief pressed the structural `SidebarHeader` (gone since v0.5.16),
    // which had no `WidgetAction`, so a left press on it took the pre-existing
    // structural-widget fallback (`handle_mouse_click`), which forwarded
    // the press to a mouse app (fixed in #13) and pinned `Pty` — the app did see that
    // press, so its motion is legitimately reported. Press the active
    // terminal's preview card / sidebar row instead: its action
    // (`SelectTerminal` of the already-active terminal) changes nothing and
    // leaves `pressed_route` unset, which is the case the spec describes.
    let mut f = fixture();
    f.feed(b"\x1b[?1002h\x1b[?1006h");
    let (tx, ty) = f.cell(3, 1);
    let active = f.app.state().active_terminal.expect("active terminal");
    let (sx, sy) = (0..600)
        .step_by(4)
        .flat_map(|y| (0..800).step_by(4).map(move |x| (x, y)))
        .find(|&(x, y)| {
            matches!(
                f.app.hit_test_at(x as f32, y as f32),
                Some(WidgetId::PreviewCard(t) | WidgetId::TerminalListItem(t)) if t == active
            )
        })
        .expect("active terminal's preview card or sidebar row");
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, sx, sy, 0);
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, tx, ty, MB_LEFT, 0);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, tx, ty);
    assert!(f.outgoing().is_empty());
}

#[test]
fn a_left_press_on_a_structural_widget_sends_nothing_to_a_mouse_app() {
    // #13: a widget with no `WidgetAction` of its own (the sidebar
    // background, `ProjectHeader`, `PreviewCarousel`) is not a hit-test
    // miss, so a left press on it must not take the pre-widget-tree
    // fallback that forwards the press, its motion and its release to the
    // active terminal's mouse app.
    let mut f = fixture();
    f.feed(b"\x1b[?1002h\x1b[?1006h");
    let (tx, ty) = f.cell(3, 1);
    let (sx, sy) = (0..600)
        .step_by(2)
        .flat_map(|y| (0..800).step_by(2).map(move |x| (x, y)))
        .find(|&(x, y)| {
            matches!(
                f.app.hit_test_at(x as f32, y as f32),
                Some(WidgetId::Sidebar | WidgetId::ProjectHeader | WidgetId::PreviewCarousel)
            )
        })
        .expect("a structural widget");
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, sx, sy, 0);
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, tx, ty, MB_LEFT, 0);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, tx, ty);
    assert_eq!(String::from_utf8_lossy(&f.outgoing()), "");
}

fn paste_on(f: &mut Fixture) {
    f.app.set_clipboard_settings(ClipboardSettings {
        copy_on_select: false,
        right_click_paste: true,
    });
}

#[test]
fn right_click_pastes_the_clipboard_when_enabled() {
    let mut f = fixture();
    paste_on(&mut f);
    assert!(f.app.window().write_clipboard_text("echo hi"));
    let (x, y) = f.cell(2, 1);
    f.right_click(x, y, 0);
    assert_eq!(f.outgoing(), b"echo hi");
}

#[test]
fn right_click_paste_is_bracketed_when_the_shell_asked() {
    let mut f = fixture();
    paste_on(&mut f);
    f.feed(b"\x1b[?2004h");
    assert!(f.app.window().write_clipboard_text("echo hi"));
    let (x, y) = f.cell(2, 1);
    f.right_click(x, y, 0);
    assert_eq!(f.outgoing(), b"\x1b[200~echo hi\x1b[201~");
}

#[test]
fn shift_right_click_in_a_mouse_app_pastes() {
    let mut f = fixture();
    paste_on(&mut f);
    f.feed(b"\x1b[?1000h\x1b[?1006h");
    assert!(f.app.window().write_clipboard_text("echo hi"));
    let (x, y) = f.cell(2, 1);
    f.right_click(x, y, MOD_SHIFT);
    assert_eq!(f.outgoing(), b"echo hi");
}

#[test]
fn right_click_paste_off_leaves_the_pty_untouched() {
    let mut f = fixture();
    assert!(f.app.window().write_clipboard_text("echo hi"));
    let (x, y) = f.cell(2, 1);
    f.right_click(x, y, 0);
    assert!(f.outgoing().is_empty());
}

fn copy_on(f: &mut Fixture) {
    f.app.set_clipboard_settings(ClipboardSettings {
        copy_on_select: true,
        right_click_paste: false,
    });
}

fn clipboard(f: &Fixture) -> Option<String> {
    f.app.window().read_clipboard_text()
}

fn left_click(f: &mut Fixture, (x, y): (i32, i32), mods: u32) {
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, x, y, mods);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, x, y);
}

#[test]
fn a_drag_selection_is_copied_on_release() {
    let mut f = fixture();
    copy_on(&mut f);
    // Lay out first: the first frame resizes the session to the layout.
    let (x0, y0) = f.cell(0, 0);
    let (x1, y1) = f.cell(10, 1);
    f.feed(b"hello\r\nworld");
    assert!(f.app.window().write_clipboard_text("keep"));
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, x0, y0, 0);
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x1, y1, MB_LEFT, 0);
    assert_eq!(
        clipboard(&f).as_deref(),
        Some("keep"),
        "copied on release, not while dragging"
    );
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, x1, y1);
    assert_eq!(clipboard(&f).as_deref(), Some("hello\nworld"));
}

#[test]
fn a_double_click_copies_the_word() {
    let mut f = fixture();
    copy_on(&mut f);
    let p = f.cell(1, 0);
    f.feed(b"hello world");
    left_click(&mut f, p, 0);
    left_click(&mut f, p, 0);
    assert_eq!(clipboard(&f).as_deref(), Some("hello"));
}

#[test]
fn a_triple_click_copies_the_line() {
    let mut f = fixture();
    copy_on(&mut f);
    let p = f.cell(1, 0);
    f.feed(b"hello world");
    left_click(&mut f, p, 0);
    left_click(&mut f, p, 0);
    left_click(&mut f, p, 0);
    assert_eq!(clipboard(&f).as_deref(), Some("hello world"));
}

#[test]
fn a_bare_click_leaves_the_clipboard_alone() {
    // Review Focus 5.
    let mut f = fixture();
    copy_on(&mut f);
    let p = f.cell(1, 0);
    f.feed(b"hello world");
    assert!(f.app.window().write_clipboard_text("keep"));
    left_click(&mut f, p, 0);
    assert_eq!(clipboard(&f).as_deref(), Some("keep"));
}

#[test]
fn copy_on_select_off_leaves_the_clipboard_alone() {
    let mut f = fixture();
    let p = f.cell(1, 0);
    f.feed(b"hello world");
    assert!(f.app.window().write_clipboard_text("keep"));
    left_click(&mut f, p, 0);
    left_click(&mut f, p, 0);
    assert_eq!(clipboard(&f).as_deref(), Some("keep"));
}

#[test]
fn a_shift_selection_inside_a_mouse_app_is_copied() {
    let mut f = fixture();
    copy_on(&mut f);
    let p = f.cell(1, 0);
    f.feed(b"hello world");
    f.feed(b"\x1b[?1000h\x1b[?1006h");
    left_click(&mut f, p, MOD_SHIFT);
    left_click(&mut f, p, MOD_SHIFT);
    assert_eq!(clipboard(&f).as_deref(), Some("hello"));
    assert!(f.outgoing().is_empty(), "Shift kept the clicks local");
}

#[test]
fn a_forwarded_left_click_in_a_mouse_app_does_not_copy() {
    let mut f = fixture();
    copy_on(&mut f);
    f.feed(b"hello world");
    f.feed(b"\x1b[?1000h\x1b[?1006h");
    assert!(f.app.window().write_clipboard_text("keep"));
    let p = f.cell(1, 0);
    left_click(&mut f, p, 0);
    left_click(&mut f, p, 0);
    assert_eq!(clipboard(&f).as_deref(), Some("keep"));
}

#[test]
fn a_forwarded_left_click_still_sends_press_and_release() {
    // The copy hook sits after the Pty early return in `on_mouse_up`, so a
    // left click handed to a mouse app is unchanged.
    let mut f = fixture();
    f.feed(b"\x1b[?1000h\x1b[?1006h");
    let (x, y) = f.cell(1, 0);
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, x, y, 0);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, x, y);
    let sent = f.outgoing();
    assert!(
        sent.starts_with(b"\x1b[<0;") && sent.ends_with(b"m"),
        "{sent:?}"
    );
}
