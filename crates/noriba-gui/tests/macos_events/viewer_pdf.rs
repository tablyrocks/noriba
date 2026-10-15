//! v0.5.8: the PDF path of the viewer in the real WKWebView (spec §9.3),
//! mirroring `viewer_pdf_windows.rs`: rendering, page quotes, annotations,
//! reload position, a broken reload, a double push, a stale version,
//! teardown, Japanese and JPEG 2000. The page is checked through its DOM.
//! macOS differences: a stale `pdf/<version>` is a failed `fetch` (not a
//! 404), hidden harness windows get no animation frames (so the rAF test
//! seam is installed), and `openjpeg.wasm` is refused by JavaScriptCore
//! (pdf.js falls back to JS).

use noriba_gui::platform::macos::test_synth::{HarnessDir, MacHarness};
use noriba_gui::state::ids::TerminalId;

use super::viewer::{CHANGE_WAIT, ready, until_eval, until_eval_for, wait_page, wait_page_for};

const PAGES_RENDERED: &str = "document.querySelectorAll('#pdf-root .page canvas').length";

/// Boot with the viewer, open `<dir>/doc/<name>` holding `bytes` in a
/// seeded terminal, wait for the page and install the rAF test seam.
fn open_pdf_file(name: &str, bytes: &[u8]) -> (MacHarness, std::path::PathBuf, TerminalId) {
    let dir = HarnessDir::new();
    let doc_dir = dir.path().join("doc");
    std::fs::create_dir_all(&doc_dir).unwrap();
    let doc = doc_dir.join(name);
    std::fs::write(&doc, bytes).unwrap();
    let h = MacHarness::boot_with_viewer(dir);
    let tid = h.with_app(|a| a.test_seed_active_terminal());
    h.with_app(|a| a.open_viewer(tid, doc.clone()));
    h.render();
    h.pump_until("page created", |h| {
        h.main_window_services().test_viewer_page().is_some()
    });
    ready(&h);
    // Hidden harness windows get no animation frames: pdf.js rendering would
    // stall, so the test seam swaps rAF for a timer.
    h.page_eval("window.noriba.testPolyfillRaf(); 1");
    (h, doc, tid)
}

/// `pages` page boxes laid out, a canvas and a text layer built.
fn wait_pdf(h: &MacHarness, pages: usize) {
    until_eval(
        h,
        "document.querySelectorAll('#pdf-root .page').length",
        &pages.to_string(),
    );
    wait_page(h, "first canvas", |h| h.page_eval(PAGES_RENDERED) != "0");
    wait_page(h, "text layer", |h| {
        h.page_eval("document.querySelectorAll('#pdf-root .page .textLayer span').length") != "0"
    });
}

pub fn view044_a_pdf_renders_pages_with_a_text_layer_and_reports_its_position() {
    let (h, _, tid) = open_pdf_file("r.pdf", &noriba_viewer::test_pdf::simple_text(3));
    wait_pdf(&h, 3);
    assert_eq!(
        h.page_eval("document.querySelector('#pdf-root .page').dataset.page"),
        "\"1\""
    );
    assert!(
        h.page_eval("document.querySelector('#pdf-root .textLayer').textContent")
            .contains("Page 1")
    );
    wait_page(&h, "position reported", |h| {
        h.with_app(|a| a.state().viewer.get(tid).unwrap().pdf_view.is_some())
    });
    let v = h.with_app(|a| a.state().viewer.get(tid).unwrap().pdf_view.unwrap());
    assert_eq!(
        (v.page, v.pages, v.zoom),
        (1, 3, None),
        "fit-width on page 1"
    );
}

pub fn view044_a_quote_from_a_pdf_names_the_page() {
    let (h, doc, tid) = open_pdf_file("r.pdf", &noriba_viewer::test_pdf::simple_text(2));
    wait_pdf(&h, 2);
    // The ResizeObserver's first callback (fit unchanged) must not throw the
    // text layer away: a selection made in it would be lost.
    h.page_eval("window.__firstSpan = document.querySelector('#pdf-root .textLayer span'); 1");
    let settle = std::time::Instant::now() + std::time::Duration::from_millis(500);
    while std::time::Instant::now() < settle {
        h.pump();
    }
    assert_eq!(h.page_eval("window.__firstSpan.isConnected"), "true");
    let cwd = doc.parent().unwrap().to_string_lossy().into_owned();
    h.with_app(|a| a.test_set_terminal_cwd(tid, &cwd));
    // Page 2's text layer is built once the page is near the viewport.
    wait_page(&h, "page 2 text layer", |h| {
        h.page_eval("!!document.querySelector('#pdf-root .page[data-page=\"2\"] .textLayer span')")
            == "true"
    });
    h.page_eval(
        "const span = document.querySelector('#pdf-root .page[data-page=\"2\"] .textLayer span'); const r = document.createRange(); r.selectNodeContents(span); getSelection().removeAllRanges(); getSelection().addRange(r); window.noriba.requestCopy(); 1",
    );
    wait_page(&h, "clipboard", |h| {
        h.main_window_services()
            .read_clipboard_text()
            .is_some_and(|t| t.starts_with("r.pdf p.2 \""))
    });
}

