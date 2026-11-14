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
        at: None,
    });
    assert!(resp.ok, "{resp:?}");
    assert!(app.state().viewer.has_unseen(b));
    assert_eq!(app.state().active_terminal, Some(a));
}

#[test]
fn open_rejects_unknown_terminals_and_missing_files_and_opens_images() {
    let mut app = App::new_test_app().unwrap();
    let t = app.test_seed_active_terminal().into_uuid().to_string();
    let dir = tempfile::tempdir().unwrap();
    let unknown = app.handle_ipc_request(IpcRequest::Open {
        terminal: uuid::Uuid::new_v4().to_string(),
        path: temp_md(&dir, "a.md"),
        at: None,
    });
    assert_eq!(unknown.error.as_deref(), Some("unknown terminal"));
    let missing = app.handle_ipc_request(IpcRequest::Open {
        terminal: t.clone(),
        path: dir.path().join("none.md"),
        at: None,
    });
    assert!(missing.error.unwrap().starts_with("no such file: "));
    let txt = dir.path().join("a.txt");
    std::fs::write(&txt, "x").unwrap();
    let text = app.handle_ipc_request(IpcRequest::Open {
        terminal: t.clone(),
        path: txt.clone(),
        at: None,
    });
    assert!(text.ok, "a text file opens as source: {:?}", text.error);
    let tid = app.state().active_terminal.unwrap();
    assert_eq!(app.state().viewer.get(tid).unwrap().path, txt);
    let png = dir.path().join("a.png");
    std::fs::write(&png, "x").unwrap();
    let image = app.handle_ipc_request(IpcRequest::Open {
        terminal: t,
        path: png,
        at: None,
    });
    assert!(image.ok, "an image opens: {:?}", image.error);
    assert!(app.state().viewer.get(tid).unwrap().path.ends_with("a.png"));
}

#[test]
fn an_image_refuses_a_line_or_page_and_has_no_outline() {
    use noriba_viewer::location::Location;
    let mut app = App::new_test_app().unwrap();
    let t = app.test_seed_active_terminal().into_uuid().to_string();
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("a.png");
    std::fs::write(&png, "x").unwrap();
    for at in [
        Location::Lines {
            first: 12,
            last: 12,
        },
        Location::Pages { first: 1, last: 1 },
    ] {
        let r = app.handle_ipc_request(IpcRequest::Open {
            terminal: t.clone(),
            path: png.clone(),
            at: Some(at),
        });
        assert_eq!(
            r.error.as_deref(),
            Some("an image has no lines or pages to address"),
            "{at:?}"
        );
    }
    let opened = app.handle_ipc_request(IpcRequest::Open {
        terminal: t.clone(),
        path: png,
        at: None,
    });
    assert!(opened.ok, "{opened:?}");
    let goto = app.handle_ipc_request(IpcRequest::Goto {
        terminal: t.clone(),
        at: Location::Lines { first: 1, last: 1 },
    });
    assert_eq!(
        goto.error.as_deref(),
        Some("an image has no lines or pages to address")
    );
    let find = app.handle_ipc_request(IpcRequest::Find {
        terminal: t.clone(),
        query: "x".into(),
        list: false,
        nth: None,
    });
    assert_eq!(
        find.error.as_deref(),
        Some("an image has no lines or pages to address"),
        "an image is never searched as a PDF"
    );
    let tid = app.state().active_terminal.unwrap();
    let generation = app.state().viewer.get(tid).unwrap().generation;
    app.test_apply_load_event(crate::viewer::watch::LoadEvent::Loaded {
        key: crate::viewer::watch::WatchKey { tid, generation },
        content: std::sync::Arc::new(crate::viewer::state::DocContent::Image {
            bytes: b"x".to_vec(),
            mime: "image/png",
            digest: 1,
        }),
    });
    let loaded = app.handle_ipc_request(IpcRequest::Find {
        terminal: t.clone(),
        query: "x".into(),
        list: false,
        nth: None,
    });
    assert_eq!(
        loaded.error.as_deref(),
        Some("an image has no lines or pages to address"),
        "a loaded image is refused too, not parked as a PDF search"
    );
    assert!(app.state().viewer.get(tid).unwrap().page_request.is_none());
    let outline = app.handle_ipc_request(IpcRequest::Outline { terminal: t });
    assert!(outline.ok, "{outline:?}");
    assert_eq!(outline.data.as_deref(), Some("no outline (image)"));
}

