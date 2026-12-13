#![cfg(target_os = "windows")]
//! v0.4.17 layer (b): OS messages through the real `wnd_proc` into the real
//! `Runner` -> `InputRouter` -> `App`, with a FakePty session, the test
//! window's in-memory clipboard and the recorded Explorer opens.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_config::settings::{ClipboardSettings, SettingsState};
use noriba_gui::app::{App, MAX_KEY_REPEAT};
use noriba_gui::crash::PreviousCrash;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::session_status::{RunBy, SessionStatus};
use noriba_gui::window::test_synth::{FakeImeReader, KeyState};
use noriba_gui::window::test_synth::{HandlerHarness, install_handler_for_test};
use noriba_gui::window::{
    MOD_ALT, MOD_CTRL, MOD_SHIFT, Runner, WM_NORIBA_WAKE, Window, override_ime_reader_for_test,
};
use noriba_pty::FakePty;
use noriba_terminal::ShellIntegrationEvent;
use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_RBUTTON, MK_SHIFT};
use windows::Win32::UI::Input::Ime::GCS_RESULTSTR;
use windows::Win32::UI::Input::KeyboardAndMouse::GetCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    IsIconic, SC_CLOSE, WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WM_IME_COMPOSITION, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSCHAR, WM_SYSCOMMAND,
};

const LBTN: u32 = MK_LBUTTON.0;
const RBTN: u32 = MK_RBUTTON.0;

const VK_BACK: u32 = 0x08;
const VK_CONTROL: u32 = 0x11;
const VK_CLEAR: u32 = 0x0C;
const VK_NEXT: u32 = 0x22;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_INSERT: u32 = 0x2D;
const VK_A: u32 = 0x41;
const VK_B: u32 = 0x42;
const VK_E: u32 = 0x45;
const VK_NUMPAD0: u32 = 0x60;
const VK_NUMPAD2: u32 = 0x62;
const VK_NUMPAD3: u32 = 0x63;
const VK_NUMPAD6: u32 = 0x66;
const VK_OEM_PERIOD: u32 = 0xBE;
const VK_DOWN: u32 = 0x28;
const VK_2: u32 = 0x32;
const VK_N: u32 = 0x4E;
const VK_T: u32 = 0x54;
const VK_W: u32 = 0x57;
const VK_OEM_COMMA: u32 = 0xBC;

struct E2e {
    h: HandlerHarness<Runner>,
    fake: Arc<Mutex<FakePty>>,
    tid: TerminalId,
}

fn settings(copy_on_select: bool, right_click_paste: bool) -> SettingsState {
    SettingsState {
        clipboard: ClipboardSettings {
            copy_on_select,
            right_click_paste,
        },
        ..SettingsState::default()
    }
}

fn e2e_with(settings: SettingsState, previous_crashes: Vec<PreviousCrash>) -> E2e {
    let window = Window::create_test_with_real_proc().expect("real-proc test window");
    let mut app = App::new_test_app_on(window, settings, previous_crashes).expect("test app");
    let (tid, fake) = app.test_seed_fake_session();
    let h = install_handler_for_test(window, Runner::new(app));
    E2e { h, fake, tid }
}

fn e2e() -> E2e {
    e2e_with(settings(false, false), Vec::new())
}

impl E2e {
    fn app(&self) -> &App {
        self.h.handler().app()
    }
    fn app_mut(&mut self) -> &mut App {
        self.h.handler_mut().app_mut()
    }
    fn paint(&mut self) {
        self.h.send(WM_PAINT, 0, 0);
    }
    /// Lay out a frame (WM_PAINT -> Runner::on_paint) and return the
    /// physical pixel at the centre of grid cell `(col, row)`.
    fn cell(&mut self, col: u16, row: u16) -> (i32, i32) {
        self.paint();
        self.app()
            .test_cell_center_px(col, row)
            .expect("main terminal laid out")
    }
    fn feed(&mut self, bytes: &[u8]) {
        self.fake.lock().unwrap().push_incoming(bytes);
        self.app_mut().test_pump_all_sessions();
    }
    fn outgoing(&self) -> Vec<u8> {
        self.fake.lock().unwrap().outgoing().to_vec()
    }
    fn click(&mut self, (x, y): (i32, i32)) {
        self.h.mouse(WM_LBUTTONDOWN, x, y, LBTN);
        self.h.mouse(WM_LBUTTONUP, x, y, 0);
    }
}

