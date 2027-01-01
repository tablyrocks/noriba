//! Issue #3 Task 8: holding the primary modifier (Windows Ctrl, macOS Cmd)
//! over a terminal link shows the hand cursor and records the link's spans
//! for the underline, also when the modifier changes without a move.

use std::sync::{Arc, Mutex};

use noriba_pty::FakePty;

use crate::app::App;
use crate::app::input::router::{CursorShape, InputHost, InputRouter};
use crate::shortcut::ShortcutScheme;
use crate::window::{MOD_CMD, MOD_CTRL};

#[derive(Default)]
pub(super) struct Rec {
    cursor: Option<CursorShape>,
}

impl InputHost for Rec {
    fn set_cursor(&mut self, shape: CursorShape) {
        self.cursor = Some(shape);
    }
    fn double_click_interval(&self) -> std::time::Duration {
        std::time::Duration::from_millis(500)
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

struct Fx {
    app: App,
    router: InputRouter,
    host: Rec,
    fake: Arc<Mutex<FakePty>>,
}

fn fx(scheme: ShortcutScheme) -> Fx {
    let mut app = App::new_test_app().unwrap();
    let (_tid, fake) = app.test_seed_fake_session();
    let mut host = Rec::default();
    let mut router = InputRouter::with_scheme(scheme);
    router.render_frame(&mut app, &mut host);
    Fx {
        app,
        router,
        host,
        fake,
    }
}

impl Fx {
    fn feed(&mut self, bytes: &[u8]) {
        self.fake.lock().unwrap().push_incoming(bytes);
        self.app.test_pump_all_sessions();
    }
    fn at(&self, col: u16, row: u16) -> (i32, i32) {
        self.app.test_cell_center_px(col, row).expect("laid out")
    }
    fn move_to(&mut self, (x, y): (i32, i32), mods: u32) {
        self.router
            .on_mouse_move(&mut self.app, &mut self.host, x, y, 0, mods);
    }
    fn spans(&self) -> Option<Vec<(u16, u16, u16)>> {
        self.app.link_hover().map(|h| h.spans.clone())
    }
}

#[test]
fn holding_the_modifier_over_a_link_shows_the_hand_and_underline() {
    for (scheme, primary) in [
        (ShortcutScheme::Windows, MOD_CTRL),
        (ShortcutScheme::Mac, MOD_CMD),
    ] {
        let mut f = fx(scheme);
        f.feed(b"see https://a.example/x");
        let on = f.at(6, 0);
        f.move_to(on, primary);
        assert_eq!(f.host.cursor, Some(CursorShape::Hand), "{scheme:?}");
        assert_eq!(f.spans(), Some(vec![(0, 4, 22)]), "{scheme:?}");
        // Off the link: the arrow, no underline.
        let off = f.at(30, 2);
        f.move_to(off, primary);
        assert_eq!(f.host.cursor, Some(CursorShape::Arrow), "{scheme:?}");
        assert_eq!(f.spans(), None, "{scheme:?}");
        // Over the link without the modifier: nothing.
        f.move_to(on, 0);
        assert_eq!(f.host.cursor, Some(CursorShape::Arrow), "{scheme:?}");
        assert_eq!(f.spans(), None, "{scheme:?}");
    }
}

#[test]
fn the_other_schemes_modifier_does_not_hover() {
    let mut f = fx(ShortcutScheme::Mac);
    f.feed(b"see https://a.example/x");
    let on = f.at(6, 0);
    f.move_to(on, MOD_CTRL);
    assert_eq!(f.host.cursor, Some(CursorShape::Arrow));
    assert_eq!(f.spans(), None);
}

#[test]
fn pressing_the_modifier_without_moving_updates_the_hover() {
    let mut f = fx(ShortcutScheme::Windows);
    f.feed(b"see https://a.example/x");
    let on = f.at(6, 0);
    f.move_to(on, 0);
    assert_eq!(f.host.cursor, Some(CursorShape::Arrow));
    f.router
        .on_modifiers_changed(&mut f.app, &mut f.host, MOD_CTRL);
    assert_eq!(f.host.cursor, Some(CursorShape::Hand));
    assert!(f.spans().is_some());
    f.router.on_modifiers_changed(&mut f.app, &mut f.host, 0);
    assert_eq!(f.host.cursor, Some(CursorShape::Arrow));
    assert_eq!(f.spans(), None);
}

#[test]
fn hover_underlines_both_rows_of_a_wrapped_link() {
    let mut f = fx(ShortcutScheme::Windows);
    let cols = f.app.active_session().unwrap().cols();
    let url = format!("https://a.example/{}", "x".repeat(usize::from(cols)));
    f.feed(url.as_bytes());
    let second_row = f.at(3, 1);
    f.move_to(second_row, MOD_CTRL);
    assert_eq!(f.host.cursor, Some(CursorShape::Hand));
    let spans = f.spans().expect("hovering the wrapped link");
    let rows: Vec<u16> = spans.iter().map(|s| s.0).collect();
    assert_eq!(rows, vec![0, 1]);
}

#[test]
fn a_terminal_switch_drops_the_hover() {
    let mut f = fx(ShortcutScheme::Windows);
    f.feed(b"see https://a.example/x");
    let on = f.at(6, 0);
    f.move_to(on, MOD_CTRL);
    assert!(f.spans().is_some());
    // Another terminal becomes active: the old spans are not shown on it.
    let (_other, _fake) = f.app.test_seed_fake_session();
    assert_eq!(f.spans(), None);
}

#[test]
fn tracking_mode_hover_on_a_path_waits_for_the_probe() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), "# a\n").unwrap();
    let mut f = fx(ShortcutScheme::Windows);
    let tid = f.app.state().active_terminal.unwrap();
    f.app
        .test_set_terminal_cwd(tid, dir.path().to_str().unwrap());
    f.feed(b"\x1b[?1000hopen a.md now");
    let on = f.at(5, 0);
    f.move_to(on, MOD_CTRL);
    // Not confirmed yet: no underline, no hand.
    assert_eq!(f.spans(), None);
    assert_eq!(f.host.cursor, Some(CursorShape::Arrow));
    f.app.test_wait_link_probes();
    // Confirmed without a move: the underline appears, and the next frame
    // hands the cursor change to the host.
    assert_eq!(f.spans(), Some(vec![(0, 5, 8)]));
    f.router.render_frame(&mut f.app, &mut f.host);
    assert_eq!(f.host.cursor, Some(CursorShape::Hand));
}

