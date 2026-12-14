//! v0.4.16 QA automation: the mouse-and-clipboard checks that used to be
//! manual QA (v0.4.13 selection lifetime, v0.4.15 copy-on-select and
//! right-click paste), driven through the shared `InputRouter` against a
//! headless test `App` with a `FakePty` session. Runs on both OSes; the
//! clipboard is each test window's in-memory one (Windows:
//! `Window::create_test`, macOS: `Window::headless`), never the real one.
//!
//! Ordering note: every test lays out a frame (`Fixture::cell`) *before* it
//! feeds text, because the first frame resizes the session to the layout.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use noriba_config::settings::{ClipboardSettings, SettingsState};
use noriba_config::settings_io;
use noriba_gui::app::boot::{BootPaths, load_boot};
use noriba_gui::app::{App, CursorShape, InputHost, InputRouter};
use noriba_gui::cli::Cli;
use noriba_gui::shortcut::ShortcutScheme;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::modal::terminal_settings::SettingsTab;
use noriba_gui::state::modal::{Modal, ModalForm};
use noriba_gui::widget_id::WidgetId;
use noriba_gui::window::{MB_LEFT, MOD_ALT, MOD_CMD, MOD_CTRL, MOD_SHIFT, MouseButton};
use noriba_pty::FakePty;

const VK_TAB: u32 = 0x09;
const VK_SHIFT: u32 = 0x10;
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_SPACE: u32 = 0x20;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_C: u32 = 0x43;
const VK_V: u32 = 0x56;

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
}

fn fixture_with(scheme: ShortcutScheme) -> Fixture {
    let mut app = App::new_test_app().expect("test app");
    let (tid, fake) = app.test_seed_fake_session();
    Fixture {
        app,
        router: InputRouter::with_scheme(scheme),
        host: QuietHost,
        fake,
        tid,
    }
}

fn fixture() -> Fixture {
    fixture_with(ShortcutScheme::Windows)
}

impl Fixture {
    fn outgoing(&self) -> Vec<u8> {
        self.fake.lock().unwrap().outgoing().to_vec()
    }
    fn feed(&mut self, bytes: &[u8]) {
        self.fake.lock().unwrap().push_incoming(bytes);
        self.app.test_pump_all_sessions();
    }
    /// Lay out a frame and return the pixel centre of grid cell `(col, row)`.
    fn cell(&mut self, col: u16, row: u16) -> (i32, i32) {
        self.router.render_frame(&mut self.app, &mut self.host);
        self.app
            .test_cell_center_px(col, row)
            .expect("main terminal laid out")
    }
    fn key(&mut self, vk: u32, mods: u32) {
        self.router
            .route_key(&mut self.app, &mut self.host, vk, mods, false, 1);
    }
    fn down(&mut self, button: MouseButton, (x, y): (i32, i32), mods: u32) {
        self.router
            .on_mouse_down(&mut self.app, &mut self.host, button, x, y, mods);
    }
    fn up(&mut self, button: MouseButton, (x, y): (i32, i32)) {
        self.router
            .on_mouse_up(&mut self.app, &mut self.host, button, x, y);
    }
    fn click(&mut self, button: MouseButton, at: (i32, i32), mods: u32) {
        self.down(button, at, mods);
        self.up(button, at);
    }
    /// A left-button drag from `from` to `to`, released at `to`.
    fn drag(&mut self, from: (i32, i32), to: (i32, i32), mods: u32) {
        self.down(MouseButton::Left, from, mods);
        self.router
            .on_mouse_move(&mut self.app, &mut self.host, to.0, to.1, MB_LEFT, mods);
        self.up(MouseButton::Left, to);
    }
    fn selection(&self) -> Option<String> {
        self.app.selected_text()
    }
    fn clipboard(&self) -> Option<String> {
        self.app.window().read_clipboard_text()
    }
    fn set_clipboard(&self, text: &str) {
        assert!(self.app.window().write_clipboard_text(text));
    }
    fn set_features(&mut self, copy_on_select: bool, right_click_paste: bool) {
        self.app.set_clipboard_settings(ClipboardSettings {
            copy_on_select,
            right_click_paste,
        });
    }
    /// Select "alpha\nbeta" (two rows) and return its text.
    fn select_two_rows(&mut self) -> String {
        let from = self.cell(0, 0);
        let to = self.cell(10, 1);
        self.feed(b"alpha\r\nbeta\r\ngamma");
        self.drag(from, to, 0);
        let text = self.selection().expect("two rows selected");
        assert_eq!(text, "alpha\nbeta");
        text
    }
}