// ---- CLIP-029 (b) -------------------------------------------------------------

#[test]
fn after_both_buttons_are_released_a_left_click_reaches_the_mouse_app() {
    for right_first in [true, false] {
        let mut e = e2e();
        e.feed(b"\x1b[?1002h\x1b[?1006h");
        let (x, y) = e.cell(2, 1);
        e.h.mouse(WM_LBUTTONDOWN, x, y, LBTN);
        e.h.mouse(WM_RBUTTONDOWN, x, y, LBTN | RBTN);
        if right_first {
            e.h.mouse(WM_RBUTTONUP, x, y, LBTN);
            e.h.mouse(WM_LBUTTONUP, x, y, 0);
        } else {
            e.h.mouse(WM_LBUTTONUP, x, y, RBTN);
            e.h.mouse(WM_RBUTTONUP, x, y, 0);
        }
        assert!(
            unsafe { GetCapture() }.0.is_null(),
            "capture released (right_first = {right_first})"
        );
        let before = e.outgoing().len();
        e.click((x, y));
        let later = e.outgoing()[before..].to_vec();
        assert!(
            later.starts_with(b"\x1b[<0;"),
            "SGR left press reaches the app: {later:?}"
        );
        assert!(later.ends_with(b"m"), "and its release: {later:?}");
    }
}

// ---- NOTIF-007 (b) ------------------------------------------------------------

#[test]
fn minimized_window_flashes_and_queues_a_notification_when_a_command_finishes() {
    let mut e = e2e();
    let tid = e.tid;
    e.paint();
    e.h.minimize_no_activate(); // the OS sends WM_SIZE(SIZE_MINIMIZED) -> Runner::on_minimize
    assert!(unsafe { IsIconic(e.h.hwnd()) }.as_bool());
    e.app_mut().set_session_status_for_test(
        tid,
        SessionStatus::Running {
            command: Some("Start-Sleep 6; echo done".into()),
            start: Instant::now() - Duration::from_secs(6),
            by: RunBy::Process,
        },
    );
    e.app_mut().push_shell_event_for_test(
        tid,
        ShellIntegrationEvent::CommandFinish { exit_code: Some(0) },
    );
    let before = e.app().flash_taskbar_call_count();
    let _ = e.app().window().test_os_notify_commands();
    e.h.send(WM_NORIBA_WAKE, 0, 0); // iconic: wnd_proc paints directly
    assert_eq!(
        e.app().flash_taskbar_call_count(),
        before + 1,
        "the taskbar flashes"
    );
    let posts = e
        .app()
        .window()
        .test_os_notify_commands()
        .into_iter()
        .filter(|c| matches!(c, noriba_gui::os_notify::OsNotifyCommand::Post { key, .. } if *key == noriba_gui::os_notify::NotifyKey::Terminal(tid)))
        .count();
    assert_eq!(posts, 1, "the completion is posted to the OS once");
}

// ---- CRASH-012 ----------------------------------------------------------------

#[test]
fn startup_crash_notification_click_opens_the_reports_dir() {
    let mut e = e2e_with(
        settings(false, false),
        vec![PreviousCrash {
            report_filename: "crash-2026-10-01T00-00-00.000Z.json".into(),
            summary: "panic: test".into(),
            timestamp: "2026-10-01T00:00:00Z".into(),
        }],
    );
    e.app_mut()
        .on_os_notification_clicked(noriba_gui::os_notify::CRASH_REPORT_TID);
    assert_eq!(
        e.app().window().test_opened_folders(),
        vec![noriba_gui::crash::default_reports_dir()],
        "the click opens the default reports dir (recorded, not opened)"
    );
}

impl E2e {
    fn top_modal_kind(&self) -> Option<&'static str> {
        self.app().modal_stack().last().map(|m| m.form.kind_name())
    }
    fn chord(&mut self, mods: u32, vk: u32) {
        let _keys = KeyState::set(mods);
        self.h.key_down(vk);
    }
    fn drag(&mut self, from: (i32, i32), to: (i32, i32)) {
        self.h.mouse(WM_LBUTTONDOWN, from.0, from.1, LBTN);
        self.h.mouse(WM_MOUSEMOVE, to.0, to.1, LBTN);
        self.h.mouse(WM_LBUTTONUP, to.0, to.1, 0);
    }
}

