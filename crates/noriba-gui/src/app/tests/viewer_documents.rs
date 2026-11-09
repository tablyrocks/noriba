use std::sync::Arc;

use crate::app::App;
use crate::dispatch::WidgetAction;
use crate::viewer::state::{DocContent, DocStatus, ViewMode};
use crate::viewer::watch::{LoadEvent, WatchKey};

fn markdown_raw(c: &DocContent) -> &str {
    match c {
        DocContent::Markdown { raw, .. } => raw,
        DocContent::Pdf { .. }
        | DocContent::Code { .. }
        | DocContent::Image { .. }
        | DocContent::Mermaid { .. } => {
            panic!("expected Markdown content")
        }
    }
}

fn markdown_html(c: &DocContent) -> &str {
    match c {
        DocContent::Markdown { html, .. } => html,
        DocContent::Pdf { .. }
        | DocContent::Code { .. }
        | DocContent::Image { .. }
        | DocContent::Mermaid { .. } => {
            panic!("expected Markdown content")
        }
    }
}

#[test]
fn a_stale_generation_result_is_dropped() {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let g1 = app
        .test_state_mut()
        .viewer
        .open(tid, "/w/a.md".into(), true);
    let _g2 = app
        .test_state_mut()
        .viewer
        .open(tid, "/w/b.md".into(), true);
    app.test_apply_load_event(LoadEvent::Loaded {
        key: WatchKey {
            tid,
            generation: g1,
        },
        content: Arc::new(DocContent::Markdown {
            html: "<p>old</p>".into(),
            raw: "old".into(),
        }),
    });
    let s = app.state().viewer.get(tid).unwrap();
    assert!(s.content.is_none());
    assert_eq!(s.status, DocStatus::Loading);
}

#[test]
fn a_failed_reload_keeps_the_previous_content() {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let g = app
        .test_state_mut()
        .viewer
        .open(tid, "/w/a.md".into(), true);
    let key = WatchKey { tid, generation: g };
    app.test_apply_load_event(LoadEvent::Loaded {
        key,
        content: Arc::new(DocContent::Markdown {
            html: "<p>a</p>".into(),
            raw: "a".into(),
        }),
    });
    let loaded = app.state().viewer.get(tid).unwrap().version;
    app.test_apply_load_event(LoadEvent::Failed {
        key,
        error: "locked".into(),
    });
    let s = app.state().viewer.get(tid).unwrap();
    assert_eq!(markdown_raw(s.content.as_ref().unwrap()), "a");
    assert_eq!(s.version, loaded, "a failed reload is not a new document");
}

#[test]
fn deletion_after_content_is_deleted_and_before_content_is_not_found() {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let g = app
        .test_state_mut()
        .viewer
        .open(tid, "/w/a.md".into(), true);
    let key = WatchKey { tid, generation: g };
    app.test_apply_load_event(LoadEvent::Missing { key });
    assert_eq!(
        app.state().viewer.get(tid).unwrap().status,
        DocStatus::NotFound
    );
    app.test_apply_load_event(LoadEvent::Loaded {
        key,
        content: Arc::new(DocContent::Markdown {
            html: "<p>a</p>".into(),
            raw: "a".into(),
        }),
    });
    app.test_apply_load_event(LoadEvent::Missing { key });
    let s = app.state().viewer.get(tid).unwrap();
    assert_eq!(s.status, DocStatus::Deleted);
    assert_eq!(
        markdown_raw(s.content.as_ref().unwrap()),
        "a",
        "the last content stays on screen"
    );
}

#[test]
fn an_update_of_the_active_terminal_wakes_the_anim_tick_for_the_flash() {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let g = app
        .test_state_mut()
        .viewer
        .open(tid, "/w/a.md".into(), true);
    let key = WatchKey { tid, generation: g };
    let doc = |s: &str| {
        Arc::new(DocContent::Markdown {
            html: format!("<p>{s}</p>"),
            raw: s.into(),
        })
    };
    app.test_apply_load_event(LoadEvent::Loaded {
        key,
        content: doc("a"),
    });
    assert!(app.state().viewer.get(tid).unwrap().updated_at.is_none());
    assert!(!app.wants_anim_tick());
    app.test_apply_load_event(LoadEvent::Loaded {
        key,
        content: doc("b"),
    });
    assert!(app.state().viewer.get(tid).unwrap().updated_at.is_some());
    // The App-level predicate, not the process-wide flag that every App in
    // this test binary writes.
    assert!(app.wants_anim_tick());
}

#[test]
fn open_viewer_loads_the_file_through_phase_a() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.md");
    std::fs::write(&f, "# Hi\n").unwrap();
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    app.open_viewer(tid, f);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.state().viewer.get(tid).unwrap().content.is_none() && std::time::Instant::now() < end
    {
        app.sync_viewer_documents();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let s = app.state().viewer.get(tid).unwrap();
    assert_eq!(s.status, DocStatus::Ready);
    assert!(markdown_html(s.content.as_ref().unwrap()).contains("<h1"));
    app.close_viewer(tid);
    assert!(app.state().viewer.get(tid).is_none());
}

fn load(app: &mut App, tid: crate::state::ids::TerminalId, generation: u64, body: &str) {
    app.test_apply_load_event(LoadEvent::Loaded {
        key: WatchKey { tid, generation },
        content: Arc::new(DocContent::Markdown {
            html: format!("<p>{body}</p>"),
            raw: body.into(),
        }),
    });
}