pub fn view044_annotations_fill_the_panel_and_the_chip_count() {
    let (h, _, tid) = open_pdf_file("r.pdf", &noriba_viewer::test_pdf::annotated());
    wait_pdf(&h, 2);
    wait_page(&h, "counted", |h| {
        h.with_app(|a| a.state().viewer.get(tid).unwrap().annotation_count == 3)
    });
    until_eval(
        &h,
        "document.querySelectorAll('#pdf-annots .annot').length",
        "3",
    );
    assert!(
        h.page_eval("document.querySelector('#pdf-annots .annot-head').textContent")
            .contains("agent-claude")
    );
    assert_eq!(
        h.page_eval("document.getElementById('pdf-annots').hidden"),
        "true"
    );
    h.with_app(|a| a.viewer_toggle_annotations());
    h.render();
    until_eval(&h, "document.getElementById('pdf-annots').hidden", "false");
    wait_page(&h, "popup icon", |h| {
        h.page_eval("document.querySelectorAll('#pdf-root .annotationLayer section').length") != "0"
    });
}

pub fn view044_a_saved_change_reloads_the_pdf_at_the_same_page() {
    let (h, doc, _) = open_pdf_file("r.pdf", &noriba_viewer::test_pdf::simple_text(4));
    wait_pdf(&h, 4);
    h.page_eval(
        "scrollTo(0, document.querySelector('#pdf-root .page[data-page=\"3\"]').offsetTop); 1",
    );
    until_eval(
        &h,
        "Math.abs(document.querySelector('#pdf-root .page[data-page=\"3\"]').offsetTop - scrollY) < 2",
        "true",
    );
    h.page_eval("window.__marker = 42; 1");
    let old_top: f64 = h
        .page_eval("document.querySelector('#pdf-root .page[data-page=\"3\"]').offsetTop")
        .parse()
        .unwrap();
    // Taller pages: page 3 of the new document starts far below the old
    // page 3, so a scroll offset that merely survives the DOM swap lands in
    // page 2 and only a real restore reaches page 3.
    std::fs::write(&doc, noriba_viewer::test_pdf::simple_text_sized(5, 1200)).unwrap();
    until_eval_for(
        &h,
        "document.querySelectorAll('#pdf-root .page').length",
        "5",
        CHANGE_WAIT,
    );
    let new_top: f64 = h
        .page_eval("document.querySelector('#pdf-root .page[data-page=\"3\"]').offsetTop")
        .parse()
        .unwrap();
    assert!(
        new_top > old_top + 50.0,
        "the new page 3 must start lower ({new_top} vs {old_top}) for this test to mean anything"
    );
    until_eval(
        &h,
        "(() => { const p = document.querySelector('#pdf-root .page[data-page=\"3\"]'); return p.offsetTop <= scrollY + 1 && scrollY < p.offsetTop + p.offsetHeight; })()",
        "true",
    );
    assert_eq!(
        h.page_eval("window.__marker"),
        "42",
        "the page was reloaded"
    );
}

pub fn view044_a_broken_reload_keeps_the_old_pages_and_reports_an_error() {
    let (h, doc, tid) = open_pdf_file("r.pdf", &noriba_viewer::test_pdf::simple_text(2));
    wait_pdf(&h, 2);
    std::fs::write(&doc, noriba_viewer::test_pdf::broken()).unwrap();
    wait_page_for(&h, "error status", CHANGE_WAIT, |h| {
        h.with_app(|a| {
            matches!(
                a.state().viewer.get(tid).unwrap().status,
                noriba_gui::viewer::state::DocStatus::Error(_)
            )
        })
    });
    assert_eq!(
        h.page_eval("document.querySelectorAll('#pdf-root .page').length"),
        "2",
        "the old document stays"
    );
    let status = h.with_app(|a| a.test_viewer_header_status()).unwrap();
    assert!(status.starts_with("表示できませんでした"), "{status}");
}