// ---- KEY-001 (Windows wiring) --------------------------------------------------

#[test]
fn ctrl_shift_shortcuts_from_wm_keydown_open_their_modal_once() {
    for (mods, vk, kind) in [
        (MOD_CTRL | MOD_SHIFT, VK_T, "ShellPicker"),
        (MOD_CTRL | MOD_SHIFT, VK_W, "CloseTerminal"),
        (MOD_CTRL | MOD_SHIFT, VK_N, "NewProject"),
        (MOD_CTRL, VK_OEM_COMMA, "TerminalSettings"),
    ] {
        let mut e = e2e();
        e.chord(mods, vk);
        assert_eq!(e.top_modal_kind(), Some(kind), "vk {vk:#x}");
        assert_eq!(e.app().modal_stack().len(), 1, "opened exactly once");
        assert!(e.outgoing().is_empty(), "nothing reaches the shell");
    }
}

#[test]
fn ctrl_shift_digit_and_arrow_switch_terminals_from_wm_keydown() {
    let mut e = e2e();
    let first = e.tid;
    let (second, _) = e.app_mut().test_seed_fake_session_inactive();
    e.app_mut().test_state_mut().active_terminal = Some(first);
    e.chord(MOD_CTRL | MOD_SHIFT, VK_2);
    assert_eq!(e.app().state().active_terminal, Some(second));
    e.chord(MOD_CTRL | MOD_SHIFT, VK_RIGHT);
    assert_eq!(e.app().state().active_terminal, Some(first), "wraps");
    assert!(e.outgoing().is_empty());
}

#[test]
fn ctrl_shift_down_previews_and_ctrl_key_up_commits_the_project_cycle() {
    let mut e = e2e();
    e.app_mut().test_state_mut().add_project("B".into());
    let start = e.app().state().active_project;
    e.chord(MOD_CTRL | MOD_SHIFT, VK_DOWN);
    let target = e.app().state().active_project;
    assert_ne!(target, start, "previewed");
    let committed_before = e.app().project_mru()[0];
    e.h.key_up(VK_CONTROL);
    assert_eq!(
        Some(e.app().project_mru()[0]),
        target,
        "committed MRU-first on Ctrl up"
    );
    assert_ne!(Some(committed_before), target);
}

#[test]
fn deactivation_mid_cycle_commits_the_project_cycle() {
    // #352: Alt-Tab (or a click on another app) takes activation while
    // Ctrl is held, so the Ctrl release goes to the other window.
    let mut e = e2e();
    e.app_mut().test_state_mut().add_project("B".into());
    let start = e.app().state().active_project;
    e.chord(MOD_CTRL | MOD_SHIFT, VK_DOWN);
    let target = e.app().state().active_project;
    assert_ne!(target, start, "previewed");
    assert_eq!(Some(e.app().project_mru()[0]), start, "not committed yet");
    e.h.send(WM_ACTIVATE, WA_INACTIVE as usize, 0);
    assert_eq!(
        Some(e.app().project_mru()[0]),
        target,
        "losing activation committed the MRU reorder"
    );
}

// ---- SIDEBAR-001 (Windows wiring) -----------------------------------------------

#[test]
fn ctrl_shift_b_toggles_the_sidebar_without_typing_ctrl_b() {
    // Posted + pumped so TranslateMessage generates the WM_CHAR (0x02 on
    // common layouts) that a physical Ctrl+Shift+B produces.
    let mut e = e2e();
    {
        let _keys = KeyState::set(MOD_CTRL | MOD_SHIFT);
        e.h.post_key_down(VK_B);
    }
    assert!(e.app().state().sidebar_collapsed);
    assert_eq!(e.outgoing(), b"", "no control character reaches the shell");
    {
        let _keys = KeyState::set(0);
        e.h.post_key_down(VK_A);
    }
    assert_eq!(e.outgoing(), b"a", "the next real key is not swallowed");
}

