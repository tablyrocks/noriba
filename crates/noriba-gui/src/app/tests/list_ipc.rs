use noriba_viewer::list::{ListOpen, ListRow, MAX_ROWS};
use noriba_viewer::protocol::IpcRequest;

use crate::app::App;
use crate::state::shell_choice::available_picker_shells;

fn url_row(label: &str) -> ListRow {
    ListRow {
        label: label.into(),
        insert: "https://example.com/i/1".into(),
        open: Some(ListOpen::Url {
            url: "https://example.com/i/1".into(),
        }),
    }
}

fn set(
    app: &mut App,
    terminal: String,
    rows: Vec<ListRow>,
) -> noriba_viewer::protocol::IpcResponse {
    app.handle_ipc_request(IpcRequest::ListSet {
        terminal,
        title: Some("Issues".into()),
        rows,
        display_only: false,
    })
}

#[test]
fn a_display_only_set_is_stored_with_its_flag() {
    let mut app = App::new_test_app().unwrap();
    let t = app.test_seed_active_terminal();
    let resp = app.handle_ipc_request(IpcRequest::ListSet {
        terminal: t.into_uuid().to_string(),
        title: None,
        rows: vec![url_row("#1")],
        display_only: true,
    });
    assert!(resp.ok, "{resp:?}");
    assert!(app.state().lists.get(t).unwrap().display_only);
}

#[test]
fn set_stores_the_rows_for_the_calling_terminal_only() {
    let mut app = App::new_test_app().unwrap();
    app.enable_fake_spawn_for_test();
    let a = app.test_seed_active_terminal();
    let b = app
        .spawn_terminal(available_picker_shells()[0].shell)
        .expect("second terminal");
    let resp = set(
        &mut app,
        b.into_uuid().to_string(),
        vec![url_row("#1"), url_row("#2")],
    );
    assert!(resp.ok, "{resp:?}");
    assert_eq!(resp.data.as_deref(), Some("2"));
    assert!(app.state().lists.get(a).is_none());
    let list = app.state().lists.get(b).unwrap();
    assert_eq!(list.title.as_deref(), Some("Issues"));
    assert_eq!(list.rows.len(), 2);
}

#[test]
fn a_refused_list_leaves_the_previous_one_untouched() {
    let mut app = App::new_test_app().unwrap();
    let t = app.test_seed_active_terminal();
    let id = t.into_uuid().to_string();
    assert!(set(&mut app, id.clone(), vec![url_row("keep")]).ok);
    let rev = app.state().lists.get(t).unwrap().rev;

    let mut bad = url_row("x");
    bad.insert = "rm -rf ~\n".into();
    let resp = set(&mut app, id.clone(), vec![bad]);
    assert_eq!(
        resp.error.as_deref(),
        Some("list set: row 1: the target has a hidden or control character")
    );

    let many = (0..=MAX_ROWS).map(|_| url_row("x")).collect();
    assert!(
        set(&mut app, id.clone(), many)
            .error
            .unwrap()
            .starts_with("list set: too many rows")
    );

    let relative = ListRow {
        label: "a".into(),
        insert: "a.md".into(),
        open: Some(ListOpen::File {
            path: "a.md".into(),
            line: None,
        }),
    };
    assert!(
        set(&mut app, id, vec![relative])
            .error
            .unwrap()
            .contains("not absolute")
    );

    let list = app.state().lists.get(t).unwrap();
    assert_eq!((list.rev, list.rows[0].label.as_str()), (rev, "keep"));
}