fn copy_chord(scheme: ShortcutScheme) -> (u32, u32) {
    match scheme {
        ShortcutScheme::Windows => (VK_C, MOD_CTRL | MOD_SHIFT),
        ShortcutScheme::Mac => (VK_C, MOD_CMD),
    }
}

// ---- CLIP-002 / CLIP-006 / CLIP-023: the copy chord --------------------

fn copy_chord_copies_exactly_the_selection(scheme: ShortcutScheme) {
    let mut f = fixture_with(scheme);
    let expected = f.select_two_rows();
    f.set_clipboard("keep");
    let (vk, mods) = copy_chord(scheme);
    f.key(vk, mods);
    assert_eq!(f.clipboard().as_deref(), Some(expected.as_str()));
    assert!(f.outgoing().is_empty(), "copy must not reach the shell");
}

#[test]
fn copy_chord_copies_exactly_the_selected_rows_windows_scheme() {
    copy_chord_copies_exactly_the_selection(ShortcutScheme::Windows);
}

#[test]
fn copy_chord_copies_exactly_the_selected_rows_mac_scheme() {
    copy_chord_copies_exactly_the_selection(ShortcutScheme::Mac);
}

#[test]
fn copy_chord_after_the_selected_rows_were_evicted_leaves_the_clipboard_alone() {
    let mut f = fixture();
    f.select_two_rows();
    f.set_clipboard("keep");
    // Push the selected rows out of the 10,000-line scrollback.
    for _ in 0..6 {
        let chunk = "x\r\n".repeat(2_000);
        f.feed(chunk.as_bytes());
    }
    assert_eq!(f.selection(), None, "evicted rows drop the selection");
    let (vk, mods) = copy_chord(ShortcutScheme::Windows);
    f.key(vk, mods);
    assert_eq!(f.clipboard().as_deref(), Some("keep"));
}

#[test]
fn copy_chord_still_copies_with_both_clipboard_toggles_off() {
    let mut f = fixture();
    f.set_features(false, false);
    let from = f.cell(0, 0);
    let to = f.cell(10, 1);
    f.feed(b"alpha\r\nbeta");
    f.set_clipboard("keep");
    f.drag(from, to, 0);
    assert_eq!(
        f.clipboard().as_deref(),
        Some("keep"),
        "Copy on Select is off: releasing the drag must not copy"
    );
    let (vk, mods) = copy_chord(ShortcutScheme::Windows);
    f.key(vk, mods);
    assert_eq!(f.clipboard().as_deref(), Some("alpha\nbeta"));
}

// ---- #11: AltGr+Shift+C / V are not the Windows clipboard chords ------

#[test]
fn altgr_shift_c_does_not_copy_on_windows() {
    // AltGr reaches the window as Ctrl+Alt, so AltGr+Shift+C arrives as
    // Ctrl+Alt+Shift+C: a character of the layout, not the copy chord.
    let mut f = fixture();
    let expected = f.select_two_rows();
    f.set_clipboard("keep");
    f.key(VK_C, MOD_CTRL | MOD_ALT | MOD_SHIFT);
    assert_eq!(
        f.clipboard().as_deref(),
        Some("keep"),
        "AltGr+Shift+C must not copy"
    );
    assert_eq!(f.selection().as_deref(), Some(expected.as_str()));
}