#[test]
fn ctrl_shift_e_leaks_nothing_to_the_shell() {
    let mut e = e2e();
    {
        let _keys = KeyState::set(MOD_CTRL | MOD_SHIFT);
        e.h.post_key_down(VK_E);
    }
    assert_eq!(e.outgoing(), b"", "no control character reaches the shell");
    {
        let _keys = KeyState::set(0);
        e.h.post_key_down(VK_A);
    }
    assert_eq!(e.outgoing(), b"a", "the next real key is not swallowed");
}

// ---- v0.5.10: Win32 repeat counts ------------------------------------------------

#[test]
fn repeat_count_sends_every_arrow() {
    let mut e = e2e();
    {
        let _keys = KeyState::set(0);
        e.h.key_down_repeat(VK_RIGHT, 3);
    }
    assert_eq!(e.outgoing(), b"\x1b[C\x1b[C\x1b[C", "one arrow per repeat");
}

#[test]
fn repeat_count_sends_every_char() {
    let mut e = e2e();
    e.h.char_repeat(u16::from(b'a'), 4);
    assert_eq!(e.outgoing(), b"aaaa");
}

#[test]
fn repeat_count_is_clamped_to_64() {
    let mut e = e2e();
    e.h.char_repeat(u16::from(b'a'), 1000);
    assert_eq!(e.outgoing(), b"a".repeat(usize::from(MAX_KEY_REPEAT)));
}

#[test]
fn shortcut_with_repeat_runs_once() {
    let mut e = e2e();
    {
        let _keys = KeyState::set(MOD_CTRL | MOD_SHIFT);
        e.h.key_down_repeat(VK_T, 3);
        // The WM_CHAR TranslateMessage derives carries the same count.
        e.h.char_repeat(0x14, 3);
    }
    assert_eq!(e.top_modal_kind(), Some("ShellPicker"));
    assert_eq!(e.app().modal_stack().len(), 1, "opened exactly once");
    assert!(e.outgoing().is_empty(), "nothing reaches the shell");
}

#[test]
fn swallowed_control_char_with_repeat_is_dropped_whole() {
    // Ctrl+Shift+B toggles the sidebar (no modal), so the repeated WM_CHAR
    // would reach the shell if only one of its units were dropped.
    let mut e = e2e();
    {
        let _keys = KeyState::set(MOD_CTRL | MOD_SHIFT);
        e.h.key_down_repeat(VK_B, 3);
        e.h.char_repeat(0x02, 3);
    }
    assert!(e.app().state().sidebar_collapsed, "toggled once");
    assert!(
        e.outgoing().is_empty(),
        "no control character reaches the shell"
    );
}

#[test]
fn sys_char_repeat_count_sends_every_meta_char() {
    // #12: a held Alt+key whose auto-repeats Windows coalesced into one
    // WM_SYSCHAR (repeat count in lParam bits 0-15, Alt in bit 29).
    let mut e = e2e();
    let _keys = KeyState::set(MOD_ALT);
    e.h.send(WM_SYSCHAR, usize::from(b'b'), 3 | (1 << 29));
    assert_eq!(e.outgoing(), b"\x1bb\x1bb\x1bb", "one Meta char per repeat");
}

#[test]
fn sys_char_repeat_count_is_clamped_to_64() {
    let mut e = e2e();
    let _keys = KeyState::set(MOD_ALT);
    e.h.send(WM_SYSCHAR, usize::from(b'b'), 1000 | (1 << 29));
    assert_eq!(e.outgoing(), b"\x1bb".repeat(usize::from(MAX_KEY_REPEAT)));
}

#[test]
fn a_repeated_sys_char_with_a_modal_open_is_dropped_whole() {
    let mut e = e2e();
    e.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    assert_eq!(e.top_modal_kind(), Some("NewProject"));
    let _keys = KeyState::set(MOD_ALT);
    e.h.send(WM_SYSCHAR, usize::from(b'b'), 3 | (1 << 29));
    assert!(e.outgoing().is_empty());
    let typed = e.app().modal_stack()[0]
        .text_field()
        .map(|tf| tf.text.clone());
    assert_eq!(typed.as_deref(), Some(""), "the modal types nothing either");
}

// ---- KEY-xxx: Alt keys reach the shell -----------------------------------------

