use noriba_viewer::protocol::IpcRequest;

use crate::app::App;
use crate::dispatch::WidgetAction;
use crate::state::shell_choice::available_picker_shells;

fn two_terminals() -> (
    App,
    crate::state::ids::TerminalId,
    crate::state::ids::TerminalId,
) {
    let mut app = App::new_test_app().unwrap();
    app.enable_fake_spawn_for_test();
    let a = app.test_seed_active_terminal();
    let b = app
        .spawn_terminal(available_picker_shells()[0].shell)
        .expect("second terminal");
    app.dispatch(WidgetAction::SelectTerminal(a));
    (app, a, b)
}

fn open_in(app: &mut App, tid: crate::state::ids::TerminalId, dir: &tempfile::TempDir) {
    let md = dir.path().join("b.md");
    std::fs::write(&md, "# b\n").unwrap();
    let resp = app.handle_ipc_request(IpcRequest::Open {
        terminal: tid.into_uuid().to_string(),
        path: md,
        at: None,
    });
    assert!(resp.ok, "{resp:?}");
}

#[test]
fn activating_the_terminal_clears_the_badge_and_shows_the_viewer() {
    let (mut app, a, b) = two_terminals();
    let dir = tempfile::tempdir().unwrap();
    open_in(&mut app, b, &dir);
    assert!(app.state().viewer.has_unseen(b));
    assert_eq!(app.state().active_terminal, Some(a), "no focus stealing");
    app.sync_viewer_activation();
    app.test_layout_frame();
    assert!(app.state().viewer.has_unseen(b), "still in the background");
    assert!(
        app.test_viewer_split().is_none(),
        "the active terminal has no viewer"
    );
    app.dispatch(WidgetAction::SelectTerminal(b));
    app.sync_viewer_activation();
    app.test_layout_frame();
    assert!(!app.state().viewer.has_unseen(b));
    assert!(app.test_viewer_split().is_some());
}

#[test]
fn switching_terminals_clears_viewer_focus() {
    let (mut app, a, b) = two_terminals();
    let dir = tempfile::tempdir().unwrap();
    open_in(&mut app, a, &dir);
    app.sync_viewer_activation();
    app.set_viewer_focused(true);
    app.sync_viewer_activation();
    assert!(app.test_viewer_focused(), "no change of active terminal");
    app.dispatch(WidgetAction::SelectTerminal(b));
    app.sync_viewer_activation();
    assert!(!app.test_viewer_focused());
}

#[test]
fn closing_the_active_terminal_whose_viewer_has_focus_clears_viewer_focus() {
    let (mut app, a, _b) = two_terminals();
    let dir = tempfile::tempdir().unwrap();
    open_in(&mut app, a, &dir);
    app.sync_viewer_activation();
    app.set_viewer_focused(true);
    app.close_terminal(a);
    assert_ne!(app.state().active_terminal, Some(a));
    app.sync_viewer_activation();
    assert!(!app.test_viewer_focused());
}

#[test]
fn a_viewer_opened_through_open_viewer_is_not_watched_again_on_activation() {
    let (mut app, _a, b) = two_terminals();
    let dir = tempfile::tempdir().unwrap();
    open_in(&mut app, b, &dir);
    let generation = app.state().viewer.get(b).unwrap().generation;
    assert!(app.test_viewer_is_watched(b, generation));
}

#[test]
fn a_restored_viewer_starts_watching_when_its_terminal_becomes_active() {
    let (mut app, _a, b) = two_terminals();
    let dir = tempfile::tempdir().unwrap();
    let md = dir.path().join("r.md");
    std::fs::write(&md, "# r\n").unwrap();
    // As after a workspace restore: state only, nothing handed to the loader.
    app.test_state_mut().viewer.open(b, md, false);
    let generation = app.state().viewer.get(b).unwrap().generation;
    app.sync_viewer_activation();
    assert!(!app.test_viewer_is_watched(b, generation));
    app.dispatch(WidgetAction::SelectTerminal(b));
    app.sync_viewer_activation();
    assert!(app.test_viewer_is_watched(b, generation));
}

#[test]
fn closing_a_background_terminals_viewer_keeps_the_active_viewers_focus() {
    let (mut app, a, b) = two_terminals();
    let dir_a = tempfile::tempdir().unwrap();
    let dir_b = tempfile::tempdir().unwrap();
    open_in(&mut app, a, &dir_a);
    open_in(&mut app, b, &dir_b);
    app.sync_viewer_activation();
    app.set_viewer_focused(true);
    // `noriba-cli close` run in the background terminal b.
    let resp = app.handle_ipc_request(IpcRequest::Close {
        terminal: b.into_uuid().to_string(),
        slot: None,
    });
    assert!(resp.ok, "{resp:?}");
    assert!(app.state().viewer.get(b).is_none());
    assert!(app.test_viewer_focused(), "a's viewer keeps its focus");
    // Closing the active terminal's own viewer does clear it.
    let resp = app.handle_ipc_request(IpcRequest::Close {
        terminal: a.into_uuid().to_string(),
        slot: None,
    });
    assert!(resp.ok, "{resp:?}");
    assert!(!app.test_viewer_focused());
}