/// Opening another file in the same terminal must give its document a
/// version the page has never seen; the version used to restart at 0 per
/// open, so the second file's first load reused the first file's version
/// and the page kept showing the first file.
#[test]
fn reopening_in_the_same_terminal_never_reuses_a_document_version() {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let g1 = app
        .test_state_mut()
        .viewer
        .open(tid, "/w/a.md".into(), true);
    load(&mut app, tid, g1, "a");
    let v_a = app.state().viewer.get(tid).unwrap().version;
    let g2 = app
        .test_state_mut()
        .viewer
        .open(tid, "/w/b.md".into(), true);
    let v_open = app.state().viewer.get(tid).unwrap().version;
    load(&mut app, tid, g2, "b");
    let v_b = app.state().viewer.get(tid).unwrap().version;
    assert!(
        v_open != v_a && v_b != v_a && v_b != v_open,
        "{v_a} {v_open} {v_b}"
    );
}

/// The same after closing the viewer and opening a file again.
#[test]
fn reopening_after_a_close_never_reuses_a_document_version() {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let g1 = app
        .test_state_mut()
        .viewer
        .open(tid, "/w/a.md".into(), true);
    load(&mut app, tid, g1, "a");
    let v_a = app.state().viewer.get(tid).unwrap().version;
    app.test_state_mut().viewer.close(tid, true);
    let g2 = app
        .test_state_mut()
        .viewer
        .open(tid, "/w/b.md".into(), true);
    load(&mut app, tid, g2, "b");
    let v_b = app.state().viewer.get(tid).unwrap().version;
    assert_ne!(v_a, v_b);
}

#[test]
fn a_binary_load_event_sets_the_binary_status_and_keeps_the_content() {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let g = app
        .test_state_mut()
        .viewer
        .open(tid, "/w/a.bin".into(), true);
    let key = WatchKey { tid, generation: g };
    app.test_apply_load_event(LoadEvent::Loaded {
        key,
        content: Arc::new(DocContent::Code {
            text: "old".into(),
            language: "plaintext",
            highlight: true,
        }),
    });
    app.test_apply_load_event(LoadEvent::Binary { key });
    let s = app.state().viewer.get(tid).unwrap();
    assert_eq!(s.status, DocStatus::Binary);
    assert!(s.content.is_some());
}

#[test]
fn standalone_mermaid_loads_as_mermaid_kind() {
    let dir = tempfile::tempdir().unwrap();
    let mmd = dir.path().join("arch.mmd");
    std::fs::write(&mmd, b"graph TD\nA-->B").unwrap();
    let kind = noriba_viewer::resolve::document_kind(&mmd);
    assert_eq!(kind, noriba_viewer::resolve::DocumentKind::Mermaid);
    assert_eq!(kind.label(&mmd), "Mermaid");
    assert!(!kind.has_lines());

    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let g = app.test_state_mut().viewer.open(tid, mmd, true);
    let key = WatchKey { tid, generation: g };
    let content = Arc::new(DocContent::Mermaid {
        text: "graph TD\nA-->B".into(),
    });
    app.test_apply_load_event(LoadEvent::Loaded {
        key,
        content: content.clone(),
    });
    let s = app.state().viewer.get(tid).unwrap();
    assert_eq!(s.status, DocStatus::Ready);
    assert_eq!(s.content, Some(content));
}

#[test]
fn markdown_document_raw_mode_preserves_source_and_toggles_mode() {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let dir = tempfile::tempdir().unwrap();
    let md_path = dir.path().join("sample.md");
    let markdown_source = "# Title\n\n- item 1\n- item 2\n\n```rust\nfn main() {}\n```\n";
    std::fs::write(&md_path, markdown_source).unwrap();

    app.open_viewer(tid, md_path);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.state().viewer.get(tid).unwrap().content.is_none() && std::time::Instant::now() < end
    {
        app.sync_viewer_documents();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    let viewer_state = app.state().viewer.get(tid).unwrap();
    assert_eq!(viewer_state.status, DocStatus::Ready);
    assert_eq!(viewer_state.mode, ViewMode::Preview);
    match viewer_state.content.as_deref().unwrap() {
        DocContent::Markdown { raw, html } => {
            assert_eq!(raw, markdown_source);
            assert!(html.contains("<h1"));
            assert!(html.contains("item 1"));
        }
        _ => panic!("expected DocContent::Markdown"),
    }

    // Toggle to Raw mode: DocContent must be preserved
    app.dispatch(WidgetAction::ViewerSetMode(tid, ViewMode::Raw));
    let viewer_state_raw = app.state().viewer.get(tid).unwrap();
    assert_eq!(viewer_state_raw.mode, ViewMode::Raw);
    match viewer_state_raw.content.as_deref().unwrap() {
        DocContent::Markdown { raw, .. } => {
            assert_eq!(raw, markdown_source);
        }
        _ => panic!("expected DocContent::Markdown"),
    }

    // Toggle back to Preview mode
    app.dispatch(WidgetAction::ViewerSetMode(tid, ViewMode::Preview));
    let viewer_state_preview = app.state().viewer.get(tid).unwrap();
    assert_eq!(viewer_state_preview.mode, ViewMode::Preview);
    match viewer_state_preview.content.as_deref().unwrap() {
        DocContent::Markdown { raw, .. } => {
            assert_eq!(raw, markdown_source);
        }
        _ => panic!("expected DocContent::Markdown"),
    }
}
