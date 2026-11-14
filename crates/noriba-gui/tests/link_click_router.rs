//! Issue #3 Task 8: Ctrl (Windows) / Cmd (macOS) + left click on a terminal
//! link, driven through the shared `InputRouter` against a headless test
//! `App` with a `FakePty` session. Runs on both OSes and exercises both
//! shortcut schemes on any host.
//!
//! Ordering note: every test lays out a frame (`Fixture::cell`) *before* it
//! feeds text, because the first frame resizes the session to the layout.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use noriba_gui::app::{App, CursorShape, InputHost, InputRouter};
use noriba_gui::shortcut::ShortcutScheme;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::modal::ModalForm;
use noriba_gui::window::{MOD_CMD, MOD_CTRL, MOD_SHIFT, MouseButton};
use noriba_pty::FakePty;

struct QuietHost;

impl InputHost for QuietHost {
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

struct Fixture {
    app: App,
    router: InputRouter,
    host: QuietHost,
    fake: Arc<Mutex<FakePty>>,
    tid: TerminalId,
    /// The scheme's primary modifier (`MOD_CTRL` / `MOD_CMD`).
    primary: u32,
    /// Bytes of `outgoing` before this offset are ignored (`clear_outgoing`).
    mark: usize,
}

const SCHEMES: [ShortcutScheme; 2] = [ShortcutScheme::Windows, ShortcutScheme::Mac];

fn fixture(scheme: ShortcutScheme) -> Fixture {
    let mut app = App::new_test_app().expect("test app");
    let (tid, fake) = app.test_seed_fake_session();
    Fixture {
        app,
        router: InputRouter::with_scheme(scheme),
        host: QuietHost,
        fake,
        tid,
        primary: match scheme {
            ShortcutScheme::Windows => MOD_CTRL,
            ShortcutScheme::Mac => MOD_CMD,
        },
        mark: 0,
    }
}

impl Fixture {
    fn outgoing(&self) -> Vec<u8> {
        self.fake.lock().unwrap().outgoing()[self.mark..].to_vec()
    }
    fn clear_outgoing(&mut self) {
        self.mark = self.fake.lock().unwrap().outgoing().len();
    }
    fn feed(&mut self, bytes: &[u8]) {
        self.fake.lock().unwrap().push_incoming(bytes);
        self.app.test_pump_all_sessions();
    }
    fn cell(&mut self, col: u16, row: u16) -> (i32, i32) {
        self.router.render_frame(&mut self.app, &mut self.host);
        self.app
            .test_cell_center_px(col, row)
            .expect("main terminal laid out")
    }
    fn hover(&mut self, (x, y): (i32, i32), mods: u32) {
        self.router
            .on_mouse_move(&mut self.app, &mut self.host, x, y, 0, mods);
    }
    fn click(&mut self, (x, y): (i32, i32), mods: u32) {
        self.router
            .on_mouse_down(&mut self.app, &mut self.host, MouseButton::Left, x, y, mods);
        self.router
            .on_mouse_up(&mut self.app, &mut self.host, MouseButton::Left, x, y);
    }
    /// The URL of the page open in this terminal's browser pane, if any.
    fn browser_url(&self) -> Option<String> {
        self.app
            .state()
            .browser
            .get(self.tid)
            .map(|b| b.url.as_str().to_owned())
    }
    fn open_external_target(&self) -> Option<String> {
        self.app.modal_stack().iter().find_map(|m| match &m.form {
            ModalForm::OpenExternal { target, .. } => Some(target.clone()),
            _ => None,
        })
    }
}

/// `ESC [ < ... M` (press) followed by `ESC [ < ... m` (release).
fn is_sgr_press_and_release(bytes: &[u8]) -> bool {
    let s = String::from_utf8_lossy(bytes);
    s.starts_with("\x1b[<") && s.contains('M') && s.ends_with('m')
}

#[test]
fn ctrl_click_on_a_url_opens_it_in_noriba_and_does_not_select() {
    for scheme in SCHEMES {
        let mut f = fixture(scheme);
        let at = f.cell(6, 0);
        f.feed(b"see https://a.example/x");
        f.click(at, f.primary);
        // #169: the default destination is noriba's own browser, no prompt.
        assert_eq!(
            f.browser_url().as_deref(),
            Some("https://a.example/x"),
            "{scheme:?}"
        );
        assert_eq!(f.open_external_target(), None, "{scheme:?}");
        assert_eq!(f.app.selected_text(), None, "{scheme:?}");
        assert!(f.outgoing().is_empty(), "{scheme:?}");
    }
}

#[test]
fn shift_ctrl_click_on_a_url_asks_before_the_os_browser_and_does_not_select() {
    for scheme in SCHEMES {
        let mut f = fixture(scheme);
        let at = f.cell(6, 0);
        f.feed(b"see https://a.example/x");
        f.click(at, f.primary | MOD_SHIFT);
        assert_eq!(f.browser_url(), None, "{scheme:?}");
        assert_eq!(
            f.open_external_target().as_deref(),
            Some("https://a.example/x"),
            "{scheme:?}"
        );
        assert_eq!(f.app.selected_text(), None, "{scheme:?}");
        assert!(f.outgoing().is_empty(), "{scheme:?}");
    }
}

#[test]
fn ctrl_click_on_a_link_keeps_an_existing_selection() {
    for scheme in SCHEMES {
        let mut f = fixture(scheme);
        let from = f.cell(0, 0);
        let to = f.cell(2, 0);
        let url = f.cell(6, 1);
        f.feed(b"alpha\r\nsee https://a.example/x");
        f.router.on_mouse_down(
            &mut f.app,
            &mut f.host,
            MouseButton::Left,
            from.0,
            from.1,
            0,
        );
        f.router.on_mouse_move(
            &mut f.app,
            &mut f.host,
            to.0,
            to.1,
            noriba_gui::window::MB_LEFT,
            0,
        );
        f.router
            .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, to.0, to.1);
        let before = f.app.selected_text();
        assert!(before.is_some(), "{scheme:?}");
        f.click(url, f.primary);
        assert!(f.browser_url().is_some(), "{scheme:?}");
        assert_eq!(f.app.selected_text(), before, "{scheme:?}");
    }
}

