use std::path::PathBuf;

use crate::app::{App, ClipboardChord};
use crate::shortcut::ShortcutAction;

fn app_with_viewer() -> (App, crate::state::ids::TerminalId) {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .viewer
        .open(tid, PathBuf::from("/w/a.md"), true);
    (app, tid)
}

#[test]
fn toggle_moves_focus_only_when_a_viewer_is_open() {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    assert!(app.dispatch_shortcut(ShortcutAction::ToggleViewerFocus));
    assert!(!app.viewer_focused());
    app.test_state_mut()
        .viewer
        .open(tid, PathBuf::from("/w/a.md"), true);
    app.dispatch_shortcut(ShortcutAction::ToggleViewerFocus);
    assert!(app.viewer_focused());
    app.dispatch_shortcut(ShortcutAction::ToggleViewerFocus);
    assert!(!app.viewer_focused());
}

#[test]
fn close_shortcut_closes_the_viewer_when_it_has_focus_and_the_terminal_otherwise() {
    let (mut app, tid) = app_with_viewer();
    app.set_viewer_focused(true);
    app.dispatch_shortcut(ShortcutAction::CloseActiveTerminal);
    assert!(app.state().viewer.get(tid).is_none());
    assert!(
        app.state().modal_stack.is_empty(),
        "no CloseTerminal confirm"
    );
    assert!(!app.viewer_focused());
    app.dispatch_shortcut(ShortcutAction::CloseActiveTerminal);
    assert!(
        !app.state().modal_stack.is_empty(),
        "terminal close asks as before"
    );
}

#[test]
fn viewer_focus_draws_a_hollow_cursor_without_a_focus_report() {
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
    // Clearing focus when another terminal becomes active is Task 17's
    // `sync_viewer_activation` and is tested there.
    let (mut app, tid) = app_with_viewer();
    app.set_viewer_focused(true);
    app.close_viewer(tid);
    assert!(!app.viewer_focused());
}

#[test]
fn noriba_copy_and_paste_chords_target_the_page_while_it_has_focus() {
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
