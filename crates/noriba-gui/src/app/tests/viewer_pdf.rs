use crate::app::App;
use crate::state::ids::TerminalId;
use crate::viewer::state::{DocContent, DocStatus, PdfView};
use crate::viewer::watch::{LoadEvent, WatchKey};
use std::sync::Arc;

fn app_with_pdf() -> (App, TerminalId, u64) {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .viewer
        .open(tid, std::path::PathBuf::from("/w/r.pdf"), true);
    let generation = app.state().viewer.get(tid).unwrap().generation;
    app.test_apply_load_event(LoadEvent::Loaded {
        key: WatchKey { tid, generation },
        content: Arc::new(DocContent::Pdf {
            bytes: vec![0x25, 0x50, 0x44, 0x46],
            digest: 1,
        }),
    });
    let version = app.state().viewer.get(tid).unwrap().version;
    (app, tid, version)
}

#[test]
fn pdf_position_is_stored_for_the_matching_version_only() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid, version) = app_with_pdf();
    app.on_viewer_message(&format!(
        r#"{{"kind":"pdf-position","version":{version},"page":3,"pages":12,"y_ratio":0.25,"zoom":1.5}}"#
    ));
    assert_eq!(
        app.state().viewer.get(tid).unwrap().pdf_view,
        Some(PdfView {
            page: 3,
            pages: 12,
            y_ratio: 0.25,
            zoom: Some(1.5)
        })
    );
    app.on_viewer_message(&format!(
        r#"{{"kind":"pdf-position","version":{},"page":9,"pages":12,"y_ratio":0.0,"zoom":null}}"#,
        version + 1
    ));
    assert_eq!(
        app.state().viewer.get(tid).unwrap().pdf_view.unwrap().page,
        3,
        "a stale version is dropped"
    );
    app.on_viewer_message(&format!(
        r#"{{"kind":"pdf-position","version":{version},"page":0,"pages":12,"y_ratio":7.0,"zoom":0.01}}"#
    ));
    let v = app.state().viewer.get(tid).unwrap().pdf_view.unwrap();
    assert_eq!(
        (v.page, v.y_ratio, v.zoom),
        (1, 1.0, Some(0.25)),
        "values are sanitised"
    );
}

#[test]
fn pdf_info_fills_the_page_count_for_the_matching_version_only() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid, version) = app_with_pdf();
    app.on_viewer_message(&format!(
        r#"{{"kind":"pdf-info","version":{},"pages":12}}"#,
        version + 1
    ));
    assert_eq!(
        app.state().viewer.get(tid).unwrap().pdf_view,
        None,
        "a stale version is dropped"
    );
    app.on_viewer_message(&format!(
        r#"{{"kind":"pdf-info","version":{version},"pages":12}}"#
    ));
    assert_eq!(
        app.state().viewer.get(tid).unwrap().pdf_view,
        Some(PdfView {
            page: 1,
            pages: 12,
            y_ratio: 0.0,
            zoom: None
        }),
        "no view yet: page 1, fit-width"
    );
    app.on_viewer_message(&format!(
        r#"{{"kind":"pdf-position","version":{version},"page":3,"pages":12,"y_ratio":0.25,"zoom":1.5}}"#
    ));
    app.on_viewer_message(&format!(
        r#"{{"kind":"pdf-info","version":{version},"pages":14}}"#
    ));
    assert_eq!(
        app.state().viewer.get(tid).unwrap().pdf_view,
        Some(PdfView {
            page: 3,
            pages: 14,
            y_ratio: 0.25,
            zoom: Some(1.5)
        }),
        "only the page count changes"
    );
}

