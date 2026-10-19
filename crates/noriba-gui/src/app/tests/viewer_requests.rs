use noriba_viewer::protocol::IpcRequest;

use crate::app::App;
use crate::dispatch::WidgetAction;
use crate::state::shell_choice::available_picker_shells;

fn temp_md(dir: &tempfile::TempDir, name: &str) -> std::path::PathBuf {
    let p = dir.path().join(name);
    std::fs::write(&p, "# x\n").unwrap();
    p
}

#[test]
fn open_from_a_background_terminal_marks_it_unseen_and_does_not_switch() {
    let mut app = App::new_test_app().unwrap();
    app.enable_fake_spawn_for_test();
    let a = app.test_seed_active_terminal();
    let b = app
        .spawn_terminal(available_picker_shells()[0].shell)
        .expect("second terminal");
    app.dispatch(WidgetAction::SelectTerminal(a));
    let dir = tempfile::tempdir().unwrap();
    let resp = app.handle_ipc_request(IpcRequest::Open {
        terminal: b.into_uuid().to_string(),
        path: temp_md(&dir, "b.md"),
    });
    assert!(resp.ok, "{resp:?}");
    assert!(app.state().viewer.has_unseen(b));
    assert_eq!(app.state().active_terminal, Some(a));
}

#[test]
fn open_rejects_unknown_terminals_missing_files_and_non_markdown() {
    let mut app = App::new_test_app().unwrap();
    let t = app.test_seed_active_terminal().into_uuid().to_string();
    let dir = tempfile::tempdir().unwrap();
    let unknown = app.handle_ipc_request(IpcRequest::Open {
        terminal: uuid::Uuid::new_v4().to_string(),
        path: temp_md(&dir, "a.md"),
    });
    assert_eq!(unknown.error.as_deref(), Some("unknown terminal"));
    let missing = app.handle_ipc_request(IpcRequest::Open {
        terminal: t.clone(),
        path: dir.path().join("none.md"),
    });
    assert!(missing.error.unwrap().starts_with("no such file: "));
    let txt = dir.path().join("a.png");
    std::fs::write(&txt, "x").unwrap();
    let not_md = app.handle_ipc_request(IpcRequest::Open {
        terminal: t,
        path: txt,
    });
    assert!(
        not_md
            .error
            .unwrap()
            .starts_with("not a viewable file (.md / .markdown / .pdf): ")
    );
}

#[test]
fn close_removes_the_viewer_and_answers_ok_even_when_none_is_open() {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let t = tid.into_uuid().to_string();
    assert!(
        app.handle_ipc_request(IpcRequest::Close {
            terminal: t.clone()
        })
        .ok
    );
    let dir = tempfile::tempdir().unwrap();
    app.handle_ipc_request(IpcRequest::Open {
        terminal: t.clone(),
        path: temp_md(&dir, "a.md"),
    });
    assert!(app.handle_ipc_request(IpcRequest::Close { terminal: t }).ok);
    assert!(app.state().viewer.get(tid).is_none());
}