#[test]
fn altgr_shift_v_does_not_paste_on_windows() {
    // AltGr+Shift+V arrives as Ctrl+Alt+Shift+V: not the paste chord.
    let mut f = fixture();
    f.cell(0, 0);
    f.set_clipboard("pasted");
    f.key(VK_V, MOD_CTRL | MOD_ALT | MOD_SHIFT);
    let sent = String::from_utf8_lossy(&f.outgoing()).into_owned();
    assert!(
        !sent.contains("pasted"),
        "AltGr+Shift+V must not paste, sent {sent:?}"
    );
    // Control: the chord itself still pastes in the same fixture.
    f.key(VK_V, MOD_CTRL | MOD_SHIFT);
    let sent = String::from_utf8_lossy(&f.outgoing()).into_owned();
    assert!(
        sent.contains("pasted"),
        "Ctrl+Shift+V pastes, sent {sent:?}"
    );
}

#[test]
fn right_click_does_not_paste_when_right_click_paste_is_off() {
    let mut f = fixture();
    f.set_features(false, false);
    f.set_clipboard("echo hi");
    let at = f.cell(2, 1);
    f.click(MouseButton::Right, at, 0);
    assert!(f.outgoing().is_empty());
}

// ---- CLIP-007 / CLIP-008 / CLIP-009: what dismisses the selection -------

#[test]
fn typing_a_character_clears_the_selection_and_reaches_the_shell() {
    let mut f = fixture();
    f.select_two_rows();
    f.router.on_scalar(&mut f.app, 'a');
    assert_eq!(f.selection(), None);
    assert_eq!(f.outgoing(), b"a");
}

#[test]
fn committing_ime_text_clears_the_selection_and_sends_utf8() {
    let mut f = fixture();
    f.select_two_rows();
    f.app.commit_composition("あ".to_string());
    assert_eq!(f.selection(), None);
    assert_eq!(f.outgoing(), "あ".as_bytes());
}

#[test]
fn modifier_keys_repeated_copy_and_scroll_keys_keep_the_selection() {
    let mut f = fixture();
    // Give Shift+PgUp / PgDn some scrollback to move through.
    let from = f.cell(0, 0);
    let to = f.cell(10, 1);
    f.feed("line\r\n".repeat(60).as_bytes());
    f.feed(b"\x1b[H\x1b[2Jalpha\r\nbeta");
    f.drag(from, to, 0);
    let before = f.selection().expect("selection");
    assert_eq!(before, "alpha\nbeta");

    for vk in [VK_SHIFT, VK_CONTROL] {
        f.key(vk, 0);
        f.router.on_key_up(&mut f.app, vk);
    }
    f.router
        .route_key(&mut f.app, &mut f.host, VK_MENU, 0, true, 1);
    f.router.on_key_up(&mut f.app, VK_MENU);
    let (vk, mods) = copy_chord(ShortcutScheme::Windows);
    f.key(vk, mods);
    f.key(vk, mods);
    f.key(VK_PRIOR, MOD_SHIFT);
    assert_eq!(f.selection().as_deref(), Some(before.as_str()));
    f.key(VK_NEXT, MOD_SHIFT);
    assert_eq!(f.selection().as_deref(), Some(before.as_str()));
    assert!(f.outgoing().is_empty(), "none of these reach the shell");
}

#[test]
fn paste_clears_the_selection_and_inserts_the_text() {
    let mut f = fixture();
    f.select_two_rows();
    f.app.paste("echo pasted");
    assert_eq!(f.selection(), None);
    assert_eq!(f.outgoing(), b"echo pasted");
}

#[test]
fn a_file_drop_clears_the_selection_and_inserts_the_path() {
    let mut f = fixture();
    f.select_two_rows();
    let (x, y) = f.cell(3, 2);
    f.app
        .on_drop_files(vec![PathBuf::from("/tmp/plain.txt")], x, y);
    assert_eq!(f.selection(), None);
    assert_eq!(f.outgoing(), b"/tmp/plain.txt");
}

// ---- CLIP-013: a mouse-tracking app --------------------------------------