#[test]
fn alt_keys_from_posted_wm_syskeydown_reach_the_shell_once() {
    // Posted + pumped so TranslateMessage generates the WM_SYSCHAR from the
    // real keyboard layout, as for a physical key press.
    let mut e = e2e();
    let _keys = KeyState::set(MOD_ALT);
    for (vk, expected) in [
        (VK_B, b"\x1bb".as_slice()),
        (VK_OEM_PERIOD, b"\x1b."),
        (VK_BACK, b"\x1b\x7f"),
        (VK_LEFT, b"\x1b[1;3D"),
    ] {
        let before = e.outgoing().len();
        e.h.post_sys_key_down(vk);
        assert_eq!(&e.outgoing()[before..], expected, "vk {vk:#x}");
    }
}

#[test]
fn alt_numpad_character_codes_send_nothing_while_alt_is_held() {
    // Alt+0233 style entry: with NumLock off the numpad digits arrive as
    // navigation VKs without the extended bit, with NumLock on as
    // VK_NUMPAD0..9. The composed character comes later as WM_CHAR.
    let mut e = e2e();
    let _keys = KeyState::set(MOD_ALT);
    let hwnd = e.h.hwnd();
    for vk in [
        VK_INSERT, VK_END, VK_DOWN, VK_NEXT, VK_LEFT, VK_CLEAR, VK_HOME,
    ] {
        e.h.post_sys_key_down_with(hwnd, vk, false);
    }
    for vk in [VK_NUMPAD0, VK_NUMPAD2, VK_NUMPAD3, VK_NUMPAD6] {
        e.h.post_sys_key_down_with(hwnd, vk, false);
    }
    assert!(e.outgoing().is_empty(), "{:?}", e.outgoing());
}

#[test]
fn alt_keys_in_a_native_modal_window_never_reach_the_shell() {
    let mut e = e2e();
    e.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    assert_eq!(e.top_modal_kind(), Some("NewProject"));
    e.app_mut().test_render_modal_surfaces();
    let modal = e
        .app()
        .window()
        .modal_surface_hwnd(0)
        .expect("modal window");
    let _keys = KeyState::set(MOD_ALT);
    e.h.post_sys_key_down_to(modal, VK_B);
    e.h.post_sys_key_down_to(modal, VK_BACK);
    e.h.sys_char_to(modal, u16::from(b'b'));
    assert!(e.outgoing().is_empty());
    assert_eq!(e.top_modal_kind(), Some("NewProject"));
    let typed = e.app().modal_stack()[0]
        .text_field()
        .map(|tf| tf.text.clone());
    assert_eq!(typed.as_deref(), Some(""), "Alt keys type nothing either");
}

// ---- CLIP-007 (Windows wiring) ----------------------------------------------------

#[test]
fn wm_char_and_an_ime_commit_clear_the_selection_and_reach_the_shell() {
    let mut e = e2e();
    let from = e.cell(0, 0);
    let to = e.cell(10, 1);
    e.feed(b"alpha\r\nbeta");
    e.drag(from, to);
    assert_eq!(e.app().selected_text().as_deref(), Some("alpha\nbeta"));
    e.h.text("x");
    assert_eq!(e.app().selected_text(), None);
    assert_eq!(e.outgoing(), b"x");

    e.drag(from, to);
    assert!(e.app().selected_text().is_some());
    let _ime = override_ime_reader_for_test(Box::new(FakeImeReader {
        result: Some("あ".into()),
        ..Default::default()
    }));
    e.h.send(WM_IME_COMPOSITION, 0, GCS_RESULTSTR.0 as isize);
    assert_eq!(e.app().selected_text(), None);
    assert_eq!(e.outgoing(), "xあ".as_bytes());
}

// ---- CLIP-033 / CLIP-034 -----------------------------------------------------------

#[test]
fn a_wm_mouse_drag_selection_is_copied_on_release() {
    let mut e = e2e_with(settings(true, false), Vec::new());
    let from = e.cell(0, 0);
    let to = e.cell(10, 1);
    e.feed(b"hello\r\nworld");
    assert!(e.app().window().write_clipboard_text("keep"));
    e.h.mouse(WM_LBUTTONDOWN, from.0, from.1, LBTN);
    e.h.mouse(WM_MOUSEMOVE, to.0, to.1, LBTN);
    assert_eq!(
        e.app().window().read_clipboard_text().as_deref(),
        Some("keep"),
        "not while dragging"
    );
    e.h.mouse(WM_LBUTTONUP, to.0, to.1, 0);
    assert_eq!(
        e.app().window().read_clipboard_text().as_deref(),
        Some("hello\nworld")
    );
}

