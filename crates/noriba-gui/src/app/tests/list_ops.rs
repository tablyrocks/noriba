//! #298 Task 7: opening, inserting and closing sidebar list rows.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use noriba_config::browser::OpenLinksIn;
use noriba_pty::FakePty;
use noriba_viewer::link::{ExternalKind, canonical_link_path};
use noriba_viewer::list::{ListOpen, ListRow};
use noriba_viewer::protocol::{IpcRequest, JumpTarget};

use crate::app::App;
use crate::dispatch::WidgetAction;
use crate::state::ids::TerminalId;
use crate::state::modal::ModalForm;
use crate::state::project::TerminalStatus;
use crate::state::shell_choice::available_picker_shells;

fn setup_fake_app() -> (App, TerminalId, Arc<Mutex<FakePty>>) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    app.enable_fake_spawn_for_test();
    let shell = available_picker_shells()[0].shell;
    let tid = app.spawn_terminal(shell).expect("fake terminal");
    let pty = app.test_fake_spawns()[0].pty.clone();
    (app, tid, pty)
}

fn set_list(app: &mut App, tid: TerminalId, rows: Vec<ListRow>) -> u64 {
    let resp = app.handle_ipc_request(IpcRequest::ListSet {
        terminal: tid.into_uuid().to_string(),
        title: Some("Items".into()),
        rows,
        display_only: false,
    });
    assert!(resp.ok, "{resp:?}");
    app.state().lists.get(tid).expect("list stored").rev
}

fn set_display_only_list(app: &mut App, tid: TerminalId, rows: Vec<ListRow>) -> u64 {
    let resp = app.handle_ipc_request(IpcRequest::ListSet {
        terminal: tid.into_uuid().to_string(),
        title: Some("Items".into()),
        rows,
        display_only: true,
    });
    assert!(resp.ok, "{resp:?}");
    app.state().lists.get(tid).expect("list stored").rev
}

fn outgoing(pty: &Mutex<FakePty>) -> Vec<u8> {
    pty.lock().unwrap().outgoing().to_vec()
}

fn canonical(p: &Path) -> PathBuf {
    canonical_link_path(p).expect("an existing path")
}

fn notices(app: &App) -> Vec<String> {
    app.state()
        .active_notice
        .iter()
        .map(|n| n.text.clone())
        .collect()
}

fn top_form(app: &App) -> Option<&ModalForm> {
    app.modal_stack().last().map(|m| &m.form)
}

fn opened_url(app: &App, tid: TerminalId) -> Option<String> {
    app.state()
        .browser
        .get(tid)
        .map(|b| b.url.as_str().to_owned())
}

fn file_row(label: &str, insert: &str, path: PathBuf, line: Option<u32>) -> ListRow {
    ListRow {
        label: label.into(),
        insert: insert.into(),
        open: Some(ListOpen::File { path, line }),
    }
}

fn url_row(label: &str, url: &str) -> ListRow {
    ListRow {
        label: label.into(),
        insert: url.into(),
        open: Some(ListOpen::Url { url: url.into() }),
    }
}

// --- insert (audit criteria 1, 2) ---

#[test]
fn the_button_types_the_target_as_written_and_never_enter() {
    let (mut app, tid, pty) = setup_fake_app();
    let rev = set_list(
        &mut app,
        tid,
        vec![file_row(
            "a.md",
            "docs/a.md:3",
            std::env::temp_dir().join("a.md"),
            Some(3),
        )],
    );
    app.dispatch(WidgetAction::ListInsertRow { rev, index: 0 });
    assert_eq!(outgoing(&pty), b"docs/a.md:3".to_vec());
}

#[test]
fn with_bracketed_paste_the_target_is_wrapped_and_still_no_enter() {
    let (mut app, tid, pty) = setup_fake_app();
    pty.lock().unwrap().push_incoming(b"\x1b[?2004h");
    let rev = set_list(
        &mut app,
        tid,
        vec![file_row(
            "a.md",
            "docs/a.md:3",
            std::env::temp_dir().join("a.md"),
            Some(3),
        )],
    );
    app.dispatch(WidgetAction::ListInsertRow { rev, index: 0 });
    assert_eq!(outgoing(&pty), b"\x1b[200~docs/a.md:3\x1b[201~".to_vec());
}

