//! v0.4.16 QA automation: the keyboard-shortcut checks that used to be
//! manual QA (every shortcut runs its action exactly once and sends nothing
//! to the shell; the copy / paste chords; the modal text-field edit chords),
//! driven through the shared `InputRouter` against a headless test `App`
//! for both shortcut schemes. Runs on both OSes; the clipboard is each test
//! window's in-memory one, never the real one.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use noriba_gui::app::{App, CursorShape, InputHost, InputRouter, KeyRouted};
use noriba_gui::shortcut::ShortcutScheme;
use noriba_gui::state::ids::{ProjectId, TerminalId};
use noriba_gui::state::modal::Modal;
use noriba_gui::window::{MOD_CMD, MOD_CTRL, MOD_SHIFT};
use noriba_pty::FakePty;

const VK_CONTROL: u32 = 0x11;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_1: u32 = 0x31;
const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_D: u32 = 0x44;
const VK_N: u32 = 0x4E;
const VK_R: u32 = 0x52;
#[cfg(target_os = "windows")]
const VK_T: u32 = 0x54;
const VK_V: u32 = 0x56;
const VK_W: u32 = 0x57;
const VK_X: u32 = 0x58;
const VK_LWIN: u32 = 0x5B;
const VK_OEM_COMMA: u32 = 0xBC;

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

/// The "group" modifier of a scheme (Windows Ctrl+Shift, Mac Cmd).
fn group(scheme: ShortcutScheme) -> u32 {
    match scheme {
        ShortcutScheme::Windows => MOD_CTRL | MOD_SHIFT,
        ShortcutScheme::Mac => MOD_CMD,
    }
}

/// The single primary modifier (Windows Ctrl, Mac Cmd): settings and the
/// modal text-field edit chords.
fn primary(scheme: ShortcutScheme) -> u32 {
    match scheme {
        ShortcutScheme::Windows => MOD_CTRL,
        ShortcutScheme::Mac => MOD_CMD,
    }
}

/// The key whose release commits a project cycle.
fn primary_release_vk(scheme: ShortcutScheme) -> u32 {
    match scheme {
        ShortcutScheme::Windows => VK_CONTROL,
        ShortcutScheme::Mac => VK_LWIN,
    }
}

struct Fixture {
    app: App,
    router: InputRouter,
    host: QuietHost,
    fake: Arc<Mutex<FakePty>>,
    /// The default project's three terminals; `terminals[0]` starts active.
    terminals: [TerminalId; 3],
    /// Two extra (non-default) projects.
    projects: [ProjectId; 2],
}

fn fixture(scheme: ShortcutScheme) -> Fixture {
    let mut app = App::new_test_app().expect("test app");
    let (t1, fake) = app.test_seed_fake_session();
    let (t2, _) = app.test_seed_fake_session_inactive();
    let (t3, _) = app.test_seed_fake_session_inactive();
    let b = app.test_state_mut().add_project("B".into());
    let c = app.test_state_mut().add_project("C".into());
    Fixture {
        app,
        router: InputRouter::with_scheme(scheme),
        host: QuietHost,
        fake,
        terminals: [t1, t2, t3],
        projects: [b, c],
    }
}

impl Fixture {
    fn key(&mut self, vk: u32, mods: u32) -> KeyRouted {
        self.router
            .route_key(&mut self.app, &mut self.host, vk, mods, false, 1)
    }
    fn outgoing(&self) -> Vec<u8> {
        self.fake.lock().unwrap().outgoing().to_vec()
    }
    fn top_modal_kind(&self) -> Option<&'static str> {
        self.app.modal_stack().last().map(|m| m.form.kind_name())
    }
    fn active_terminal(&self) -> Option<TerminalId> {
        self.app.state().active_terminal
    }
    fn set_clipboard(&self, text: &str) {
        assert!(self.app.window().write_clipboard_text(text));
    }
    fn clipboard(&self) -> Option<String> {
        self.app.window().read_clipboard_text()
    }
    fn field_text(&self) -> String {
        self.app.modal_stack()[0]
            .text_field()
            .expect("a text field")
            .text
            .clone()
    }
    /// Make a non-default project active (Rename / Delete need one).
    fn activate_project(&mut self, pid: ProjectId) {
        self.app.test_state_mut().active_project = Some(pid);
    }
    fn assert_nothing_reached_the_shell(&self, what: &str) {
        assert!(
            self.outgoing().is_empty(),
            "{what} must not reach the shell"
        );
    }
}