#[test]
fn tracking_mode_hover_on_a_missing_path_never_underlines() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = fx(ShortcutScheme::Windows);
    let tid = f.app.state().active_terminal.unwrap();
    f.app
        .test_set_terminal_cwd(tid, dir.path().to_str().unwrap());
    f.feed(b"\x1b[?1000hopen a.md now");
    let on = f.at(5, 0);
    f.move_to(on, MOD_CTRL);
    f.app.test_wait_link_probes();
    assert_eq!(f.spans(), None);
    f.move_to(on, MOD_CTRL);
    assert_eq!(f.host.cursor, Some(CursorShape::Arrow));
}

#[test]
fn losing_focus_drops_the_hover() {
    let mut f = fx(ShortcutScheme::Windows);
    f.app.set_window_focus(true);
    f.feed(b"see https://a.example/x");
    let on = f.at(6, 0);
    f.move_to(on, MOD_CTRL);
    assert!(f.spans().is_some());
    f.app.set_window_focus(false);
    assert_eq!(f.spans(), None);
    // The next frame puts the arrow back, and Phase A does not re-hover.
    f.router.render_frame(&mut f.app, &mut f.host);
    assert_eq!(f.host.cursor, Some(CursorShape::Arrow));
    assert_eq!(f.spans(), None);
}