#[test]
fn a_row_that_slipped_past_the_checks_is_still_sanitized() {
    let hostile = ListRow {
        label: "bad".into(),
        insert: "a\x1b[201~\nrm -rf ~\r".into(),
        open: Some(ListOpen::Url {
            url: "https://example.com/".into(),
        }),
    };

    // Without bracketed paste.
    let (mut app, tid, pty) = setup_fake_app();
    let rev = app
        .test_state_mut()
        .lists
        .set(tid, None, vec![hostile.clone()]);
    app.dispatch(WidgetAction::ListInsertRow { rev, index: 0 });
    let bytes = outgoing(&pty);
    assert!(!bytes.is_empty());
    assert!(!bytes.contains(&0x1b), "raw ESC in {bytes:?}");
    assert!(!bytes.contains(&b'\r'), "CR in {bytes:?}");
    assert!(!bytes.contains(&b'\n'), "LF in {bytes:?}");

    // With bracketed paste: no ESC or close sequence inside the paste body.
    let (mut app_bp, tid_bp, pty_bp) = setup_fake_app();
    pty_bp.lock().unwrap().push_incoming(b"\x1b[?2004h");
    let rev_bp = app_bp
        .test_state_mut()
        .lists
        .set(tid_bp, None, vec![hostile]);
    app_bp.dispatch(WidgetAction::ListInsertRow {
        rev: rev_bp,
        index: 0,
    });
    let bp_bytes = outgoing(&pty_bp);
    assert!(bp_bytes.starts_with(b"\x1b[200~"), "{bp_bytes:?}");
    assert!(bp_bytes.ends_with(b"\x1b[201~"), "{bp_bytes:?}");
    let inner = &bp_bytes[6..bp_bytes.len() - 6];
    assert!(!inner.contains(&0x1b), "ESC inside paste body: {inner:?}");
    assert!(!inner.contains(&b'\r'), "CR inside paste body: {inner:?}");
    assert!(!inner.contains(&b'\n'), "LF inside paste body: {inner:?}");
}

#[test]
fn an_exited_terminal_gets_nothing() {
    let (mut app, tid, pty) = setup_fake_app();
    let rev = set_list(&mut app, tid, vec![url_row("#1", "https://example.com/")]);
    app.state_mut().find_terminal_mut(tid).unwrap().status = TerminalStatus::Dead {
        exit_code: Some(0),
        signal: None,
    };
    app.dispatch(WidgetAction::ListInsertRow { rev, index: 0 });
    assert!(outgoing(&pty).is_empty());
}

#[test]
fn a_stale_rev_or_an_index_out_of_range_does_nothing() {
    let (mut app, tid, pty) = setup_fake_app();
    let rev = set_list(&mut app, tid, vec![url_row("#1", "https://example.com/")]);
    app.dispatch(WidgetAction::ListInsertRow {
        rev: rev + 1,
        index: 0,
    });
    app.dispatch(WidgetAction::ListInsertRow { rev, index: 9 });
    assert!(outgoing(&pty).is_empty());
}

#[test]
fn the_list_of_a_background_terminal_is_not_reachable() {
    let (mut app, a, pty_a) = setup_fake_app();
    let shell = available_picker_shells()[0].shell;
    let b = app.spawn_terminal(shell).expect("second terminal");
    let pty_b = app.test_fake_spawns()[1].pty.clone();
    let rev_b = set_list(&mut app, b, vec![url_row("#1", "https://example.com/")]);
    app.state_mut().active_terminal = Some(a);
    app.dispatch(WidgetAction::ListInsertRow {
        rev: rev_b,
        index: 0,
    });
    assert!(outgoing(&pty_a).is_empty());
    assert!(outgoing(&pty_b).is_empty());
}

// --- open (audit criteria 3, 4) ---

#[test]
fn a_file_row_opens_in_the_viewer_through_the_probe() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.md");
    std::fs::write(&file, "# a\n\nb\nc\n").unwrap();
    let (mut app, tid, _pty) = setup_fake_app();
    let rev = set_list(
        &mut app,
        tid,
        vec![file_row("a.md", "a.md", file.clone(), None)],
    );
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: false,
    });
    app.test_wait_link_probes();
    let v = app.state().viewer.get(tid).expect("viewer opened");
    assert_eq!(v.path, canonical(&file));
}

