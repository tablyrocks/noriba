use std::path::PathBuf;

use crate::app::{App, ClipboardChord};
use crate::shortcut::ShortcutAction;

fn app_with_viewer() -> (App, crate::state::ids::TerminalId) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .viewer
        .open(tid, PathBuf::from("/w/a.md"), true);
    (app, tid)
}

#[test]
fn toggle_moves_focus_only_when_a_viewer_is_open() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    assert!(app.dispatch_shortcut(ShortcutAction::ToggleViewerFocus));
    assert!(!app.test_viewer_focused());
    app.test_state_mut()
        .viewer
        .open(tid, PathBuf::from("/w/a.md"), true);
    app.render().unwrap();
    app.dispatch_shortcut(ShortcutAction::ToggleViewerFocus);
    assert!(app.test_viewer_focused());
    app.dispatch_shortcut(ShortcutAction::ToggleViewerFocus);
    assert!(!app.test_viewer_focused());
}

#[test]
fn close_shortcut_closes_the_viewer_when_it_has_focus_and_the_terminal_otherwise() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_viewer();
    app.set_viewer_focused(true);
    app.dispatch_shortcut(ShortcutAction::CloseActiveTerminal);
    assert!(app.state().viewer.get(tid).is_none());
    assert!(
        app.state().modal_stack.is_empty(),
        "no CloseTerminal confirm"
    );
    assert!(!app.test_viewer_focused());
    app.dispatch_shortcut(ShortcutAction::CloseActiveTerminal);
    assert!(
        !app.state().modal_stack.is_empty(),
        "terminal close asks as before"
    );
}

#[test]
fn viewer_focus_draws_a_hollow_cursor_without_a_focus_report() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    app.set_window_active_for_test(true);
    let (tid, fake) = app.test_seed_fake_session();
    app.test_state_mut()
        .viewer
        .open(tid, PathBuf::from("/w/a.md"), true);
    fake.lock().unwrap().push_incoming(b"[?1004h");
    app.test_pump_all_sessions();
    app.test_run_notification_syncs();
    app.set_viewer_focused(true);
    assert!(!app.test_grid_window_focused(), "cursor is hollow");
    assert!(
        app.state().window_state.focused,
        "the window itself stays focused"
    );
    app.test_run_notification_syncs();
    let out = fake.lock().unwrap().outgoing().to_vec();
    assert!(!out.windows(3).any(|w| w == b"[O"), "no focus-out report");
}

#[test]
fn closing_the_viewer_clears_viewer_focus() {
    let _guard = super::viewer_test_guard();
    // Clearing focus when another terminal becomes active is Task 17's
    // `sync_viewer_activation` and is tested there.
    let (mut app, tid) = app_with_viewer();
    app.set_viewer_focused(true);
    app.close_viewer(tid);
    assert!(!app.test_viewer_focused());
}

#[test]
fn noriba_copy_and_paste_chords_target_the_page_while_it_has_focus() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    let (tid, fake) = app.test_seed_fake_session();
    app.test_state_mut()
        .viewer
        .open(tid, PathBuf::from("/w/a.md"), true);
    app.set_viewer_focused(true);
    let before = app.test_viewer_copy_request();
    assert!(app.handle_clipboard_chord(ClipboardChord::Copy));
    assert_eq!(app.test_viewer_copy_request(), before + 1);
    assert!(app.window().write_clipboard_text("pasted"));
    assert!(app.handle_clipboard_chord(ClipboardChord::Paste));
    assert!(
        fake.lock().unwrap().outgoing().is_empty(),
        "nothing is pasted into the shell"
    );
}

#[test]
fn chords_use_the_terminal_when_the_viewer_has_no_focus() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    let (tid, fake) = app.test_seed_fake_session();
    app.test_state_mut()
        .viewer
        .open(tid, PathBuf::from("/w/a.md"), true);
    let before = app.test_viewer_copy_request();
    assert!(app.handle_clipboard_chord(ClipboardChord::Copy));
    assert_eq!(app.test_viewer_copy_request(), before);
    assert!(app.window().write_clipboard_text("hi"));
    assert!(app.handle_clipboard_chord(ClipboardChord::Paste));
    assert!(!fake.lock().unwrap().outgoing().is_empty());
}