fn select_in_a_mouse_app(f: &mut Fixture) -> (i32, i32) {
    let from = f.cell(0, 0);
    let to = f.cell(4, 0);
    f.feed(b"hello world");
    f.feed(b"\x1b[?1000h\x1b[?1006h");
    // Shift keeps the drag local even inside a mouse app.
    f.drag(from, to, MOD_SHIFT);
    assert_eq!(f.selection().as_deref(), Some("hello"));
    assert!(f.outgoing().is_empty());
    to
}

#[test]
fn a_click_forwarded_to_a_mouse_app_clears_the_selection() {
    let mut f = fixture();
    let at = select_in_a_mouse_app(&mut f);
    f.click(MouseButton::Left, at, 0);
    assert_eq!(f.selection(), None);
    let sent = f.outgoing();
    assert!(sent.starts_with(b"\x1b[<0;"), "SGR press: {sent:?}");
}

#[test]
fn a_wheel_notch_forwarded_to_a_mouse_app_clears_the_selection() {
    let mut f = fixture();
    let (x, y) = select_in_a_mouse_app(&mut f);
    f.router.on_wheel(&mut f.app, &mut f.host, 120, x, y, 0);
    assert_eq!(f.selection(), None);
    let sent = f.outgoing();
    assert!(sent.starts_with(b"\x1b[<64;"), "SGR wheel up: {sent:?}");
}

// ---- CLIP-014: resizing -----------------------------------------------------

#[test]
fn dragging_the_splitter_resizes_the_session_and_clears_the_selection() {
    let mut f = fixture();
    f.select_two_rows();
    let y = 300;
    let x = (0..800)
        .find(|&x| f.app.hit_test_at(x as f32, y as f32) == Some(WidgetId::Splitter))
        .expect("splitter hit region");
    f.down(MouseButton::Left, (x, y), 0);
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x + 40, y, MB_LEFT, 0);
    f.up(MouseButton::Left, (x + 40, y));
    // The next frame re-lays out the terminal body and resizes the session.
    f.router.render_frame(&mut f.app, &mut f.host);
    assert_eq!(f.selection(), None);
}

#[test]
fn resizing_the_window_clears_the_selection() {
    let mut f = fixture();
    f.select_two_rows();
    f.app.resize(700, 500);
    f.router.render_frame(&mut f.app, &mut f.host);
    assert_eq!(f.selection(), None);
}

// ---- CLIP-015: drag / word / line ------------------------------------------

#[test]
fn drag_double_click_and_triple_click_select_the_drag_word_and_line() {
    let mut f = fixture();
    let start = f.cell(0, 0);
    let p = f.cell(1, 0);
    let to = f.cell(6, 0);
    f.feed(b"hello world");

    f.drag(start, to, 0);
    assert_eq!(f.selection().as_deref(), Some("hello w"));

    // Double-click on "hello" (a new run: the interval is long, but the
    // click moves away from the drag's release point beyond the slop).
    f.click(MouseButton::Left, p, 0);
    f.click(MouseButton::Left, p, 0);
    assert_eq!(f.selection().as_deref(), Some("hello"));

    f.click(MouseButton::Left, p, 0);
    assert_eq!(f.selection().as_deref(), Some("hello world"));
}

// ---- CLIP-016: switching terminals -------------------------------------------

#[test]
fn a_selection_survives_switching_to_another_terminal_and_back() {
    let mut f = fixture();
    let (tid_b, fake_b) = f.app.test_seed_fake_session_inactive();
    let expected = f.select_two_rows();
    let tid_a = f.tid;

    f.key(VK_RIGHT, MOD_CTRL | MOD_SHIFT);
    assert_eq!(f.app.state().active_terminal, Some(tid_b));
    fake_b.lock().unwrap().push_incoming(b"output in B\r\n");
    f.app.test_pump_all_sessions();
    f.router.render_frame(&mut f.app, &mut f.host);

    f.key(VK_LEFT, MOD_CTRL | MOD_SHIFT);
    assert_eq!(f.app.state().active_terminal, Some(tid_a));
    f.router.render_frame(&mut f.app, &mut f.host);
    assert_eq!(f.selection().as_deref(), Some(expected.as_str()));
}