#[test]
fn wm_double_and_triple_clicks_copy_the_word_and_the_line() {
    let mut e = e2e_with(settings(true, false), Vec::new());
    let p = e.cell(1, 0);
    e.feed(b"hello world");
    e.click(p);
    e.click(p);
    assert_eq!(
        e.app().window().read_clipboard_text().as_deref(),
        Some("hello")
    );
    e.click(p);
    assert_eq!(
        e.app().window().read_clipboard_text().as_deref(),
        Some("hello world")
    );
}

#[test]
fn a_bare_wm_click_leaves_the_clipboard_alone() {
    let mut e = e2e_with(settings(true, false), Vec::new());
    let p = e.cell(1, 0);
    e.feed(b"hello world");
    assert!(e.app().window().write_clipboard_text("keep"));
    e.click(p);
    assert_eq!(
        e.app().window().read_clipboard_text().as_deref(),
        Some("keep")
    );
}

// ---- CLIP-035 / CLIP-036 -----------------------------------------------------------

fn right_click(e: &mut E2e, (x, y): (i32, i32), mk_extra: u32) {
    e.h.mouse(WM_RBUTTONDOWN, x, y, RBTN | mk_extra);
    e.h.mouse(WM_RBUTTONUP, x, y, mk_extra);
}

#[test]
fn a_wm_right_click_pastes_the_clipboard() {
    let mut e = e2e_with(settings(false, true), Vec::new());
    assert!(e.app().window().write_clipboard_text("echo hi"));
    let p = e.cell(2, 1);
    right_click(&mut e, p, 0);
    assert_eq!(e.outgoing(), b"echo hi");
}

#[test]
fn a_wm_right_click_in_a_mouse_app_is_button_2_and_shift_right_pastes() {
    let mut e = e2e_with(settings(false, true), Vec::new());
    e.feed(b"\x1b[?1000h\x1b[?1006h");
    let p = e.cell(2, 1);
    right_click(&mut e, p, 0);
    let sent = e.outgoing();
    assert!(
        sent.starts_with(b"\x1b[<2;") && sent.ends_with(b"m"),
        "{sent:?}"
    );

    assert!(e.app().window().write_clipboard_text("pasted"));
    let before = e.outgoing().len();
    {
        let _keys = KeyState::set(MOD_SHIFT); // WM_RBUTTONDOWN reads modifiers() (GetKeyState)
        right_click(&mut e, p, MK_SHIFT.0);
    }
    assert_eq!(&e.outgoing()[before..], b"pasted");
}

// ---- MENU-013 ---------------------------------------------------------------------

#[test]
fn an_hdrop_reaches_the_pty_as_a_double_quoted_path() {
    let mut e = e2e();
    e.paint();
    let r = e.app().main_terminal_body_rect().expect("body rect");
    let s = e.app().present_scale();
    let pt = (
        ((r.x + r.width / 2.0) * s) as i32,
        ((r.y + r.height / 2.0) * s) as i32,
    );
    e.h.drop_files(&[r"C:\a b.txt"], pt);
    assert_eq!(e.outgoing(), b"\"C:\\a b.txt\"");
}

// ---- START-002 (Windows wiring) ------------------------------------------------------

#[test]
fn wm_close_and_sc_close_open_the_exit_modal_with_live_terminals() {
    let mut e = e2e();
    e.h.send(WM_CLOSE, 0, 0);
    assert_eq!(e.top_modal_kind(), Some("ExitApp"));
    assert_eq!(e.app().window().test_quit_requests(), 0);
    drop(e); // only one HandlerHarness may live on a thread

    // The title-bar X / system-menu Close path: our WM_SYSCOMMAND arm falls
    // through to DefWindowProcW, which sends WM_CLOSE synchronously.
    let mut e = e2e();
    e.h.send(WM_SYSCOMMAND, SC_CLOSE as usize, 0);
    assert_eq!(e.top_modal_kind(), Some("ExitApp"));
    assert_eq!(e.app().window().test_quit_requests(), 0);
}
