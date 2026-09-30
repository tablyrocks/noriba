//! QA START-002 / START-003: what a close request (the window's close
//! button, Cmd+Q, the noriba ▸ Quit item, Dock ▸ Quit all funnel into
//! `App::on_close_request`) does. Runs on both OSes against a headless test
//! `App`; the quit request is observed through the test window's
//! `post_quit` counter and the workspace is saved into a `TempDir`.

use std::time::{Duration, Instant};

use tempfile::TempDir;

use noriba_config::workspace_io::{self, WorkspacePath};
use noriba_gui::app::App;
use noriba_gui::state::persist::{SaveHandle, snapshot};

fn top_modal_kind(app: &App) -> Option<&'static str> {
    app.modal_stack().last().map(|m| m.form.kind_name())
}

/// Run the modal's closing animation to its end (it pops the modal and then
/// runs the confirmed action).
fn finish_modal_animation(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !app.modal_stack().is_empty() && Instant::now() < deadline {
        app.drive_modal_animation();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(app.modal_stack().is_empty(), "the modal closed in time");
}

#[test]
fn close_request_with_live_terminals_asks_for_confirmation() {
    let mut app = App::new_test_app().expect("test app");
    app.test_seed_fake_session();
    app.test_seed_fake_session();

    app.on_close_request();

    assert_eq!(top_modal_kind(&app), Some("ExitApp"));
    assert_eq!(app.test_quit_requests(), 0, "nothing quits before Confirm");
}

#[test]
fn cancelling_the_exit_modal_keeps_the_terminals_running() {
    let mut app = App::new_test_app().expect("test app");
    let (tid, _fake) = app.test_seed_fake_session();
    app.on_close_request();
    assert_eq!(top_modal_kind(&app), Some("ExitApp"));

    app.close_top_modal_cancel();
    finish_modal_animation(&mut app);

    assert_eq!(app.test_quit_requests(), 0);
    assert_eq!(app.state().live_terminal_count(), 1);
    assert_eq!(app.state().active_terminal, Some(tid));
}

#[test]
fn confirming_the_exit_modal_saves_the_workspace_and_quits() {
    let mut app = App::new_test_app().expect("test app");
    let (tid, _fake) = app.test_seed_fake_session();

    let dir = TempDir::new().unwrap();
    let path = WorkspacePath {
        file: dir.path().join("workspace.toml"),
    };
    let handle = SaveHandle::spawn(path.file.clone());
    handle.mark_dirty(snapshot(app.state()));
    app.save = Some(handle);

    app.on_close_request();
    assert_eq!(top_modal_kind(&app), Some("ExitApp"));
    // The destructive button sits at ordinal 1 (Cancel is the default focus).
    app.modal_stack_mut()[0].focused_ordinal = 1;
    // The 500 ms debounce has not fired yet, so only Confirm's synchronous
    // flush can create the file below.
    assert!(
        !path.file.exists(),
        "the workspace must not be on disk before Confirm (the debounce would mask a missing flush)"
    );
    app.confirm_top_modal();
    finish_modal_animation(&mut app);

    assert_eq!(app.test_quit_requests(), 1, "Confirm requests one quit");
    let saved = workspace_io::load(&path).expect("the workspace was flushed before quitting");
    let terminals: usize = saved.projects.iter().map(|p| p.terminals.len()).sum();
    assert_eq!(terminals, 1);
    assert_eq!(saved.active_terminal, Some(tid.into_uuid()));
}

#[test]
fn close_request_with_no_terminals_quits_at_once_without_a_modal() {
    let mut app = App::new_test_app().expect("test app");
    assert_eq!(app.state().live_terminal_count(), 0);

    app.on_close_request();

    assert!(app.modal_stack().is_empty(), "no confirmation is asked");
    assert_eq!(app.test_quit_requests(), 1);
}