// ---- CLIP-021: multi-line right-click paste -----------------------------------

#[test]
fn a_multi_line_right_click_paste_is_one_bracketed_paste_with_nothing_after() {
    let mut f = fixture();
    f.set_features(false, true);
    let at = f.cell(2, 1);
    f.feed(b"\x1b[?2004h");
    f.set_clipboard("echo a\necho b\necho c\n");
    f.click(MouseButton::Right, at, 0);
    assert_eq!(
        f.outgoing(),
        b"\x1b[200~echo a\necho b\necho c\n\x1b[201~",
        "one bracketed paste; nothing (no Enter) after ESC[201~"
    );
}

// ---- CLIP-024: start-up reads [clipboard] -------------------------------------

#[test]
fn clipboard_toggles_written_to_settings_toml_come_back_at_start_up() {
    let dir = tempfile::TempDir::new().unwrap();
    let paths = BootPaths {
        workspace: dir.path().join("workspace.toml"),
        settings: dir.path().join("settings.toml"),
    };
    let saved = SettingsState {
        clipboard: ClipboardSettings {
            copy_on_select: false,
            right_click_paste: true,
        },
        ..SettingsState::default()
    };
    settings_io::save_atomic(&paths.settings, &saved).expect("write settings.toml");

    let plan = load_boot(&paths, &Cli::parse_from(["noriba"])).expect("boot plan");
    let mut app = App::new_test_app_with_settings(plan.settings).expect("test app");
    assert_eq!(
        app.clipboard_settings(),
        ClipboardSettings {
            copy_on_select: false,
            right_click_paste: true,
        }
    );

    app.open_terminal_settings_modal();
    let ModalForm::TerminalSettings(state) = &app.modal_stack()[0].form else {
        panic!("Terminal Settings modal expected");
    };
    assert!(!state.copy_on_select, "Copy on Select shows Disabled");
    assert!(state.right_click_paste, "Right-Click Paste shows Enabled");
}

// ---- CLIP-026: right-clicks that must do nothing ----------------------------------

#[test]
fn right_clicking_inside_terminal_settings_neither_closes_nor_pastes_nor_toggles() {
    let mut f = fixture();
    f.set_features(true, true);
    f.set_clipboard("echo hi");
    f.cell(0, 0);
    f.app.open_terminal_settings_modal();
    f.router.render_frame(&mut f.app, &mut f.host);
    // v0.4.19: on Windows the modal has its own window, whose paint builds
    // the hit map input is tested against (its client coordinates).
    f.app.test_render_modal_surfaces();

    let find = |f: &Fixture, want: &WidgetId| {
        (0..600)
            .step_by(2)
            .flat_map(|y| (0..800).step_by(2).map(move |x| (x, y)))
            .find(|&(x, y)| f.app.hit_test_at(x as f32, y as f32).as_ref() == Some(want))
            .unwrap_or_else(|| panic!("no hit region for {want:?}"))
    };
    let frame_pt = find(&f, &WidgetId::ModalFrame);
    let toggle_pt = find(&f, &WidgetId::TerminalSettingsCopyOnSelect);
    f.click(MouseButton::Right, frame_pt, 0);
    f.click(MouseButton::Right, toggle_pt, 0);

    assert_eq!(f.app.modal_stack().len(), 1, "modal stays open");
    let ModalForm::TerminalSettings(state) = &f.app.modal_stack()[0].form else {
        panic!("Terminal Settings modal expected");
    };
    assert!(
        state.copy_on_select,
        "a right-click must not flip the toggle"
    );
    assert!(state.right_click_paste);
    assert!(f.outgoing().is_empty(), "no paste reached the shell");
}

// ---- CLIP-028: Tab order and Space via the router -------------------------------

