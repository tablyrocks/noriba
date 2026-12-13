//! v0.4.19 native modal windows end to end: OS messages sent to the real
//! modal window go through the real `wnd_proc` into the real `Runner` ->
//! `InputRouter` -> `App`, exactly like the main window's. The windows are
//! hidden no-activate test windows; the shell is a FakePty.
#![cfg(target_os = "windows")]

use std::sync::{Arc, Mutex};

use noriba_config::settings::{ClipboardSettings, SettingsState};
use noriba_gui::app::App;
use noriba_gui::state::modal::{Modal, ModalForm, ModalPresentation};
use noriba_gui::widget_id::WidgetId;
use noriba_gui::window::test_synth::{
    FakeImeReader, HandlerHarness, KeyState, install_handler_for_test,
};
use noriba_gui::window::{MOD_CTRL, MOD_SHIFT, Runner, Window, override_ime_reader_for_test};
use noriba_pty::FakePty;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_RBUTTON};
use windows::Win32::UI::Input::Ime::{GCS_COMPSTR, GCS_RESULTSTR};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{
    IsWindow, SC_CLOSE, WM_ACTIVATE, WM_CHAR, WM_CLOSE, WM_DPICHANGED, WM_IME_COMPOSITION,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SYSCOMMAND,
};

const LBTN: u32 = MK_LBUTTON.0;
const RBTN: u32 = MK_RBUTTON.0;
const VK_ESCAPE: usize = 0x1B;
const VK_N: u32 = 0x4E;
const WA_INACTIVE: usize = 0;
const WA_ACTIVE: usize = 1;

struct Fixture {
    h: HandlerHarness<Runner>,
    fake: Arc<Mutex<FakePty>>,
}

fn fixture_with(clipboard: ClipboardSettings) -> Fixture {
    let window = Window::create_test_with_real_proc().expect("real-proc test window");
    let settings = SettingsState {
        clipboard,
        ..SettingsState::default()
    };
    let mut app = App::new_test_app_on(window, settings, Vec::new()).expect("test app");
    let (_tid, fake) = app.test_seed_fake_session();
    let h = install_handler_for_test(window, Runner::new(app));
    Fixture { h, fake }
}

fn fixture() -> Fixture {
    fixture_with(ClipboardSettings {
        copy_on_select: false,
        right_click_paste: false,
    })
}

impl Fixture {
    fn app(&self) -> &App {
        self.h.handler().app()
    }
    fn app_mut(&mut self) -> &mut App {
        self.h.handler_mut().app_mut()
    }
    fn main(&self) -> HWND {
        self.h.hwnd()
    }
    fn chord(&mut self, mods: u32, vk: u32) {
        let _keys = KeyState::set(mods);
        self.h.key_down(vk);
    }
    fn modal(&self) -> HWND {
        self.app()
            .window()
            .modal_surface_hwnd(0)
            .expect("a native modal window")
    }
    /// The modal window's `WM_PAINT`: lays the form out in its own client
    /// area and builds the hit map input is tested against.
    fn paint_modal(&mut self) {
        let modal = self.modal();
        self.h.send_to(modal, WM_PAINT, 0, 0);
    }
    /// The main window's `WM_PAINT`, which also finishes a closing modal.
    fn paint_main(&mut self) {
        self.h.send(WM_PAINT, 0, 0);
    }
    fn center_of(&self, widget: &WidgetId) -> (i32, i32) {
        self.app()
            .test_modal_widget_center_px(widget)
            .unwrap_or_else(|| panic!("no hit region for {widget:?} in the modal window"))
    }
    fn click_modal(&mut self, (x, y): (i32, i32)) {
        let modal = self.modal();
        self.h.mouse_to(modal, WM_LBUTTONDOWN, x, y, LBTN);
        self.h.mouse_to(modal, WM_LBUTTONUP, x, y, 0);
    }
    fn outgoing(&self) -> Vec<u8> {
        self.fake.lock().unwrap().outgoing().to_vec()
    }
    fn text_field(&self) -> String {
        self.app()
            .modal()
            .and_then(|m| m.text_field())
            .map(|tf| tf.text.clone())
            .expect("a modal text field")
    }
    fn open_terminal_settings(&mut self) {
        let fonts: Vec<String> = (0..12).map(|i| format!("Font {i:02}")).collect();
        let terminal = self.app().settings().terminal.clone();
        self.app_mut()
            .push_modal(Modal::terminal_settings(&terminal, false, Arc::new(fonts)));
        self.paint_modal();
    }
    /// #375: a Settings modal on its Network tab holding `n` saved names.
    fn open_network_tab(&mut self, n: usize) {
        let terminal = self.app().settings().terminal.clone();
        let fonts = Arc::new(vec!["Font 00".to_string()]);
        let modal = Modal::terminal_settings(&terminal, false, fonts).with_network(
            noriba_config::network::NetworkSettings {
                peers: (0..n).map(|i| format!("pc-{i}")).collect(),
                lookup_port: noriba_config::network::DEFAULT_LOOKUP_PORT,
            },
        );
        self.app_mut().push_modal(modal);
        self.app_mut().test_with_top_settings_state(|s| {
            s.set_tab(noriba_gui::state::modal::terminal_settings::SettingsTab::Network)
        });
        self.paint_modal();
    }
    fn settings_state(
        &self,
    ) -> &noriba_gui::state::modal::terminal_settings::TerminalSettingsState {
        match &self.app().modal().expect("modal").form {
            ModalForm::TerminalSettings(state) => state,
            _ => panic!("Terminal Settings expected"),
        }
    }
}