#[test]
fn clear_an_empty_set_and_closing_the_terminal_all_drop_the_list() {
    let mut app = App::new_test_app().unwrap();
    app.enable_fake_spawn_for_test();
    let t = app.test_seed_active_terminal();
    let id = t.into_uuid().to_string();
    assert!(set(&mut app, id.clone(), vec![url_row("a")]).ok);
    assert!(
        app.handle_ipc_request(IpcRequest::ListClear {
            terminal: id.clone()
        })
        .ok
    );
    assert!(app.state().lists.get(t).is_none());
    // Clearing a terminal without a list is not an error.
    assert!(
        app.handle_ipc_request(IpcRequest::ListClear {
            terminal: id.clone()
        })
        .ok
    );

    assert!(set(&mut app, id.clone(), vec![url_row("a")]).ok);
    let empty = set(&mut app, id.clone(), Vec::new());
    assert_eq!(empty.data.as_deref(), Some("0"));
    assert!(app.state().lists.get(t).is_none());

    assert!(set(&mut app, id, vec![url_row("a")]).ok);
    app.test_state_mut().close_terminal(t);
    assert!(app.state().lists.get(t).is_none());
}

#[test]
fn an_unknown_terminal_is_refused() {
    let mut app = App::new_test_app().unwrap();
    app.test_seed_active_terminal();
    let other = uuid::Uuid::new_v4().to_string();
    assert_eq!(
        set(&mut app, other.clone(), vec![url_row("a")])
            .error
            .as_deref(),
        Some("unknown terminal")
    );
    let resp = app.handle_ipc_request(IpcRequest::ListClear { terminal: other });
    assert_eq!(resp.error.as_deref(), Some("unknown terminal"));
}

#[test]
fn a_file_path_with_a_hidden_character_is_refused_and_leaves_the_list_untouched() {
    let mut app = App::new_test_app().unwrap();
    let t = app.test_seed_active_terminal();
    let id = t.into_uuid().to_string();
    assert!(set(&mut app, id.clone(), vec![url_row("keep")]).ok);
    let rev = app.state().lists.get(t).unwrap().rev;

    let root = if cfg!(windows) { r"C:\w\" } else { "/w/" };
    for name in ["x\u{202e}cod.xlsx", "x\x1b[2Jy.md"] {
        // The label and the insert text are clean: only the path is not.
        let row = ListRow {
            label: "a".into(),
            insert: "a.md".into(),
            open: Some(ListOpen::File {
                path: format!("{root}{name}").into(),
                line: None,
            }),
        };
        let resp = set(&mut app, id.clone(), vec![row]);
        assert_eq!(
            resp.error.as_deref(),
            Some("list set: row 1: the file path has a hidden or control character"),
            "{name:?}"
        );
    }

    let list = app.state().lists.get(t).unwrap();
    assert_eq!((list.rev, list.rows[0].label.as_str()), (rev, "keep"));
}

#[test]
fn unopenable_url_row_is_refused_and_leaves_previous_list_untouched() {
    let mut app = App::new_test_app().unwrap();
    let t = app.test_seed_active_terminal();
    let id = t.into_uuid().to_string();
    assert!(set(&mut app, id.clone(), vec![url_row("keep")]).ok);
    let rev = app.state().lists.get(t).unwrap().rev;

    let bad_url = ListRow {
        label: "bad".into(),
        insert: "https://example.com/a|b".into(),
        open: Some(ListOpen::Url {
            url: "https://example.com/a|b".into(),
        }),
    };
    let resp = set(&mut app, id.clone(), vec![url_row("good"), bad_url]);
    assert!(!resp.ok);
    assert_eq!(
        resp.error.as_deref(),
        Some("list set: row 2: the URL cannot be opened")
    );

    let list = app.state().lists.get(t).unwrap();
    assert_eq!((list.rev, list.rows[0].label.as_str()), (rev, "keep"));

    assert!(set(&mut app, id, vec![url_row("good1"), url_row("good2")]).ok);
}

#[test]
fn a_row_without_a_target_is_accepted_and_stored() {
    let mut app = App::new_test_app().unwrap();
    let t = app.test_seed_active_terminal();
    let bare = ListRow {
        label: "Mode  Name".into(),
        insert: "Mode  Name".into(),
        open: None,
    };
    let resp = set(
        &mut app,
        t.into_uuid().to_string(),
        vec![bare.clone(), url_row("#1")],
    );
    assert!(resp.ok, "{resp:?}");
    let list = app.state().lists.get(t).unwrap();
    assert_eq!(list.rows[0], bare);
    assert_eq!(list.rows.len(), 2);
}