#[test]
fn plain_click_on_a_url_does_nothing_new() {
    for scheme in SCHEMES {
        let mut f = fixture(scheme);
        let at = f.cell(6, 0);
        f.feed(b"see https://a.example/x");
        f.click(at, 0);
        assert!(f.app.modal_stack().is_empty(), "{scheme:?}");
        assert_eq!(f.app.selected_text(), None, "{scheme:?}");
        assert!(f.outgoing().is_empty(), "{scheme:?}");
    }
}

#[test]
fn tracking_mode_click_on_a_confirmed_path_opens_and_sends_nothing_to_the_pty() {
    for scheme in SCHEMES {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), "# a\n").unwrap();
        let mut f = fixture(scheme);
        f.app
            .test_set_terminal_cwd(f.tid, dir.path().to_str().unwrap());
        let at = f.cell(5, 0);
        f.feed(b"\x1b[?1000h\x1b[?1006hopen a.md now");
        f.clear_outgoing();
        f.hover(at, f.primary);
        f.app.test_wait_link_probes();
        f.click(at, f.primary);
        f.app.test_wait_link_probes();
        let v = f.app.state().viewer.get(f.tid).expect("the viewer opened");
        let want = noriba_viewer::link::canonical_link_path(&dir.path().join("a.md"));
        assert_eq!(Some(v.path.clone()), want, "{scheme:?}");
        assert!(
            f.outgoing().is_empty(),
            "{scheme:?}: nothing of the click reaches the app: {:?}",
            String::from_utf8_lossy(&f.outgoing())
        );
    }
}

#[test]
fn tracking_mode_click_on_an_unconfirmed_path_goes_to_the_pty() {
    for scheme in SCHEMES {
        let dir = tempfile::tempdir().unwrap();
        let mut f = fixture(scheme);
        f.app
            .test_set_terminal_cwd(f.tid, dir.path().to_str().unwrap());
        let ver = f.cell(1, 0);
        let foo = f.cell(6, 0);
        f.feed(b"\x1b[?1000h\x1b[?1006hv1.2 foo.bar");
        for at in [ver, foo] {
            f.clear_outgoing();
            f.hover(at, f.primary);
            f.app.test_wait_link_probes();
            f.click(at, f.primary);
            f.app.test_wait_link_probes();
            assert!(
                is_sgr_press_and_release(&f.outgoing()),
                "{scheme:?}: {:?}",
                String::from_utf8_lossy(&f.outgoing())
            );
            assert!(f.app.modal_stack().is_empty(), "{scheme:?}");
            assert!(f.app.state().viewer.get(f.tid).is_none(), "{scheme:?}");
        }
    }
}