fn enabled(hwnd: HWND) -> bool {
    unsafe { IsWindowEnabled(hwnd).as_bool() }
}

fn alive(hwnd: HWND) -> bool {
    unsafe { IsWindow(Some(hwnd)).as_bool() }
}

#[test]
fn a_shortcut_opens_the_modal_in_its_own_window_and_disables_the_main_one() {
    let mut f = fixture();
    f.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    // Created after the WM_KEYDOWN dispatch returned, not inside it.
    assert_eq!(f.app().window().modal_surface_count(), 1);
    assert!(f.app().modal_is_native());
    assert!(!enabled(f.main()));

    f.paint_main();
    assert_eq!(
        f.app().state().modal_presentation,
        ModalPresentation::NativeWindow
    );
    assert_eq!(
        f.app().test_widget_rect_px(&WidgetId::ModalFrame),
        None,
        "the main window no longer lays out or draws the modal"
    );
    assert_eq!(f.app().test_widget_rect_px(&WidgetId::ModalScrim), None);
}

#[test]
fn typing_in_the_modal_window_reaches_its_text_field_including_surrogate_pairs() {
    let mut f = fixture();
    f.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    let modal = f.modal();
    for unit in "ab😀".encode_utf16() {
        f.h.send_to(modal, WM_CHAR, unit as usize, 1);
    }
    assert_eq!(f.text_field(), "ab😀");
    assert!(f.outgoing().is_empty(), "nothing reached the shell");
}

#[test]
fn escape_in_the_modal_window_closes_it_and_re_enables_the_main_window() {
    let mut f = fixture();
    f.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    let modal = f.modal();
    f.h.send_to(modal, WM_KEYDOWN, VK_ESCAPE, 1);
    f.paint_main();
    assert!(f.app().modal_stack().is_empty());
    assert!(!alive(modal), "the window is destroyed");
    assert!(enabled(f.main()));
    assert_eq!(f.app().window().modal_surface_count(), 0);
}

#[test]
fn the_close_box_cancels_the_modal() {
    let mut f = fixture();
    f.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    let modal = f.modal();
    // ✕ and the system menu's Close: DefWindowProc turns SC_CLOSE into WM_CLOSE.
    f.h.send_to(modal, WM_SYSCOMMAND, SC_CLOSE as usize, 0);
    f.paint_main();
    assert!(f.app().modal_stack().is_empty());
    assert!(!alive(modal));
    assert!(enabled(f.main()));
}