const SCHEMES: [ShortcutScheme; 2] = [ShortcutScheme::Windows, ShortcutScheme::Mac];

// ---- KEY-001: every shortcut runs its action once ------------------------

#[test]
fn every_shortcut_chord_runs_its_action_once_and_sends_nothing_to_the_shell() {
    for scheme in SCHEMES {
        let g = group(scheme);

        // 1..9: the digit selects that terminal of the active project;
        // digits past the terminal count change nothing. Always consumed.
        for digit in 1u32..=9 {
            let mut f = fixture(scheme);
            // Start away from the target so a no-op cannot pass.
            let start = f.terminals[(digit as usize + 1) % 3];
            f.app.test_state_mut().active_terminal = Some(start);
            assert_eq!(f.key(VK_1 + digit - 1, g), KeyRouted::Consumed);
            let expected = if digit <= 3 {
                f.terminals[digit as usize - 1]
            } else {
                start
            };
            assert_eq!(
                f.active_terminal(),
                Some(expected),
                "{scheme:?} digit {digit}"
            );
            assert_eq!(f.top_modal_kind(), None);
            f.assert_nothing_reached_the_shell("a digit shortcut");
        }

        // Left / Right: previous / next terminal, wrapping.
        let mut f = fixture(scheme);
        f.app.test_state_mut().active_terminal = Some(f.terminals[1]);
        assert_eq!(f.key(VK_RIGHT, g), KeyRouted::Consumed);
        assert_eq!(
            f.active_terminal(),
            Some(f.terminals[2]),
            "{scheme:?} right"
        );
        assert_eq!(f.key(VK_RIGHT, g), KeyRouted::Consumed);
        assert_eq!(
            f.active_terminal(),
            Some(f.terminals[0]),
            "{scheme:?} wraps"
        );
        assert_eq!(f.key(VK_LEFT, g), KeyRouted::Consumed);
        assert_eq!(f.active_terminal(), Some(f.terminals[2]), "{scheme:?} left");
        f.assert_nothing_reached_the_shell("an arrow shortcut");

        // Down / Up: the project cycle previews the next / previous project
        // in display order on press and commits (MRU first) on the release
        // of the primary modifier.
        for (vk, offset) in [(VK_DOWN, 1usize), (VK_UP, 2usize)] {
            let mut f = fixture(scheme);
            let snapshot = f.app.project_mru();
            let order = f.app.project_cycle_order();
            assert_eq!(order.len(), 3);
            let start = f.app.state().active_project.expect("active project");
            let start_idx = order.iter().position(|p| *p == start).unwrap();
            let target = order[(start_idx + offset) % 3];
            assert_eq!(f.key(vk, g), KeyRouted::Consumed);
            assert_eq!(f.app.state().active_project, Some(target), "{scheme:?}");
            assert_eq!(f.app.project_mru(), snapshot, "not committed yet");
            f.router.on_key_up(&mut f.app, primary_release_vk(scheme));
            assert_eq!(f.app.project_mru()[0], target, "MRU-first");
            f.assert_nothing_reached_the_shell("a project-cycle shortcut");
        }

        // T: Windows opens the shell picker. The Mac spawns its one login
        // shell at once (a real process), which is checked at plan level in
        // `new_terminal_request.rs`.
        #[cfg(target_os = "windows")]
        if scheme == ShortcutScheme::Windows {
            let mut f = fixture(scheme);
            assert_eq!(f.key(VK_T, g), KeyRouted::Consumed);
            assert_eq!(f.top_modal_kind(), Some("ShellPicker"), "{scheme:?}");
            f.assert_nothing_reached_the_shell("the new-terminal shortcut");
        }

        // W: close the active terminal (asks first).
        let mut f = fixture(scheme);
        assert_eq!(f.key(VK_W, g), KeyRouted::Consumed);
        assert_eq!(f.top_modal_kind(), Some("CloseTerminal"), "{scheme:?}");
        f.assert_nothing_reached_the_shell("the close shortcut");

        // N: new project.
        let mut f = fixture(scheme);
        assert_eq!(f.key(VK_N, g), KeyRouted::Consumed);
        assert_eq!(f.top_modal_kind(), Some("NewProject"), "{scheme:?}");
        assert_eq!(f.app.modal_stack().len(), 1, "opened exactly once");
        f.assert_nothing_reached_the_shell("the new-project shortcut");

        // R / D: rename / delete the (non-default) active project.
        let mut f = fixture(scheme);
        let b = f.projects[0];
        f.activate_project(b);
        assert_eq!(f.key(VK_R, g), KeyRouted::Consumed);
        assert_eq!(f.top_modal_kind(), Some("RenameProject"), "{scheme:?}");
        f.assert_nothing_reached_the_shell("the rename shortcut");
        let mut f = fixture(scheme);
        let b = f.projects[0];
        f.activate_project(b);
        assert_eq!(f.key(VK_D, g), KeyRouted::Consumed);
        assert_eq!(f.top_modal_kind(), Some("DeleteProject"), "{scheme:?}");
        f.assert_nothing_reached_the_shell("the delete shortcut");

        // Comma: Terminal Settings (single primary modifier).
        let mut f = fixture(scheme);
        assert_eq!(f.key(VK_OEM_COMMA, primary(scheme)), KeyRouted::Consumed);
        assert_eq!(f.top_modal_kind(), Some("TerminalSettings"), "{scheme:?}");
        f.assert_nothing_reached_the_shell("the settings shortcut");
    }
}