#[test]
fn an_unresolvable_relative_path_is_no_link() {
    for scheme in SCHEMES {
        let mut f = fixture(scheme);
        f.app.state_mut().find_terminal_mut(f.tid).unwrap().cwd = None;
        let at = f.cell(5, 0);
        f.feed(b"open a.md now");
        f.hover(at, f.primary);
        assert_eq!(f.app.test_link_hover_spans(), None, "{scheme:?}");
        // Under mouse tracking the click is the app's.
        f.feed(b"\x1b[?1000h\x1b[?1006h");
        f.clear_outgoing();
        f.click(at, f.primary);
        assert!(
            is_sgr_press_and_release(&f.outgoing()),
            "{scheme:?}: {:?}",
            String::from_utf8_lossy(&f.outgoing())
        );
    }
}

#[test]
fn a_refused_url_is_no_link() {
    for scheme in SCHEMES {
        let mut f = fixture(scheme);
        let at = f.cell(6, 0);
        f.feed(b"see https://user@a.example/x");
        f.hover(at, f.primary);
        assert_eq!(f.app.test_link_hover_spans(), None, "{scheme:?}");
        f.feed(b"\x1b[?1000h\x1b[?1006h");
        f.clear_outgoing();
        f.click(at, f.primary);
        assert!(f.app.modal_stack().is_empty(), "{scheme:?}");
        assert!(is_sgr_press_and_release(&f.outgoing()), "{scheme:?}");
    }
}

#[test]
fn tracking_mode_click_on_a_url_is_taken_without_a_hover() {
    for scheme in SCHEMES {
        let mut f = fixture(scheme);
        let at = f.cell(6, 0);
        f.feed(b"\x1b[?1000h\x1b[?1006hsee https://a.example/x");
        f.clear_outgoing();
        f.click(at, f.primary);
        assert!(f.browser_url().is_some(), "{scheme:?}");
        assert!(f.outgoing().is_empty(), "{scheme:?}");
    }
}

#[test]
fn tracking_mode_ctrl_click_off_a_link_still_reaches_the_app() {
    for scheme in SCHEMES {
        let mut f = fixture(scheme);
        let blank = f.cell(30, 2);
        f.feed(b"\x1b[?1000h\x1b[?1006hsee https://a.example/x");
        f.clear_outgoing();
        f.click(blank, f.primary);
        assert!(
            is_sgr_press_and_release(&f.outgoing()),
            "{scheme:?}: {:?}",
            String::from_utf8_lossy(&f.outgoing())
        );
        assert!(f.app.modal_stack().is_empty(), "{scheme:?}");
    }
}

#[test]
fn remote_terminal_links_are_ignored() {
    for scheme in SCHEMES {
        let mut f = fixture(scheme);
        // Where the local grid put cell (6, 0); the remote screen takes the
        // same body.
        let at = f.cell(6, 0);
        let pid = f.app.state().active_project.expect("a project");
        f.app
            .test_seed_remote_terminal(pid, 80, 24, b"see https://a.example/x");
        f.router.render_frame(&mut f.app, &mut f.host);
        f.hover(at, f.primary);
        f.click(at, f.primary);
        assert!(f.app.modal_stack().is_empty(), "{scheme:?}");
        assert!(f.outgoing().is_empty(), "{scheme:?}");
    }
}