/// Pushing the shown version again leaves the shown document alone.
pub fn view044_the_same_version_pushed_twice_loads_once() {
    let (h, _, tid) = open_pdf_file("r.pdf", &noriba_viewer::test_pdf::simple_text(1));
    wait_pdf(&h, 1);
    let version = h.with_app(|a| a.state().viewer.get(tid).unwrap().version);
    h.page_eval("document.getElementById('pdf-root').dataset.mark = 'first'; 1");
    h.page_eval(&format!(
        "window.noriba.setDocument({{kind:'pdf', version:{version}, position:null}}); 1"
    ));
    let until = std::time::Instant::now() + std::time::Duration::from_millis(500);
    while std::time::Instant::now() < until {
        h.pump();
    }
    assert_eq!(
        h.page_eval("document.querySelectorAll('#pdf-root').length"),
        "1",
        "one root, not two"
    );
    assert_eq!(
        h.page_eval("document.getElementById('pdf-root').dataset.mark"),
        "\"first\"",
        "the shown document was not rebuilt"
    );
}

pub fn view044_a_stale_pdf_version_is_refused() {
    let (h, _, tid) = open_pdf_file("r.pdf", &noriba_viewer::test_pdf::simple_text(1));
    wait_pdf(&h, 1);
    let version = h.with_app(|a| a.state().viewer.get(tid).unwrap().version);
    // WKWebView reports a refused custom-scheme task as a failed fetch.
    h.page_eval(&format!(
        "fetch('pdf/{}').then(() => {{ window.__stale = 'ok'; }}, () => {{ window.__stale = 'refused'; }}); 1",
        version + 1
    ));
    until_eval(&h, "window.__stale", "\"refused\"");
    h.page_eval(&format!(
        "fetch('pdf/{version}').then(r => r.arrayBuffer()).then(b => {{ window.__ok = b.byteLength > 0; }}, () => {{ window.__ok = false; }}); 1"
    ));
    until_eval(&h, "window.__ok", "true");
}

pub fn view044_switching_to_markdown_tears_the_pdf_view_down() {
    let (h, doc, tid) = open_pdf_file("r.pdf", &noriba_viewer::test_pdf::simple_text(2));
    wait_pdf(&h, 2);
    let md = doc.parent().unwrap().join("b.md");
    std::fs::write(&md, "# Second\n").unwrap();
    h.with_app(|a| a.open_viewer(tid, md));
    h.render();
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"Second\"",
    );
    assert_eq!(
        h.page_eval("document.querySelectorAll('#pdf-root').length"),
        "0"
    );
    assert_eq!(
        h.with_app(|a| a.state().viewer.get(tid).unwrap().pdf_view),
        None,
        "a new open resets the view"
    );
}

pub fn view044_a_japanese_pdf_with_a_non_embedded_font_has_japanese_in_its_text_layer() {
    let (h, _, _) = open_pdf_file("jp.pdf", &noriba_viewer::test_pdf::japanese());
    wait_pdf(&h, 1);
    wait_page(&h, "japanese text", |h| {
        h.page_eval("document.querySelector('#pdf-root .textLayer').textContent")
            .contains("日本語")
    });
}

/// `fixtures/jpx-50x50.pdf`: an A4 page (595 x 842 pt) with a 50 x 50 JPEG
/// 2000 radial gradient (dark centre) drawn at 72..272 pt from the top left.
/// JavaScriptCore refuses `openjpeg.wasm`, so pdf.js decodes it in JS; the
/// check is that the image still renders opaque and dark at its centre.
pub fn view044_a_jpeg2000_image_renders() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/jpx-50x50.pdf"
    ))
    .unwrap();
    let (h, _, _) = open_pdf_file("jpx.pdf", &bytes);
    until_eval(
        &h,
        "document.querySelectorAll('#pdf-root .page').length",
        "1",
    );
    wait_page(&h, "a dark pixel at the image centre", |h| {
        h.page_eval("(() => { const c = document.querySelector('#pdf-root .page canvas'); if (!c) return false; const z = c.width / 595; const d = c.getContext('2d').getImageData(Math.floor(172 * z), Math.floor(172 * z), 1, 1).data; return d[3] === 255 && d[0] < 128; })()")
            == "true"
    });
}