#[test]
fn a_main_window_close_request_is_ignored_while_the_modal_is_open() {
    let mut f = fixture();
    f.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    f.h.send(WM_CLOSE, 0, 0);
    assert_eq!(f.app().modal_stack().len(), 1);
    assert_eq!(f.app().window().test_quit_requests(), 0);
}

#[test]
fn clicking_the_create_button_in_the_modal_window_creates_the_project() {
    let mut f = fixture();
    let before = f.app().state().projects.len();
    f.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    let modal = f.modal();
    for unit in "Native".encode_utf16() {
        f.h.send_to(modal, WM_CHAR, unit as usize, 1);
    }
    f.paint_modal();
    let create = f.center_of(&WidgetId::ModalPrimaryButton);
    f.click_modal(create);
    f.paint_main();
    assert!(f.app().modal_stack().is_empty());
    assert_eq!(f.app().state().projects.len(), before + 1);
    assert!(f.app().state().projects.iter().any(|p| p.name == "Native"));
}

#[test]
fn the_wheel_scrolls_the_list_under_the_pointer_in_terminal_settings() {
    let mut f = fixture();
    f.open_terminal_settings();
    let modal = f.modal();
    let font_top = f.settings_state().font_list_scroll_top;
    let scheme_top = f.settings_state().scheme_list_scroll_top;

    let (sx, sy) = f.center_of(&WidgetId::TerminalSettingsColorSchemeList);
    f.h.wheel_to(modal, -120, sx, sy, 0);
    assert_eq!(f.settings_state().scheme_list_scroll_top, scheme_top + 1);
    assert_eq!(f.settings_state().font_list_scroll_top, font_top);

    f.paint_modal();
    let (fx, fy) = f.center_of(&WidgetId::TerminalSettingsFontList);
    f.h.wheel_to(modal, -120, fx, fy, 0);
    assert_eq!(f.settings_state().font_list_scroll_top, font_top + 1);
}

#[test]
fn the_font_list_scrollbar_can_be_dragged_in_the_modal_window() {
    let mut f = fixture();
    f.open_terminal_settings();
    let modal = f.modal();
    let (x, y) = f.center_of(&WidgetId::TerminalSettingsFontScrollbar);
    let top = f.settings_state().font_list_scroll_top;
    f.h.mouse_to(modal, WM_LBUTTONDOWN, x, y, LBTN);
    assert!(f.app().is_font_scrollbar_dragging());
    f.h.mouse_to(modal, WM_MOUSEMOVE, x, y + 60, LBTN);
    assert!(f.settings_state().font_list_scroll_top > top);
    f.h.mouse_to(modal, WM_LBUTTONUP, x, y + 60, 0);
    assert!(!f.app().is_font_scrollbar_dragging());
}

#[test]
fn right_clicks_inside_the_modal_window_neither_close_paste_nor_toggle() {
    let mut f = fixture_with(ClipboardSettings {
        copy_on_select: true,
        right_click_paste: true,
    });
    assert!(f.app().window().write_clipboard_text("echo hi"));
    f.open_terminal_settings();
    let modal = f.modal();
    let toggle = f.center_of(&WidgetId::TerminalSettingsCopyOnSelect);
    for (x, y) in [(4, 4), toggle] {
        f.h.mouse_to(modal, WM_RBUTTONDOWN, x, y, RBTN);
        f.h.mouse_to(modal, WM_RBUTTONUP, x, y, 0);
    }
    f.paint_main();
    assert_eq!(f.app().modal_stack().len(), 1, "the modal stays open");
    assert!(f.settings_state().copy_on_select, "the toggle is unchanged");
    assert!(f.settings_state().right_click_paste);
    assert!(f.outgoing().is_empty(), "no paste reached the shell");
}