#[test]
fn menu_copy_and_paste_follow_viewer_focus() {
    let _guard = super::viewer_test_guard();
    use crate::app::MenuCommand;
    let mut app = App::new_test_app().unwrap();
    let (tid, fake) = app.test_seed_fake_session();
    app.test_state_mut()
        .viewer
        .open(tid, PathBuf::from("/w/a.md"), true);
    assert!(app.window().write_clipboard_text("menu"));
    // No viewer focus: Copy needs a selection, Paste is enabled.
    assert!(!app.menu_item_enabled(MenuCommand::Copy));
    assert!(app.menu_item_enabled(MenuCommand::Paste));
    app.set_viewer_focused(true);
    assert!(app.menu_item_enabled(MenuCommand::Copy));
    assert!(!app.menu_item_enabled(MenuCommand::Paste));
    let before = app.test_viewer_copy_request();
    app.dispatch_menu(MenuCommand::Copy);
    assert_eq!(app.test_viewer_copy_request(), before + 1);
    app.dispatch_menu(MenuCommand::Paste);
    assert!(fake.lock().unwrap().outgoing().is_empty());
    app.set_viewer_focused(false);
    app.dispatch_menu(MenuCommand::Paste);
    assert!(!fake.lock().unwrap().outgoing().is_empty());
}

// ---- v0.5.0 plan 2 Task 8: chords the page hands back, real page focus ----

use crate::app::{CursorShape, InputHost, InputRouter};
use crate::state::ids::TerminalId;
use crate::window::{MOD_CTRL, MOD_SHIFT};

struct QuietHost;

impl InputHost for QuietHost {
    fn set_cursor(&mut self, _shape: CursorShape) {}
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

type FakeHandle = std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>;

/// An app whose active terminal (a FakePty session) has a viewer with
/// focus, and a Windows-scheme router.
fn focused_viewer() -> (App, QuietHost, InputRouter, TerminalId, FakeHandle) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let (tid, fake) = app.test_seed_fake_session();
    app.test_state_mut()
        .viewer
        .open(tid, PathBuf::from("/w/a.md"), true);
    app.set_viewer_focused(true);
    let r = InputRouter::with_scheme(crate::shortcut::ShortcutScheme::Windows);
    (app, QuietHost, r, tid, fake)
}

#[test]
fn a_page_copy_chord_does_not_swallow_the_next_terminal_character() {
    let _guard = super::viewer_test_guard();
    // Viewer open and focused, Ctrl+Shift+C arrives from the page.
    let (mut app, mut host, mut r, _tid, fake) = focused_viewer();
    let before = app.test_viewer_copy_request();
    r.route_key_from_page(&mut app, &mut host, 0x43, MOD_CTRL | MOD_SHIFT, false);
    assert_eq!(app.test_viewer_copy_request(), before + 1);
    // The page's key never reaches TranslateMessage, so no WM_CHAR follows:
    // focus back to the terminal, then type 'a'.
    app.set_viewer_focused(false);
    r.on_char(&mut app, 'a' as u16, 1);
    assert_eq!(fake.lock().unwrap().outgoing(), b"a");
}

#[test]
fn a_page_paste_chord_does_not_swallow_the_next_terminal_character() {
    let _guard = super::viewer_test_guard();
    let (mut app, mut host, mut r, _tid, fake) = focused_viewer();
    r.route_key_from_page(&mut app, &mut host, 0x56, MOD_CTRL | MOD_SHIFT, false);
    app.set_viewer_focused(false);
    r.on_char(&mut app, 'b' as u16, 1);
    assert_eq!(fake.lock().unwrap().outgoing(), b"b");
}

#[test]
fn a_project_cycle_started_from_the_page_commits_on_the_ctrl_release() {
    let _guard = super::viewer_test_guard();
    let (mut app, mut host, mut r, _, _) = focused_viewer();
    let _ = app.test_add_project_with_fake_terminal();
    let snapshot = app.project_mru();
    let before = app.state().active_project;
    r.route_key_from_page(
        &mut app,
        &mut host,
        0x26, /* Up */
        MOD_CTRL | MOD_SHIFT,
        false,
    );
    let after = app.state().active_project;
    assert_ne!(after, before);
    assert_eq!(app.project_mru(), snapshot, "not committed yet");
    r.on_key_up(&mut app, 0x11 /* VK_CONTROL */);
    assert_eq!(
        app.project_mru().first().copied(),
        after,
        "the Ctrl release commits the cycle (MRU first)"
    );
}

#[test]
fn platform_focus_is_accepted_only_for_the_active_terminals_viewer() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.on_viewer_platform_focus(true);
    assert!(!app.test_viewer_focused(), "no viewer: refused");
    // Open a viewer on the active terminal, then the page reports focus.
    let tmp = tempfile::tempdir().unwrap();
    let doc = tmp.path().join("a.md");
    std::fs::write(&doc, "x").unwrap();
    app.open_viewer(tid, doc);
    app.render().unwrap();
    app.on_viewer_platform_focus(true);
    assert!(app.test_viewer_focused());
    app.on_viewer_platform_focus(false);
    assert!(!app.test_viewer_focused());
}