/// The real `wnd_proc` -> `Runner` path: a Ctrl `WM_KEYDOWN` / `WM_KEYUP`
/// over a still pointer shows and drops the link hover.
#[cfg(target_os = "windows")]
mod wnd_proc {
    use noriba_config::settings::SettingsState;
    use noriba_gui::app::App;
    use noriba_gui::window::test_synth::{HandlerHarness, KeyState, install_handler_for_test};
    use noriba_gui::window::{MOD_ALT, MOD_CTRL, Runner, Window};
    use windows::Win32::System::SystemServices::MK_LBUTTON;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetCapture;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursor, IDC_HAND, LoadCursorW, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
        WM_SYSKEYUP,
    };

    const VK_CONTROL: u32 = 0x11;
    /// `WM_MOUSELEAVE` (winuser.h); windows-rs puts it in `UI::Controls`.
    const WM_MOUSELEAVE: u32 = 0x02A3;

    /// A real-proc `Runner` showing a URL on row 0, and the pixel centre of
    /// a cell on it.
    fn fixture() -> (HandlerHarness<Runner>, (i32, i32)) {
        let window = Window::create_test_with_real_proc().expect("real-proc test window");
        let mut app =
            App::new_test_app_on(window, SettingsState::default(), Vec::new()).expect("test app");
        let (_tid, fake) = app.test_seed_fake_session();
        let mut h = install_handler_for_test(window, Runner::new(app));
        h.send(WM_PAINT, 0, 0);
        fake.lock()
            .unwrap()
            .push_incoming(b"see https://a.example/x");
        h.handler_mut().app_mut().test_pump_all_sessions();
        let at = h
            .handler()
            .app()
            .test_cell_center_px(6, 0)
            .expect("laid out");
        (h, at)
    }

    fn spans(h: &HandlerHarness<Runner>) -> Option<Vec<(u16, u16, u16)>> {
        h.handler().app().test_link_hover_spans()
    }

    fn hand_shown() -> bool {
        // SAFETY: plain cursor queries on this thread.
        unsafe { GetCursor() == LoadCursorW(None, IDC_HAND).expect("IDC_HAND") }
    }

    #[test]
    fn a_ctrl_key_down_and_up_over_a_still_pointer_hover_and_unhover_the_link() {
        let (mut h, (x, y)) = fixture();
        h.mouse(WM_MOUSEMOVE, x, y, 0);
        assert_eq!(spans(&h), None);
        {
            let _keys = KeyState::set(MOD_CTRL);
            h.key_down(VK_CONTROL);
            assert_eq!(spans(&h), Some(vec![(0, 4, 22)]));
            assert!(hand_shown(), "the hand cursor is set");
        }
        h.key_up(VK_CONTROL);
        assert_eq!(spans(&h), None);
        assert!(!hand_shown());
    }

    #[test]
    fn after_the_pointer_leaves_a_ctrl_press_hovers_nothing() {
        let (mut h, (x, y)) = fixture();
        h.mouse(WM_MOUSEMOVE, x, y, 0);
        h.send(WM_MOUSELEAVE, 0, 0);
        let _keys = KeyState::set(MOD_CTRL);
        h.key_down(VK_CONTROL);
        assert_eq!(spans(&h), None);
        assert!(!hand_shown());
        // Phase A does not bring it back either.
        h.send(WM_PAINT, 0, 0);
        assert_eq!(spans(&h), None);
        assert!(!hand_shown());
    }

    #[test]
    fn a_main_window_move_arms_the_leave_and_a_drag_capture_defers_it() {
        let (mut h, (x, y)) = fixture();
        let window = h.window();
        assert!(!window.test_mouse_leave_armed());
        h.mouse(WM_MOUSEMOVE, x, y, 0);
        assert!(window.test_mouse_leave_armed(), "a move arms the leave");
        h.send(WM_MOUSELEAVE, 0, 0);
        assert!(!window.test_mouse_leave_armed(), "the leave ends it");
        h.mouse(WM_MOUSEMOVE, x, y, 0);
        assert!(window.test_mouse_leave_armed(), "the next move re-arms");
        // A press takes the capture: the leave SetCapture causes is dropped
        // (the drag keeps its hover), and the release arms again.
        h.mouse(WM_LBUTTONDOWN, x, y, MK_LBUTTON.0);
        // SAFETY: plain capture query on this thread.
        assert_eq!(unsafe { GetCapture() }, h.hwnd(), "the press captured");
        let hovered = h.handler().app().hover_widget();
        assert!(hovered.is_some());
        h.send(WM_MOUSELEAVE, 0, 0);
        assert_eq!(h.handler().app().hover_widget(), hovered, "leave dropped");
        h.mouse(WM_MOUSEMOVE, x + 1, y, MK_LBUTTON.0);
        assert!(!window.test_mouse_leave_armed(), "no arm while captured");
        h.mouse(WM_LBUTTONUP, x + 1, y, 0);
        assert!(window.test_mouse_leave_armed(), "the release re-arms");
    }

    #[test]
    fn a_ctrl_release_as_wm_syskeyup_drops_the_hover() {
        let (mut h, (x, y)) = fixture();
        h.mouse(WM_MOUSEMOVE, x, y, 0);
        {
            let _keys = KeyState::set(MOD_CTRL | MOD_ALT);
            h.key_down(VK_CONTROL);
            assert!(spans(&h).is_some());
        }
        let _keys = KeyState::set(MOD_ALT);
        h.send(WM_SYSKEYUP, VK_CONTROL as usize, 0);
        assert_eq!(spans(&h), None);
        assert!(!hand_shown());
    }
}
