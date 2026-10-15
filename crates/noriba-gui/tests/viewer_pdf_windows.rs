//! v0.5.8: the PDF path of the viewer in the real WebView2 (spec §9.3):
//! rendering, page quotes, annotations, reload position, a broken reload,
//! a double push, a stale version, teardown, Japanese and JPEG 2000. The
//! page is checked through its DOM, as in `viewer_webview_windows.rs`, whose
//! fixture this binary shares.
#![cfg(target_os = "windows")]

#[path = "support/webview_fixture.rs"]
mod fixture;

use std::time::Duration;

use fixture::Fixture;

const PAGES_RENDERED: &str = "document.querySelectorAll('#pdf-root .page canvas').length";

/// Page ready, `pages` page boxes laid out, a canvas and a text layer built.
fn wait_pdf(f: &mut Fixture, pages: usize) {
    f.ready_page();
    f.until_eval(
        "document.querySelectorAll('#pdf-root .page').length",
        &pages.to_string(),
    );
    f.until("first canvas", |f| f.eval(PAGES_RENDERED) != "0");
    f.until("text layer", |f| {
        f.eval("document.querySelectorAll('#pdf-root .page .textLayer span').length") != "0"
    });
}

#[test]
fn a_pdf_renders_pages_with_a_text_layer_and_reports_its_position() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(3));
    wait_pdf(&mut f, 3);
    assert_eq!(
        f.eval("document.querySelector('#pdf-root .page').dataset.page"),
        "\"1\""
    );
    // wait_pdf returns once any page has text; page 1's own layer may still be filling.
    f.until("page 1 text", |f| {
        f.eval("document.querySelector('#pdf-root .textLayer').textContent")
            .contains("Page 1")
    });
    let tid = f.tid;
    f.until("position reported", |f| {
        f.app().state().viewer.get(tid).unwrap().pdf_view.is_some()
    });
    let v = f.app().state().viewer.get(tid).unwrap().pdf_view.unwrap();
    assert_eq!(
        (v.page, v.pages, v.zoom),
        (1, 3, None),
        "fit-width on page 1"
    );
}

/// VIEW-023 with a PDF shown: closing hides the WebView and keeps it.
#[test]
fn closing_keeps_the_webview_for_a_pdf_too() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(1));
    wait_pdf(&mut f, 1);
    f.until("visible", |f| f.window.test_viewer_visible() == Some(true));
    let (_, pid) = f.window.test_viewer_runtime().expect("a ready WebView");
    assert_ne!(pid, 0);
    let tid = f.tid;
    f.app().close_viewer(tid);
    f.until("hidden", |f| f.window.test_viewer_visible() == Some(false));
    assert_eq!(
        f.window.test_viewer_phase(),
        "ready",
        "closing hides, it does not destroy"
    );
    assert_eq!(
        f.window.test_viewer_runtime().map(|(_, p)| p),
        Some(pid),
        "the same browser process keeps the hidden WebView"
    );
}

#[test]
fn a_quote_from_a_pdf_names_the_page() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(2));
    wait_pdf(&mut f, 2);
    let tid = f.tid;
    let cwd = f.dir.path().join("doc");
    f.app().test_set_terminal_cwd(tid, &cwd.to_string_lossy());
    // Page 2's text layer is built once the page is near the viewport.
    f.until("page 2 text layer", |f| {
        f.eval("!!document.querySelector('#pdf-root .page[data-page=\"2\"] .textLayer span')")
            == "true"
    });
    f.eval(
        "const span = document.querySelector('#pdf-root .page[data-page=\"2\"] .textLayer span'); const r = document.createRange(); r.selectNodeContents(span); getSelection().removeAllRanges(); getSelection().addRange(r); window.noriba.requestCopy(); 1",
    );
    f.until("clipboard", |f| {
        f.window
            .read_clipboard_text()
            .is_some_and(|t| t.starts_with("r.pdf p.2 \""))
    });
}

#[test]
fn annotations_fill_the_panel_and_the_chip_count() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::annotated());
    wait_pdf(&mut f, 2);
    let tid = f.tid;
    f.until("counted", |f| {
        f.app().state().viewer.get(tid).unwrap().annotation_count == 3
    });
    f.until_eval(
        "document.querySelectorAll('#pdf-annots .annot').length",
        "3",
    );
    assert!(
        f.eval("document.querySelector('#pdf-annots .annot-head').textContent")
            .contains("agent-claude")
    );
    assert_eq!(
        f.eval("document.getElementById('pdf-annots').hidden"),
        "true"
    );
    f.app().viewer_toggle_annotations();
    f.until_eval("document.getElementById('pdf-annots').hidden", "false");
    f.until("popup icon", |f| {
        f.eval("document.querySelectorAll('#pdf-root .annotationLayer section').length") != "0"
    });
}