#[test]
fn a_markdown_link_to_a_source_file_inside_the_folder_opens_it_as_code_and_an_image_link_opens_the_image()
 {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let t = tid.into_uuid().to_string();
    let dir = tempfile::tempdir().unwrap();
    let doc = temp_md(&dir, "doc.md");
    std::fs::create_dir(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(dir.path().join("x.png"), "x").unwrap();
    let open_doc = |app: &mut App| {
        assert!(
            app.handle_ipc_request(IpcRequest::Open {
                terminal: t.clone(),
                path: doc.clone(),
                at: None,
            })
            .ok
        );
    };
    open_doc(&mut app);
    app.on_viewer_message(r#"{"kind":"link","href":"src/main.rs"}"#);
    assert!(
        app.state()
            .viewer
            .get(tid)
            .unwrap()
            .path
            .ends_with("main.rs")
    );
    open_doc(&mut app);
    app.on_viewer_message(r#"{"kind":"link","href":"x.png"}"#);
    assert!(app.state().viewer.get(tid).unwrap().path.ends_with("x.png"));
}

#[test]
fn viewer_surface_declares_the_bytes_of_an_image() {
    use crate::viewer::state::DocContent;
    use crate::viewer::watch::{LoadEvent, WatchKey};
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("a.png");
    std::fs::write(&png, b"\x89PNG").unwrap();
    let r = app.handle_ipc_request(IpcRequest::Open {
        terminal: tid.into_uuid().to_string(),
        path: png,
        at: None,
    });
    assert!(r.ok, "{:?}", r.error);
    let generation = app.state().viewer.get(tid).unwrap().generation;
    app.test_apply_load_event(LoadEvent::Loaded {
        key: WatchKey { tid, generation },
        content: std::sync::Arc::new(DocContent::Image {
            bytes: b"\x89PNG".to_vec(),
            mime: "image/png",
            digest: 1,
        }),
    });
    app.resize(1600, 900);
    app.render().expect("render");
    let spec = app.viewer_surface().expect("surface");
    assert_eq!(
        spec.pdf.as_ref().map(|b| (b.version, b.bytes())),
        Some((spec.doc_version, &b"\x89PNG"[..]))
    );
}

#[test]
fn close_removes_the_viewer_and_answers_ok_even_when_none_is_open() {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let t = tid.into_uuid().to_string();
    assert!(
        app.handle_ipc_request(IpcRequest::Close {
            terminal: t.clone(),
            slot: None,
        })
        .ok
    );
    let dir = tempfile::tempdir().unwrap();
    app.handle_ipc_request(IpcRequest::Open {
        terminal: t.clone(),
        path: temp_md(&dir, "a.md"),
        at: None,
    });
    assert!(
        app.handle_ipc_request(IpcRequest::Close {
            terminal: t,
            slot: None
        })
        .ok
    );
    assert!(app.state().viewer.get(tid).is_none());
}

fn image_app() -> (
    App,
    crate::state::ids::TerminalId,
    String,
    tempfile::TempDir,
) {
    use crate::viewer::state::DocContent;
    use crate::viewer::watch::{LoadEvent, WatchKey};
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let t = tid.into_uuid().to_string();
    let dir = tempfile::tempdir().unwrap();
    app.test_set_terminal_cwd(tid, dir.path().to_str().unwrap());
    let png = dir.path().join("a.png");
    std::fs::write(&png, "x").unwrap();
    let r = app.handle_ipc_request(IpcRequest::Open {
        terminal: t.clone(),
        path: png,
        at: None,
    });
    assert!(r.ok, "{r:?}");
    let generation = app.state().viewer.get(tid).unwrap().generation;
    app.test_apply_load_event(LoadEvent::Loaded {
        key: WatchKey { tid, generation },
        content: std::sync::Arc::new(DocContent::Image {
            bytes: vec![1],
            mime: "image/png",
            digest: 1,
        }),
    });
    (app, tid, t, dir)
}

fn view_status_text(app: &mut App, t: &str) -> String {
    app.handle_ipc_request(IpcRequest::ViewStatus {
        terminal: t.to_string(),
        slot: None,
    })
    .data
    .expect("status data")
}

#[test]
fn image_messages_update_the_view_and_the_status_for_the_shown_version_only() {
    use crate::viewer::state::{DocStatus, ImageView};
    let (mut app, tid, t, _dir) = image_app();
    let v = app.state().viewer.get(tid).unwrap().version;
    app.on_viewer_message(&format!(
        r#"{{"kind":"image-info","version":{v},"width":1200,"height":800}}"#
    ));
    assert!(view_status_text(&mut app, &t).ends_with("a.png (PNG 1200×800, fit)"));
    app.on_viewer_message(&format!(
        r#"{{"kind":"image-view","version":{v},"zoom":0.75,"x_ratio":0.5,"y_ratio":0.25}}"#
    ));
    let expected = ImageView {
        width: 1200,
        height: 800,
        zoom: Some(0.75),
        x_ratio: 0.5,
        y_ratio: 0.25,
    };
    assert_eq!(
        app.state().viewer.get(tid).unwrap().image_view,
        Some(expected)
    );
    assert!(view_status_text(&mut app, &t).ends_with("(PNG 1200×800, 75%)"));
    let stale = v + 1;
    app.on_viewer_message(&format!(
        r#"{{"kind":"image-view","version":{stale},"zoom":0.1,"x_ratio":0,"y_ratio":0}}"#
    ));
    app.on_viewer_message(&format!(
        r#"{{"kind":"image-info","version":{stale},"width":1,"height":1}}"#
    ));
    app.on_viewer_message(&format!(r#"{{"kind":"image-error","version":{stale}}}"#));
    assert_eq!(
        app.state().viewer.get(tid).unwrap().image_view,
        Some(expected)
    );
    assert_eq!(
        app.state().viewer.get(tid).unwrap().status,
        DocStatus::Ready
    );
    app.on_viewer_message(&format!(r#"{{"kind":"image-error","version":{v}}}"#));
    let s = app.state().viewer.get(tid).unwrap();
    assert_eq!(s.status, DocStatus::NotImage);
    assert_eq!(
        crate::viewer::surface::status_text(&s.status).as_deref(),
        Some("Cannot decode this image")
    );
    assert!(view_status_text(&mut app, &t).ends_with("a.png (PNG; cannot be decoded)"));
}

#[test]
fn an_image_not_yet_shown_reports_not_shown_yet() {
    let (mut app, _tid, t, _dir) = image_app();
    assert!(view_status_text(&mut app, &t).ends_with("a.png (PNG; not shown yet)"));
}
