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
use noriba_gui::state::modal::Modal;
use noriba_gui::widget_id::WidgetId;
use noriba_gui::window::{MB_LEFT, MOD_ALT, MOD_CMD, MOD_CTRL, MOD_SHIFT, MouseButton};
use noriba_pty::FakePty;

const VK_RETURN: u32 = 0x0D;
const VK_CONTROL: u32 = 0x11;
const VK_ESCAPE: u32 = 0x1B;
const VK_PRIOR: u32 = 0x21;
const VK_DOWN: u32 = 0x28;
const VK_A: u32 = 0x41;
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
            .route_key(&mut self.app, &mut self.host, vk, mods, false)
    }
    fn syskey(&mut self, vk: u32, mods: u32) -> KeyRouted {
        self.router
            .route_key(&mut self.app, &mut self.host, vk, mods, true)
    }
    fn top_modal_kind(&self) -> Option<&'static str> {
        self.app.modal_stack().last().map(|m| m.form.kind_name())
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
fn syskey_never_reaches_pty() {
    let mut f = fixture();
    assert_eq!(f.syskey(VK_RETURN, MOD_ALT), KeyRouted::Consumed);
    assert!(f.outgoing().is_empty());
}

#[test]
fn paste_shortcut_swallows_following_control_char() {
    let mut f = fixture();
    f.key(VK_V, MOD_CTRL | MOD_SHIFT);
    assert!(f.router.test_swallow_next_char());
    // Whatever the real clipboard held (Windows) was pasted above; only
    // the WM_CHAR that TranslateMessage generates must be dropped.
    let before = f.outgoing().len();
    f.router.on_char(&mut f.app, 0x16);
    assert_eq!(f.outgoing().len(), before, "SYN must not reach the PTY");
    assert!(!f.router.test_swallow_next_char());
    // The flag is one-shot.
    f.router.on_char(&mut f.app, u16::from(b'x'));
    assert_eq!(f.outgoing().last(), Some(&b'x'));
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
    let snapshot = f.app.snapshot_project_ids();
    assert_eq!(snapshot.len(), 3);
    let start = f.app.state().active_project.expect("active project");
    let start_idx = snapshot.iter().position(|p| *p == start).unwrap();
    let target = snapshot[(start_idx + 2) % 3];
    assert_ne!(target, start);

    f.key(VK_DOWN, MOD_CTRL | MOD_SHIFT);
    f.key(VK_DOWN, MOD_CTRL | MOD_SHIFT);
    assert_eq!(f.app.state().active_project, Some(target));
    // Not yet MRU-committed while cycling.
    assert_eq!(f.app.snapshot_project_ids(), snapshot);

    f.router.on_key_up(&mut f.app, VK_CONTROL);
    assert_eq!(f.app.snapshot_project_ids()[0], target);
    assert!(f.outgoing().is_empty());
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
    assert!(f.router.test_swallow_next_char());
    assert_eq!(f.key(VK_C, MOD_CMD), KeyRouted::Consumed);
    // Ctrl+Shift+V is no paste chord on the Mac.
    let mut g = mac_fixture();
    assert_eq!(g.key(VK_V, MOD_CTRL | MOD_SHIFT), KeyRouted::NotConsumed);
    assert!(!g.router.test_swallow_next_char());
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
    let snapshot = f.app.snapshot_project_ids();
    let start = f.app.state().active_project.expect("active project");
    let start_idx = snapshot.iter().position(|p| *p == start).unwrap();
    let target = snapshot[(start_idx + 2) % 3];

    f.key(VK_DOWN, MOD_CMD);
    f.key(VK_DOWN, MOD_CMD);
    assert_eq!(f.app.state().active_project, Some(target));
    // A Control release is not the Mac scheme's primary release.
    f.router.on_key_up(&mut f.app, VK_CONTROL);
    assert_eq!(f.app.snapshot_project_ids(), snapshot);
    f.router.on_key_up(&mut f.app, VK_LWIN);
    assert_eq!(f.app.snapshot_project_ids()[0], target);
}

#[test]
fn windows_scheme_does_not_commit_on_command_release() {
    let mut f = fixture();
    f.app.test_state_mut().add_project("B".into());
    let snapshot = f.app.snapshot_project_ids();
    f.key(VK_DOWN, MOD_CTRL | MOD_SHIFT);
    f.router.on_key_up(&mut f.app, VK_LWIN);
    assert_eq!(f.app.snapshot_project_ids(), snapshot);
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

const VK_LEFT: u32 = 0x25;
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
