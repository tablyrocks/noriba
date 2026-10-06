use std::sync::Arc;

use crate::app::App;
use crate::viewer::state::{DocContent, DocStatus};
use crate::viewer::watch::{LoadEvent, WatchKey};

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
        content: Arc::new(DocContent {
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
        content: Arc::new(DocContent {
            html: "<p>a</p>".into(),
            raw: "a".into(),
        }),
    });
    app.test_apply_load_event(LoadEvent::Failed {
        key,
        error: "locked".into(),
    });
    let s = app.state().viewer.get(tid).unwrap();
    assert_eq!(s.content.as_ref().unwrap().raw, "a");
    assert_eq!(s.version, 1);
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
        content: Arc::new(DocContent {
            html: "<p>a</p>".into(),
            raw: "a".into(),
        }),
    });
    app.test_apply_load_event(LoadEvent::Missing { key });
    let s = app.state().viewer.get(tid).unwrap();
    assert_eq!(s.status, DocStatus::Deleted);
    assert_eq!(
        s.content.as_ref().unwrap().raw,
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
        Arc::new(DocContent {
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
    assert!(s.content.as_ref().unwrap().html.contains("<h1"));
    app.close_viewer(tid);
    assert!(app.state().viewer.get(tid).is_none());
}