#[test]
fn a_left_click_on_no_control_of_the_modal_window_never_reaches_the_terminal() {
    let mut f = fixture();
    // A mouse-tracking app would receive any click that fell through.
    f.fake
        .lock()
        .unwrap()
        .push_incoming(b"\x1b[?1000h\x1b[?1006h");
    f.paint_main();
    f.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    let modal = f.modal();
    // Before the modal window's first paint its hit map is still empty.
    f.h.mouse_to(modal, WM_LBUTTONDOWN, 20, 20, LBTN);
    f.h.mouse_to(modal, WM_LBUTTONUP, 20, 20, 0);
    // After it, a corner outside the frame's rounded hit rect.
    f.paint_modal();
    f.h.mouse_to(modal, WM_LBUTTONDOWN, 0, 0, LBTN);
    f.h.mouse_to(modal, WM_MOUSEMOVE, 1, 1, LBTN);
    f.h.mouse_to(modal, WM_LBUTTONUP, 1, 1, 0);
    assert!(f.outgoing().is_empty(), "nothing reached the mouse app");
    assert_eq!(f.app().selected_text(), None, "no terminal selection");
    assert_eq!(f.app().modal_stack().len(), 1);
}

#[test]
fn dropping_the_app_destroys_its_modal_windows() {
    let window = Window::create_test().expect("test window");
    let mut app =
        App::new_test_app_on(window, SettingsState::default(), Vec::new()).expect("test app");
    app.push_modal(Modal::new_project());
    let modal = window.modal_surface_hwnd(0).expect("modal window");
    drop(app);
    assert!(!alive(modal));
    assert!(enabled(window.hwnd()));
    assert_eq!(window.modal_surface_count(), 0);
}

#[test]
fn ime_composition_in_the_modal_window_is_shown_in_its_text_field() {
    let mut f = fixture();
    f.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    let modal = f.modal();
    {
        let _ime = override_ime_reader_for_test(Box::new(FakeImeReader {
            comp: Some("にほん".into()),
            cursor: 3,
            ..Default::default()
        }));
        f.h.send_to(modal, WM_IME_COMPOSITION, 0, GCS_COMPSTR.0 as isize);
    }
    let preedit = f
        .app()
        .modal()
        .and_then(|m| m.text_field())
        .and_then(|tf| tf.ime.as_ref())
        .map(|ime| ime.text.clone());
    assert_eq!(preedit.as_deref(), Some("にほん"));
    {
        let _ime = override_ime_reader_for_test(Box::new(FakeImeReader {
            result: Some("日本".into()),
            ..Default::default()
        }));
        f.h.send_to(modal, WM_IME_COMPOSITION, 0, GCS_RESULTSTR.0 as isize);
    }
    assert_eq!(f.text_field(), "日本");
    assert!(f.outgoing().is_empty());
}

#[test]
fn focus_moving_to_the_modal_window_keeps_the_app_focused() {
    let mut f = fixture();
    f.h.send(WM_ACTIVATE, WA_ACTIVE, 0);
    f.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    let modal = f.modal();
    f.h.send(WM_ACTIVATE, WA_INACTIVE, modal.0 as isize);
    assert!(f.app().state().window_state.focused);

    // The user switched to another application from the modal.
    f.h.send_to(modal, WM_ACTIVATE, WA_INACTIVE, 0);
    assert!(!f.app().state().window_state.focused);
    f.h.send_to(modal, WM_ACTIVATE, WA_ACTIVE, 0);
    assert!(f.app().state().window_state.focused);
}

#[test]
fn a_dpi_change_of_the_modal_window_rescales_its_input() {
    let mut f = fixture();
    f.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    let modal = f.modal();
    let suggested = RECT {
        left: 0,
        top: 0,
        right: 900,
        bottom: 400,
    };
    f.h.send_to(
        modal,
        WM_DPICHANGED,
        144 | (144 << 16),
        &suggested as *const RECT as isize,
    );
    assert_eq!(f.app().window().modal_surface_scale(), Some(1.5));
    assert_eq!(f.app().input_scale(), 1.5);

    f.paint_modal();
    let create = f.center_of(&WidgetId::ModalSecondaryButton);
    f.click_modal(create);
    f.paint_main();
    assert!(
        f.app().modal_stack().is_empty(),
        "a click at the 150% position hits the Cancel button"
    );
}