#[test]
fn platform_focus_for_a_background_terminals_viewer_is_refused() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    let (bg, _) = app.test_seed_fake_session_inactive();
    app.test_seed_active_terminal();
    app.test_state_mut()
        .viewer
        .open(bg, PathBuf::from("/w/a.md"), false);
    app.on_viewer_platform_focus(true);
    assert!(!app.test_viewer_focused());
}

// ---- Gate 2 A-I2: focus only for a page that is on screen ----

use crate::app::MenuCommand;
use crate::dispatch::WidgetAction;

/// Every way in: the shortcut, the menu item and a body click.
fn try_every_focus_path(app: &mut App) -> bool {
    app.dispatch_shortcut(ShortcutAction::ToggleViewerFocus);
    let by_shortcut = app.test_viewer_focused();
    app.set_viewer_focused(false);
    app.dispatch(WidgetAction::ViewerFocusBody);
    let by_click = app.test_viewer_focused();
    app.set_viewer_focused(false);
    app.on_viewer_platform_focus(true);
    let by_platform = app.test_viewer_focused();
    app.set_viewer_focused(false);
    by_shortcut || by_click || by_platform
}

#[test]
fn a_viewer_whose_surface_was_never_declared_cannot_take_focus() {
    let _guard = super::viewer_test_guard();
    let (mut app, _tid) = app_with_viewer();
    assert!(!app.menu_item_enabled(MenuCommand::Shortcut(ShortcutAction::ToggleViewerFocus)));
    assert!(
        !try_every_focus_path(&mut app),
        "no frame declared the page yet"
    );
    app.render().unwrap();
    assert!(app.menu_item_enabled(MenuCommand::Shortcut(ShortcutAction::ToggleViewerFocus)));
    app.dispatch(WidgetAction::ViewerFocusBody);
    assert!(app.test_viewer_focused(), "declared visible: accepted");
}

#[test]
fn a_platform_error_refuses_viewer_focus() {
    let _guard = super::viewer_test_guard();
    let (mut app, _tid) = app_with_viewer();
    app.render().unwrap();
    app.set_viewer_platform_error(Some("cannot show".into()));
    app.render().unwrap();
    assert!(!try_every_focus_path(&mut app));
    assert!(!app.menu_item_enabled(MenuCommand::Shortcut(ShortcutAction::ToggleViewerFocus)));
}

/// An inline modal hides the page: the focus it held is dropped in the
/// same frame (the declaration says `focus: false`, the cursor is solid)
/// and no path can give it back while the page is hidden.
#[test]
fn an_inline_modal_over_the_page_drops_and_refuses_viewer_focus() {
    let _guard = super::viewer_test_guard();
    let (mut app, _tid) = app_with_viewer();
    app.test_force_inline_modals();
    app.render().unwrap();
    app.dispatch(WidgetAction::ViewerFocusBody);
    assert!(app.test_viewer_focused());
    app.dispatch(WidgetAction::NewProject);
    app.render().unwrap();
    assert!(!app.test_viewer_focused(), "hidden page lost focus");
    let s = app.window().test_viewer_surface().unwrap();
    assert!(!s.visible && !s.focus, "declared hidden and unfocused");
    assert!(app.test_grid_window_focused() == app.state().window_state.focused);
    assert!(!try_every_focus_path(&mut app), "refused while hidden");
}

/// The menu item stays enabled while the page has focus, so it can hand
/// focus back to the terminal.
#[test]
fn the_toggle_always_returns_focus_to_the_terminal() {
    let _guard = super::viewer_test_guard();
    let (mut app, _tid) = app_with_viewer();
    app.render().unwrap();
    app.dispatch_shortcut(ShortcutAction::ToggleViewerFocus);
    assert!(app.test_viewer_focused());
    assert!(app.menu_item_enabled(MenuCommand::Shortcut(ShortcutAction::ToggleViewerFocus)));
    app.dispatch_shortcut(ShortcutAction::ToggleViewerFocus);
    assert!(!app.test_viewer_focused());
}

#[test]
fn ctrl_shift_b_from_the_focused_page_toggles_the_sidebar() {
    let _guard = super::viewer_test_guard();
    let (mut app, mut host, mut r, _tid, fake) = focused_viewer();
    r.route_key_from_page(&mut app, &mut host, 0x42, MOD_CTRL | MOD_SHIFT, false);
    assert!(app.state().sidebar_collapsed);
    assert!(fake.lock().unwrap().outgoing().is_empty());
}