#[test]
fn a_file_row_with_a_line_opens_at_that_line() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.md");
    std::fs::write(&file, "one\ntwo\nthree\n").unwrap();
    let (mut app, tid, _pty) = setup_fake_app();
    let rev = set_list(
        &mut app,
        tid,
        vec![file_row("a.md", "a.md:2", file, Some(2))],
    );
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: false,
    });
    app.test_wait_link_probes();
    let v = app.state().viewer.get(tid).expect("viewer opened");
    match &v.jump.as_ref().expect("a jump was set").target {
        JumpTarget::Lines { first, last, .. } => assert_eq!((*first, *last), (2, 2)),
        other => panic!("unexpected jump {other:?}"),
    }
}

#[test]
fn a_missing_file_shows_file_not_found_and_opens_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nope.md");
    let (mut app, tid, _pty) = setup_fake_app();
    let rev = set_list(
        &mut app,
        tid,
        vec![file_row("nope.md", "nope.md", missing, None)],
    );
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: false,
    });
    app.test_wait_link_probes();
    assert!(
        notices(&app)
            .first()
            .is_some_and(|n| n.starts_with("File not found: ")),
        "{:?}",
        notices(&app)
    );
    assert!(app.state().viewer.get(tid).is_none());
}

#[test]
fn a_folder_asks_before_opening_it_outside() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, tid, _pty) = setup_fake_app();
    let rev = set_list(
        &mut app,
        tid,
        vec![file_row("dir", "dir", dir.path().to_path_buf(), None)],
    );
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: false,
    });
    app.test_wait_link_probes();
    assert!(matches!(
        top_form(&app),
        Some(ModalForm::OpenExternal {
            kind: ExternalKind::Folder,
            ..
        })
    ));
}

#[test]
fn a_url_row_with_a_title_label_asks_before_navigating() {
    let (mut app, tid, _pty) = setup_fake_app();
    let rev = set_list(
        &mut app,
        tid,
        vec![url_row("#12 Fix", "https://example.com/i/12")],
    );
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: false,
    });
    assert!(matches!(
        top_form(&app),
        Some(ModalForm::OpenInBrowser { .. })
    ));
    assert_eq!(opened_url(&app, tid), None);
}

#[test]
fn a_url_row_whose_label_is_the_url_opens_without_asking() {
    let (mut app, tid, _pty) = setup_fake_app();
    let rev = set_list(
        &mut app,
        tid,
        vec![url_row(
            "https://example.com/i/12",
            "https://example.com/i/12",
        )],
    );
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: false,
    });
    assert!(app.modal_stack().is_empty());
    assert_eq!(
        opened_url(&app, tid).as_deref(),
        Some("https://example.com/i/12")
    );
}

#[test]
fn shift_sends_a_url_row_to_the_os_browser_confirmation() {
    let (mut app, tid, _pty) = setup_fake_app();
    app.settings.browser.open_links_in = OpenLinksIn::Noriba;
    let rev = set_list(
        &mut app,
        tid,
        vec![url_row(
            "https://example.com/i/12",
            "https://example.com/i/12",
        )],
    );
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: true,
    });
    assert!(matches!(
        top_form(&app),
        Some(ModalForm::OpenExternal {
            kind: ExternalKind::Url,
            ..
        })
    ));
}

#[test]
fn a_display_only_list_inserts_nothing() {
    let (mut app, tid, pty) = setup_fake_app();
    let rev = set_display_only_list(&mut app, tid, vec![url_row("#1", "https://example.com/")]);
    app.dispatch(WidgetAction::ListInsertRow { rev, index: 0 });
    assert!(outgoing(&pty).is_empty());
}

#[test]
fn a_display_only_tab_row_still_opens() {
    let (mut app, tid, _pty) = setup_fake_app();
    let rev = set_display_only_list(
        &mut app,
        tid,
        vec![url_row(
            "https://example.com/i/12",
            "https://example.com/i/12",
        )],
    );
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: false,
    });
    assert_eq!(
        opened_url(&app, tid).as_deref(),
        Some("https://example.com/i/12")
    );
}

#[test]
fn a_second_click_while_the_probe_runs_adds_no_second_job() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.md");
    std::fs::write(&file, "# a\n").unwrap();
    let (mut app, tid, _pty) = setup_fake_app();
    let rev = set_list(&mut app, tid, vec![file_row("a.md", "a.md", file, None)]);
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: false,
    });
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: false,
    });
    assert_eq!(app.link_probes.len(), 1);
    app.test_wait_link_probes();
}

// --- close ---