#[test]
fn a_failed_modal_window_falls_back_to_drawing_inline() {
    let mut f = fixture();
    Window::test_fail_next_modal_surface();
    f.chord(MOD_CTRL | MOD_SHIFT, VK_N);
    assert_eq!(f.app().modal_stack().len(), 1, "the modal still opens");
    assert_eq!(f.app().window().modal_surface_count(), 0);
    assert!(!f.app().modal_is_native());
    assert!(enabled(f.main()), "the inline modal needs the main window");

    f.paint_main();
    assert_eq!(
        f.app().state().modal_presentation,
        ModalPresentation::Inline
    );
    let frame = f
        .app()
        .test_widget_rect_px(&WidgetId::ModalFrame)
        .expect("the modal is laid out in the main window");
    // Input goes to the main window, as before v0.4.19.
    let (x, y) = ((frame.0 + frame.2) / 2, frame.1 + 4);
    f.h.mouse(WM_LBUTTONDOWN, x, y, LBTN);
    f.h.mouse(WM_LBUTTONUP, x, y, 0);
    assert_eq!(f.app().modal_stack().len(), 1);
    f.h.text("x");
    assert_eq!(f.text_field(), "x");
}

#[test]
fn the_wheel_scrolls_the_network_peer_list_and_clamps() {
    let mut f = fixture();
    f.open_network_tab(12);
    let modal = f.modal();
    let (x, y) = f.center_of(&WidgetId::ModalNetworkPeerList);
    assert_eq!(f.settings_state().network.scroll_top, 0);
    f.h.wheel_to(modal, -120, x, y, 0);
    assert_eq!(
        f.settings_state().network.scroll_top,
        1,
        "one notch down scrolls one row"
    );
    for _ in 0..10 {
        f.h.wheel_to(modal, -120, x, y, 0);
    }
    assert_eq!(
        f.settings_state().network.scroll_top,
        4,
        "12 names, 8 shown: clamps at 4"
    );
    for _ in 0..10 {
        f.h.wheel_to(modal, 120, x, y, 0);
    }
    assert_eq!(f.settings_state().network.scroll_top, 0, "and at the top");
}

#[test]
fn the_network_peer_list_scrollbar_can_be_dragged_in_the_modal_window() {
    let mut f = fixture();
    f.open_network_tab(12);
    let modal = f.modal();
    let (x, y) = f.center_of(&WidgetId::ModalNetworkScrollbar);
    f.h.mouse_to(modal, WM_LBUTTONDOWN, x, y, LBTN);
    assert!(f.app().is_network_scrollbar_dragging());
    f.h.mouse_to(modal, WM_MOUSEMOVE, x, y + 300, LBTN);
    assert_eq!(
        f.settings_state().network.scroll_top,
        4,
        "dragged to the end"
    );
    f.h.mouse_to(modal, WM_LBUTTONUP, x, y + 300, 0);
    assert!(!f.app().is_network_scrollbar_dragging());
}

#[test]
fn clicking_the_x_of_a_scrolled_network_row_in_the_modal_window_removes_that_row() {
    let mut f = fixture();
    f.open_network_tab(12);
    let modal = f.modal();
    let (x, y) = f.center_of(&WidgetId::ModalNetworkPeerList);
    f.h.wheel_to(modal, -120, x, y, 0);
    f.h.wheel_to(modal, -120, x, y, 0);
    f.paint_modal();
    // Scrolled by 2: the third visible row is absolute index 4.
    let at = f.center_of(&WidgetId::ModalNetworkPeerRemove(4));
    f.click_modal(at);
    let peers = f.settings_state().network.peers.clone();
    assert_eq!(peers.len(), 11);
    assert!(!peers.contains(&"pc-4".to_string()));
    assert!(peers.contains(&"pc-3".to_string()) && peers.contains(&"pc-5".to_string()));
}