#[test]
fn a_saved_change_reloads_the_pdf_at_the_same_page() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(4));
    wait_pdf(&mut f, 4);
    f.eval("scrollTo(0, document.querySelector('#pdf-root .page[data-page=\"3\"]').offsetTop); 1");
    f.until_eval(
        "Math.abs(document.querySelector('#pdf-root .page[data-page=\"3\"]').offsetTop - scrollY) < 2",
        "true",
    );
    f.eval("window.__marker = 42");
    let old_top: f64 = f
        .eval("document.querySelector('#pdf-root .page[data-page=\"3\"]').offsetTop")
        .parse()
        .unwrap();
    // Taller pages: page 3 of the new document starts far below the old
    // page 3, so a scroll offset that merely survives the DOM swap lands in
    // page 2 and only a real restore reaches page 3.
    std::fs::write(
        f.dir.path().join("doc").join("r.pdf"),
        noriba_viewer::test_pdf::simple_text_sized(5, 1200),
    )
    .unwrap();
    f.until_eval("document.querySelectorAll('#pdf-root .page').length", "5");
    let new_top: f64 = f
        .eval("document.querySelector('#pdf-root .page[data-page=\"3\"]').offsetTop")
        .parse()
        .unwrap();
    assert!(
        new_top > old_top + 50.0,
        "the new page 3 must start lower ({new_top} vs {old_top}) for this test to mean anything"
    );
    f.until_eval(
        "(() => { const p = document.querySelector('#pdf-root .page[data-page=\"3\"]'); return p.offsetTop <= scrollY + 1 && scrollY < p.offsetTop + p.offsetHeight; })()",
        "true",
    );
    assert_eq!(f.eval("window.__marker"), "42", "the page was reloaded");
}

#[test]
fn a_broken_reload_keeps_the_old_pages_and_reports_an_error() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(2));
    wait_pdf(&mut f, 2);
    std::fs::write(
        f.dir.path().join("doc").join("r.pdf"),
        noriba_viewer::test_pdf::broken(),
    )
    .unwrap();
    let tid = f.tid;
    f.until("error status", |f| {
        matches!(
            f.app().state().viewer.get(tid).unwrap().status,
            noriba_gui::viewer::state::DocStatus::Error(_)
        )
    });
    assert_eq!(
        f.eval("document.querySelectorAll('#pdf-root .page').length"),
        "2",
        "the old document stays"
    );
    let status = f.app().test_viewer_header_status().unwrap();
    assert!(status.starts_with("表示できませんでした"), "{status}");
}

/// The host pushes the same version twice right after an open on Windows
/// (spec §3.2): the second push leaves the shown document alone.
#[test]
fn the_same_version_pushed_twice_loads_once() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(1));
    wait_pdf(&mut f, 1);
    let tid = f.tid;
    let version = f.app().state().viewer.get(tid).unwrap().version;
    f.eval("document.getElementById('pdf-root').dataset.mark = 'first'; 1");
    f.eval(&format!(
        "window.noriba.setDocument({{kind:'pdf', version:{version}, position:null}}); 1"
    ));
    std::thread::sleep(Duration::from_millis(500));
    f.h.pump_all();
    assert_eq!(
        f.eval("document.querySelectorAll('#pdf-root').length"),
        "1",
        "one root, not two"
    );
    assert_eq!(
        f.eval("document.getElementById('pdf-root').dataset.mark"),
        "\"first\"",
        "the shown document was not rebuilt"
    );
}

#[test]
fn a_stale_pdf_version_is_refused() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(1));
    wait_pdf(&mut f, 1);
    let tid = f.tid;
    let version = f.app().state().viewer.get(tid).unwrap().version;
    f.eval(&format!(
        "fetch('pdf/{}').then(r => {{ window.__stale = r.status; }}); 1",
        version + 1
    ));
    f.until_eval("window.__stale", "404");
    f.eval(&format!(
        "fetch('pdf/{version}').then(r => r.arrayBuffer()).then(b => {{ window.__ok = b.byteLength > 0; }}); 1"
    ));
    f.until_eval("window.__ok", "true");
}

#[test]
fn switching_to_markdown_tears_the_pdf_view_down() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(2));
    wait_pdf(&mut f, 2);
    let md = f.dir.path().join("doc").join("b.md");
    std::fs::write(&md, "# Second\n").unwrap();
    let tid = f.tid;
    f.app().open_viewer(tid, md);
    f.until_eval(
        "document.querySelector('#doc h1')?.textContent",
        "\"Second\"",
    );
    assert_eq!(f.eval("document.querySelectorAll('#pdf-root').length"), "0");
    assert_eq!(
        f.app().state().viewer.get(tid).unwrap().pdf_view,
        None,
        "a new open resets the view"
    );
}

#[test]
fn a_japanese_pdf_with_a_non_embedded_font_has_japanese_in_its_text_layer() {
    let mut f = Fixture::open_file("jp.pdf", &noriba_viewer::test_pdf::japanese());
    wait_pdf(&mut f, 1);
    f.until("japanese text", |f| {
        f.eval("document.querySelector('#pdf-root .textLayer').textContent")
            .contains("日本語")
    });
}

/// `fixtures/jpx-50x50.pdf`: an A4 page (595 x 842 pt) with a 50 x 50 JPEG
/// 2000 radial gradient (dark centre) drawn at 72..272 pt from the top left.
#[test]
fn a_jpeg2000_image_renders() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/jpx-50x50.pdf"
    ))
    .unwrap();
    let mut f = Fixture::open_file("jpx.pdf", &bytes);
    f.ready_page();
    f.until_eval("document.querySelectorAll('#pdf-root .page').length", "1");
    f.until("a dark pixel at the image centre", |f| {
        f.eval("(() => { const c = document.querySelector('#pdf-root .page canvas'); if (!c) return false; const z = c.width / 595; const d = c.getContext('2d').getImageData(Math.floor(172 * z), Math.floor(172 * z), 1, 1).data; return d[3] === 255 && d[0] < 128; })()")
            == "true"
    });
}