#[test]
fn tab_walks_each_tab_toggles_then_cancel_and_space_flips_each_toggle() {
    // v0.5.3: the Clipboard toggles are on the Terminal tab (after the
    // bottom-left panel), Bell and the OS notification toggles on the
    // Notifications tab (reached with Ctrl+Tab).
    let mut f = fixture();
    f.app.push_modal(Modal::terminal_settings(
        &noriba_config::settings::TerminalSettings::default(),
        false,
        Arc::new(vec!["Cascadia Mono".to_string()]),
    ));
    let focused = |f: &Fixture| f.app.modal_stack().last().unwrap().focused_widget_id();
    let mut guard = 0;
    while focused(&f) != WidgetId::TerminalSettingsWslDrop {
        f.key(VK_TAB, 0);
        guard += 1;
        assert!(guard < 40, "Tab never reached the bottom-left panel");
    }
    f.key(VK_TAB, 0);
    assert_eq!(focused(&f), WidgetId::TerminalSettingsCopyOnSelect);
    f.key(VK_SPACE, 0);
    f.key(VK_TAB, 0);
    assert_eq!(focused(&f), WidgetId::TerminalSettingsRightClickPaste);
    f.key(VK_SPACE, 0);
    f.key(VK_TAB, 0);
    assert_eq!(focused(&f), WidgetId::TerminalSettingsCancel);

    // Ctrl+Shift+Tab: Terminal -> Network (wraps back) -> Web Browser -> Notifications.
    f.key(VK_TAB, MOD_CTRL | MOD_SHIFT);
    assert_eq!(
        focused(&f),
        WidgetId::TerminalSettingsTab(SettingsTab::Network)
    );
    f.key(VK_TAB, MOD_CTRL | MOD_SHIFT);
    assert_eq!(
        focused(&f),
        WidgetId::TerminalSettingsTab(SettingsTab::WebBrowser)
    );
    // #169: the switch, then the Clear button (Tab only focuses it).
    f.key(VK_TAB, 0);
    assert_eq!(
        focused(&f),
        WidgetId::TerminalSettingsOpenLinksIn(noriba_config::OpenLinksIn::Noriba)
    );
    f.key(VK_SPACE, 0);
    assert_eq!(
        focused(&f),
        WidgetId::TerminalSettingsOpenLinksIn(noriba_config::OpenLinksIn::System)
    );
    f.key(VK_TAB, 0);
    assert_eq!(focused(&f), WidgetId::TerminalSettingsClearBrowserData);
    f.key(VK_TAB, 0);
    assert_eq!(focused(&f), WidgetId::TerminalSettingsCancel);
    f.key(VK_TAB, MOD_CTRL | MOD_SHIFT);
    assert_eq!(
        focused(&f),
        WidgetId::TerminalSettingsTab(SettingsTab::Notifications)
    );
    f.key(VK_TAB, 0);
    assert_eq!(focused(&f), WidgetId::TerminalSettingsBellMode);
    f.key(VK_TAB, 0);
    assert_eq!(focused(&f), WidgetId::TerminalSettingsOsNotifications);
    // Space turns OS Notifications off, so Tab skips the disabled Hide Message.
    f.key(VK_SPACE, 0);
    f.key(VK_TAB, 0);
    assert_eq!(focused(&f), WidgetId::TerminalSettingsCancel);

    let ModalForm::TerminalSettings(state) = &f.app.modal_stack().last().unwrap().form else {
        panic!("Terminal Settings modal expected");
    };
    assert!(!state.copy_on_select, "Space flipped Copy on Select");
    assert!(!state.right_click_paste, "Space flipped Right-Click Paste");
    assert!(!state.os_notifications, "Space flipped OS Notifications");
}

// ---- v0.4.23: mouse input and the attention state ---------------------------

#[test]
fn a_click_forwarded_to_a_mouse_app_ends_a_notification_wait() {
    let mut f = fixture();
    f.feed(b"\x1b[?1000h\x1b[?1006h\x1b]9;waiting\x07");
    let at = f.cell(0, 0); // renders a frame: Phase A enters the wait
    assert!(f.app.state().attention.contains_key(&f.tid));
    f.click(MouseButton::Left, at, 0);
    assert!(!f.app.state().attention.contains_key(&f.tid));
}