#[test]
fn the_close_button_removes_the_list_and_a_stale_rev_does_not() {
    let (mut app, tid, _pty) = setup_fake_app();
    let rev = set_list(&mut app, tid, vec![url_row("#1", "https://example.com/")]);
    app.dispatch(WidgetAction::ListClose { rev: rev + 1 });
    assert!(app.state().lists.get(tid).is_some());
    app.dispatch(WidgetAction::ListClose { rev });
    assert!(app.state().lists.get(tid).is_none());
}

// --- focus ---

#[test]
fn inserting_takes_the_keyboard_back_from_the_viewer() {
    let (mut app, tid, pty) = setup_fake_app();
    app.test_disable_viewer_watch();
    app.test_state_mut()
        .viewer
        .open(tid, PathBuf::from("/w/a.md"), true);
    app.set_viewer_focused(true);
    assert!(app.test_viewer_focused());

    let rev = set_list(&mut app, tid, vec![url_row("#1", "https://example.com/")]);
    app.dispatch(WidgetAction::ListInsertRow { rev, index: 0 });
    assert_eq!(outgoing(&pty), b"https://example.com/".to_vec());
    assert!(!app.test_viewer_focused());
}

#[test]
fn inserting_takes_the_keyboard_back_from_the_browser() {
    let (mut app, tid, pty) = setup_fake_app();
    app.set_browser_focused(true);
    assert!(app.test_browser_focused());

    let rev = set_list(&mut app, tid, vec![url_row("#1", "https://example.com/")]);
    app.dispatch(WidgetAction::ListInsertRow { rev, index: 0 });
    assert_eq!(outgoing(&pty), b"https://example.com/".to_vec());
    assert!(!app.test_browser_focused());
}

#[test]
fn open_list_row_enforces_validate_link_web_and_refuses_hostile_urls() {
    // 1. A URL that WebUrl::parse accepts ("https://example.com/a|b") but
    //    validate_link_web refuses (launcher-forbidden '|') must not open or
    //    push a modal when bypassed into state.lists.
    let (mut app, tid, _pty) = setup_fake_app();
    let rev =
        app.test_state_mut()
            .lists
            .set(tid, None, vec![url_row("pipe", "https://example.com/a|b")]);
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: false,
    });
    assert!(app.modal_stack().is_empty());
    assert_eq!(opened_url(&app, tid), None);

    // 2. A hostile non-http(s) URL placed directly into state.lists must not
    //    open or push a modal.
    let rev2 =
        app.test_state_mut()
            .lists
            .set(tid, None, vec![url_row("js", "javascript:alert(1)")]);
    app.dispatch(WidgetAction::ListOpenRow {
        rev: rev2,
        index: 0,
        shift: false,
    });
    assert!(app.modal_stack().is_empty());
    assert_eq!(opened_url(&app, tid), None);
}

#[test]
fn an_idn_url_row_always_asks_even_when_label_matches_url() {
    let (mut app, tid, _pty) = setup_fake_app();
    let rev = set_list(
        &mut app,
        tid,
        vec![url_row(
            "https://xn--e1afmkfd.example/",
            "https://xn--e1afmkfd.example/",
        )],
    );
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: false,
    });
    assert!(matches!(
        top_form(&app),
        Some(ModalForm::OpenInBrowser { .. })
    ));
    assert_eq!(opened_url(&app, tid), None);
}

fn bare_row(label: &str, insert: &str) -> ListRow {
    ListRow {
        label: label.into(),
        insert: insert.into(),
        open: None,
    }
}

#[test]
fn a_row_without_a_target_opens_nothing() {
    let (mut app, tid, pty) = setup_fake_app();
    let rev = set_list(&mut app, tid, vec![bare_row("Mode  Name", "Mode  Name")]);
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift: false,
    });
    app.test_wait_link_probes();
    assert!(app.state().viewer.get(tid).is_none());
    assert!(opened_url(&app, tid).is_none());
    assert!(top_form(&app).is_none());
    assert!(notices(&app).is_empty(), "{:?}", notices(&app));
    assert!(outgoing(&pty).is_empty());
}

#[test]
fn the_button_of_a_row_without_a_target_types_its_text() {
    let (mut app, tid, pty) = setup_fake_app();
    let rev = set_list(&mut app, tid, vec![bare_row("some line", "some line")]);
    app.dispatch(WidgetAction::ListInsertRow { rev, index: 0 });
    assert_eq!(outgoing(&pty), b"some line".to_vec());
}