// ---- KEY-002: copy / paste chords and modal text-field chords ------------

#[test]
fn the_paste_chord_sends_the_clipboard_text_to_the_shell() {
    for scheme in SCHEMES {
        let mut f = fixture(scheme);
        f.set_clipboard("echo pasted");
        assert_eq!(f.key(VK_V, group(scheme)), KeyRouted::Consumed);
        assert_eq!(f.outgoing(), b"echo pasted", "{scheme:?}");
    }
}

#[test]
fn modal_text_field_chords_move_text_between_the_field_and_the_clipboard() {
    for scheme in SCHEMES {
        let p = primary(scheme);
        let mut f = fixture(scheme);
        f.app.push_modal(Modal::new_project());
        for ch in "abc".chars() {
            f.router.on_scalar(&mut f.app, ch);
        }
        assert_eq!(f.field_text(), "abc");
        f.set_clipboard("keep");

        // Copy with nothing selected leaves the clipboard alone.
        f.key(VK_C, p);
        assert_eq!(f.clipboard().as_deref(), Some("keep"), "{scheme:?}");

        // Select all + copy: the clipboard holds the field's text.
        assert_eq!(f.key(VK_A, p), KeyRouted::Consumed);
        assert_eq!(f.key(VK_C, p), KeyRouted::Consumed);
        assert_eq!(f.clipboard().as_deref(), Some("abc"), "{scheme:?} copy");
        assert_eq!(f.field_text(), "abc", "copy leaves the field intact");

        // Cut: the field empties and the clipboard keeps the text.
        f.set_clipboard("other");
        assert_eq!(f.key(VK_X, p), KeyRouted::Consumed);
        assert_eq!(f.field_text(), "", "{scheme:?} cut");
        assert_eq!(f.clipboard().as_deref(), Some("abc"));

        // Paste: the clipboard text lands in the field.
        f.set_clipboard("xyz");
        assert_eq!(f.key(VK_V, p), KeyRouted::Consumed);
        assert_eq!(f.field_text(), "xyz", "{scheme:?} paste");
        f.assert_nothing_reached_the_shell("modal text-field chords");
    }
}