#[test]
fn a_wheel_report_does_not_end_a_notification_wait() {
    let mut f = fixture();
    f.feed(b"\x1b[?1000h\x1b[?1006h\x1b]9;waiting\x07");
    let (x, y) = f.cell(0, 0);
    f.router.on_wheel(&mut f.app, &mut f.host, 120, x, y, 0);
    assert!(
        f.outgoing().starts_with(b"\x1b[<64;"),
        "wheel reached the app"
    );
    assert!(f.app.state().attention.contains_key(&f.tid));
}

// ---- VIEW-015: a press on the terminal takes focus back from the viewer ----

fn focus_a_viewer(f: &mut Fixture) {
    f.app
        .test_state_mut()
        .viewer
        .open(f.tid, PathBuf::from("/w/a.md"), true);
    // The first frame syncs the active terminal (which drops viewer focus),
    // so focus the viewer only after it.
    f.router.render_frame(&mut f.app, &mut f.host);
    f.app.set_viewer_focused(true);
}

#[test]
fn a_left_press_on_the_terminal_clears_viewer_focus_and_still_selects() {
    let mut f = fixture();
    focus_a_viewer(&mut f);
    let from = f.cell(0, 0);
    let to = f.cell(4, 0);
    f.feed(b"hello world");
    assert!(f.app.test_viewer_focused());
    f.drag(from, to, 0);
    assert!(
        !f.app.test_viewer_focused(),
        "the terminal has the focus again"
    );
    assert_eq!(f.selection().as_deref(), Some("hello"));
    assert!(f.outgoing().is_empty());
}

#[test]
fn a_left_press_forwarded_to_a_mouse_app_clears_viewer_focus() {
    let mut f = fixture();
    focus_a_viewer(&mut f);
    let at = f.cell(2, 0);
    f.feed(b"\x1b[?1000h\x1b[?1006h");
    f.click(MouseButton::Left, at, 0);
    assert!(!f.app.test_viewer_focused());
    let sent = f.outgoing();
    assert!(sent.starts_with(b"\x1b[<0;"), "SGR press: {sent:?}");
}

#[test]
fn a_right_press_on_the_terminal_keeps_viewer_focus() {
    let mut f = fixture();
    f.set_features(false, false);
    focus_a_viewer(&mut f);
    let at = f.cell(2, 0);
    assert!(f.app.test_viewer_focused());
    f.click(MouseButton::Right, at, 0);
    assert!(f.app.test_viewer_focused());
}

// ---- #357: the Generate button of the project dialog, clicked through the router ----

#[test]
fn clicking_the_generate_button_fills_and_selects_a_compliant_passcode() {
    let mut f = fixture();
    f.cell(0, 0);
    f.app.push_modal(Modal::new_project());
    for c in "Lan".chars() {
        f.app.modal_stack_mut()[0]
            .text_field_mut()
            .expect("name field")
            .insert_char(c);
    }
    f.router.render_frame(&mut f.app, &mut f.host);
    // On Windows the modal paints in its own window: that frame builds the hit map.
    f.app.test_render_modal_surfaces();

    let point = (0..800)
        .step_by(2)
        .flat_map(|y| (0..1280).step_by(2).map(move |x| (x, y)))
        .find(|&(x, y)| {
            f.app.hit_test_at(x as f32, y as f32) == Some(WidgetId::ModalGeneratePasscode)
        })
        .expect("the Generate button has a hit region");
    f.click(MouseButton::Left, point, 0);

    let ModalForm::NewProject { passcode_field, .. } = &f.app.modal_stack()[0].form else {
        panic!("New Project dialog expected");
    };
    let text = passcode_field.text.clone();
    assert_eq!(text.chars().count(), 23, "{text}");
    assert_eq!(
        noriba_config::passcode_policy::check(&text, "Lan"),
        Ok(noriba_config::passcode_policy::PolicyVerdict::Ok)
    );
    assert_eq!(passcode_field.selection, Some(0..text.len()));
    assert_eq!(f.app.focused_widget(), WidgetId::ModalPasscodeField);
    assert_eq!(f.app.modal_stack().len(), 1, "the dialog stays open");
}