#[test]
fn pdf_error_sets_the_status_for_the_matching_version_only() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid, version) = app_with_pdf();
    app.on_viewer_message(&format!(
        r#"{{"kind":"pdf-error","version":{},"error":"open","message":"stale"}}"#,
        version + 5
    ));
    assert_eq!(
        app.state().viewer.get(tid).unwrap().status,
        DocStatus::Ready
    );
    app.on_viewer_message(&format!(
        r#"{{"kind":"pdf-error","version":{version},"error":"open","message":"Invalid PDF structure"}}"#
    ));
    assert_eq!(
        app.state().viewer.get(tid).unwrap().status,
        DocStatus::Error("Invalid PDF structure".into())
    );
    assert!(
        app.state().viewer.get(tid).unwrap().content.is_some(),
        "the bytes stay (spec §3.7)"
    );
    app.on_viewer_message(&format!(
        r#"{{"kind":"pdf-error","version":{version},"error":"unsupported","message":"SyntaxError"}}"#
    ));
    assert_eq!(
        app.state().viewer.get(tid).unwrap().status,
        DocStatus::Error("Showing PDFs needs a newer WebKit (Safari 17.4 or later)".into())
    );
}

#[test]
fn the_surface_carries_the_declared_pdf_bytes_and_view() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid, version) = app_with_pdf();
    app.on_viewer_message(&format!(
        r#"{{"kind":"pdf-position","version":{version},"page":3,"pages":12,"y_ratio":0.25,"zoom":1.5}}"#
    ));
    app.resize(1600, 900);
    app.render().expect("render");
    let spec = app.viewer_surface().expect("surface");
    assert_eq!(
        spec.pdf_view,
        Some(PdfView {
            page: 3,
            pages: 12,
            y_ratio: 0.25,
            zoom: Some(1.5)
        })
    );
    let pdf = spec.pdf.expect("pdf bytes declared");
    assert_eq!(pdf.version, version);
    assert!(
        Arc::ptr_eq(
            &pdf.content,
            app.state()
                .viewer
                .get(tid)
                .unwrap()
                .content
                .as_ref()
                .unwrap()
        ),
        "no copy"
    );
}

#[test]
fn a_markdown_surface_declares_no_pdf_bytes() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .viewer
        .open(tid, std::path::PathBuf::from("/w/a.md"), true);
    app.resize(1600, 900);
    app.invalidate();
    app.render().expect("render");
    assert!(app.viewer_surface().unwrap().pdf.is_none());
}

/// I1 (final review): a PDF copy names its version; one from a document no
/// longer the active terminal's (posted before a switch) is dropped, the
/// current version's is quoted, and a copy without a version (Markdown,
/// older shells) is unchanged.
#[test]
fn a_pdf_copy_for_another_version_is_dropped() {
    let _guard = super::viewer_test_guard();
    let (mut app, _tid, version) = app_with_pdf();
    let copy = |v: &str| {
        format!(
            r#"{{"kind":"copy","text":"x","start_line":2,"end_line":2,"mode":"preview","unit":"page"{v}}}"#
        )
    };
    app.on_viewer_message(&copy(&format!(r#","version":{}"#, version + 3)));
    assert_eq!(app.window().read_clipboard_text(), None, "dropped");
    app.on_viewer_message(&copy(&format!(r#","version":{version}"#)));
    let quoted = app.window().read_clipboard_text().expect("quoted");
    assert!(quoted.contains("p.2"), "{quoted}");
    app.window().write_clipboard_text("");
    app.on_viewer_message(&copy(""));
    assert!(
        app.window()
            .read_clipboard_text()
            .is_some_and(|t| t.contains("p.2")),
        "a copy without a version is quoted as before"
    );
}

/// M8 (final review): the "WebKit too old" warning is logged once, not on
/// every report (spec §3.7).
#[test]
fn the_unsupported_warning_is_logged_once() {
    let _guard = super::viewer_test_guard();
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Buf(Arc<Mutex<Vec<u8>>>);
    impl Write for Buf {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Buf {
        type Writer = Buf;
        fn make_writer(&'a self) -> Buf {
            self.clone()
        }
    }

    let (mut app, _tid, version) = app_with_pdf();
    let buf = Buf::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(buf.clone())
        .with_ansi(false)
        .finish();
    let msg = format!(
        r#"{{"kind":"pdf-error","version":{version},"error":"unsupported","message":"SyntaxError"}}"#
    );
    tracing::subscriber::with_default(subscriber, || {
        app.on_viewer_message(&msg);
        app.on_viewer_message(&msg);
    });
    let logged = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
    assert_eq!(
        logged.matches("the WebKit is too old for pdf.js").count(),
        1,
        "{logged}"
    );
}
