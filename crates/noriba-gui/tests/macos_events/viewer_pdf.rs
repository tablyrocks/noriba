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

/// A second terminal with its own PDF viewer (`name` next to `doc`), made
/// active; returns once its `pages` page boxes are shown.
fn second_pdf_terminal(
    h: &MacHarness,
    doc: &std::path::Path,
    name: &str,
    bytes: &[u8],
    pages: usize,
) -> TerminalId {
    let path = doc.with_file_name(name);
    std::fs::write(&path, bytes).unwrap();
    let t = h.with_app(|a| {
        let t = a.test_seed_active_terminal();
        a.open_viewer(t, path.clone());
        t
    });
    h.render();
    until_eval(
        h,
        "document.querySelectorAll('#pdf-root .page').length",
        &pages.to_string(),
    );
    t
}

/// Records, right after the synchronous part of each PDF push, whether a
/// root marked `old` is still in the page and what the loading placeholder
/// says.
const RECORD_PUSHES: &str = "(() => { window.__pushes = []; const orig = window.noriba.setPdfDocument.bind(window.noriba); window.noriba.setPdfDocument = (a, r) => { const p = orig(a, r); window.__pushes.push({ old: !!document.querySelector('#pdf-root[data-mark=\"old\"]'), loading: document.getElementById('pdf-loading')?.textContent ?? null }); return p; }; })(); 1";

fn pump_for(h: &MacHarness, ms: u64) {
    let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    while std::time::Instant::now() < until {
        h.pump();
    }
}

/// I1 (final review): a switch from one PDF terminal to another drops the
/// shown document at once (with the loading placeholder in its place), so
/// the previous terminal's pages are never shown under the new header.
pub fn view044_switching_between_pdf_terminals_never_shows_the_previous_terminals_pages() {
    let (h, doc, a) = open_pdf_file("a.pdf", &noriba_viewer::test_pdf::simple_text(4));
    wait_pdf(&h, 4);
    second_pdf_terminal(
        &h,
        &doc,
        "b.pdf",
        &noriba_viewer::test_pdf::simple_text(2),
        2,
    );
    h.page_eval("document.getElementById('pdf-root').dataset.mark = 'old'; 1");
    h.page_eval(RECORD_PUSHES);
    h.with_app(|app| app.set_active_terminal(a));
    h.render();
    until_eval(
        &h,
        "document.querySelectorAll('#pdf-root .page').length",
        "4",
    );
    let pushes = h.page_eval("JSON.stringify(window.__pushes)");
    assert_eq!(
        h.page_eval("window.__pushes.length > 0 && window.__pushes.every(p => !p.old)"),
        "true",
        "the previous terminal's pages must be gone as soon as the switch is pushed: {pushes}"
    );
    assert_eq!(
        h.page_eval("window.__pushes[0].loading"),
        "\"読み込み中…\"",
        "the placeholder stands in while the document opens: {pushes}"
    );
    assert_eq!(
        h.page_eval("document.querySelectorAll('#pdf-root').length"),
        "1"
    );
    assert_eq!(
        h.page_eval("document.querySelectorAll('#pdf-loading').length"),
        "0",
        "the placeholder goes once the document opens"
    );
}

/// I1 (final review): switching to a terminal whose PDF cannot open shows
/// its error and none of the other terminal's pages.
pub fn view044_switching_to_a_terminal_whose_pdf_cannot_open_shows_its_error_and_no_other_pages() {
    let (h, doc, a) = open_pdf_file("bad.pdf", &noriba_viewer::test_pdf::broken());
    wait_page(&h, "error status", |h| {
        h.with_app(|app| {
            matches!(
                app.state().viewer.get(a).unwrap().status,
                noriba_gui::viewer::state::DocStatus::Error(_)
            )
        })
    });
    second_pdf_terminal(
        &h,
        &doc,
        "b.pdf",
        &noriba_viewer::test_pdf::simple_text(2),
        2,
    );
    h.with_app(|app| app.set_active_terminal(a));
    h.render();
    until_eval(
        &h,
        "(() => { const s = document.getElementById('status'); return !document.getElementById('pdf-loading') && !s.hidden && s.textContent.startsWith('表示できませんでした'); })()",
        "true",
    );
    assert_eq!(
        h.page_eval("document.querySelectorAll('#doc .page').length"),
        "0",
        "no page of the other terminal's document"
    );
    assert_eq!(
        h.page_eval("document.querySelectorAll('#pdf-root').length"),
        "0"
    );
}

/// I1 (final review): each terminal's PDF opens at its own saved page and
/// zoom (page 1 / fit-width without one), never the previous terminal's.
pub fn view044_each_terminal_opens_its_pdf_at_its_own_page_and_zoom() {
    // The page scale while A is fit-width (it may be the clamped minimum in
    // a small window, which is still a different value from B's zoom).
    const SCALE: &str =
        "document.querySelector('#pdf-root .pdfViewer').style.getPropertyValue('--scale-factor')";
    let (h, doc, a) = open_pdf_file("a.pdf", &noriba_viewer::test_pdf::simple_text(5));
    wait_pdf(&h, 5);
    let a_fit = h.page_eval(SCALE);
    h.page_eval(
        "scrollTo(0, document.querySelector('#pdf-root .page[data-page=\"4\"]').offsetTop); 1",
    );
    wait_page(&h, "A saved page 4", |h| {
        h.with_app(|app| {
            app.state()
                .viewer
                .get(a)
                .unwrap()
                .pdf_view
                .is_some_and(|v| v.page == 4)
        })
    });
    let b = second_pdf_terminal(
        &h,
        &doc,
        "b.pdf",
        &noriba_viewer::test_pdf::simple_text(6),
        6,
    );
    wait_page(&h, "B's first position", |h| {
        h.with_app(|app| app.state().viewer.get(b).unwrap().pdf_view.is_some())
    });
    let v = h.with_app(|app| app.state().viewer.get(b).unwrap().pdf_view.unwrap());
    assert_eq!(
        (v.page, v.zoom),
        (1, None),
        "B (no saved view) opens at page 1, fit-width, not at A's page"
    );
    // An explicit zoom on B (Cmd + '+').
    h.page_eval(
        "window.dispatchEvent(new KeyboardEvent('keydown', { key: '+', metaKey: true, cancelable: true })); 1",
    );
    wait_page(&h, "B's zoom saved", |h| {
        h.with_app(|app| {
            app.state()
                .viewer
                .get(b)
                .unwrap()
                .pdf_view
                .is_some_and(|v| v.zoom.is_some())
        })
    });
    assert_ne!(h.page_eval(SCALE), a_fit, "B's zoom is another scale");
    h.with_app(|app| app.set_active_terminal(a));
    h.render();
    until_eval(
        &h,
        "document.querySelectorAll('#pdf-root .page').length",
        "5",
    );
    until_eval(
        &h,
        "(() => { const p = document.querySelector('#pdf-root .page[data-page=\"4\"]'); return p.offsetTop <= scrollY + 1 && scrollY < p.offsetTop + p.offsetHeight; })()",
        "true",
    );
    assert_eq!(
        h.page_eval(SCALE),
        a_fit,
        "A is fit-width again, not B's zoom"
    );
    pump_for(&h, 500);
    let v = h.with_app(|app| app.state().viewer.get(a).unwrap().pdf_view.unwrap());
    assert_eq!((v.page, v.zoom), (4, None), "A's saved view is its own");
}

/// I2 (final review, spec §4.2): with no PDF shown the body says
/// 「読み込み中…」 until the document opens, and keeps saying it for a
/// version that cannot be fetched (the page waits for the next push).
pub fn view044_the_loading_placeholder_shows_until_a_pdf_opens() {
    let (h, doc, tid) = open_pdf_file("a.md", b"# A\n");
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"A\"",
    );
    h.page_eval(RECORD_PUSHES);
    let pdf = doc.with_file_name("r.pdf");
    std::fs::write(&pdf, noriba_viewer::test_pdf::simple_text(2)).unwrap();
    h.with_app(|app| app.open_viewer(tid, pdf.clone()));
    h.render();
    until_eval(
        &h,
        "document.querySelectorAll('#pdf-root .page').length",
        "2",
    );
    assert_eq!(h.page_eval("window.__pushes[0].loading"), "\"読み込み中…\"");
    assert_eq!(
        h.page_eval("document.querySelectorAll('#pdf-loading').length"),
        "0"
    );
    let version = h.with_app(|app| app.state().viewer.get(tid).unwrap().version);
    h.page_eval(&format!(
        "window.noriba.setDocument({{kind:'pdf', version:{}, position:{{page:1, pages:0, y_ratio:0, zoom:null}}}}); 1",
        version + 1000
    ));
    until_eval(
        &h,
        "document.getElementById('pdf-loading')?.textContent",
        "\"読み込み中…\"",
    );
    pump_for(&h, 500);
    assert_eq!(
        h.page_eval("document.getElementById('pdf-loading')?.textContent"),
        "\"読み込み中…\"",
        "an unfetchable version keeps the placeholder"
    );
    assert_eq!(
        h.page_eval("document.querySelectorAll('#pdf-root').length"),
        "0"
    );
}

/// M1 (final review): closing the viewer releases the PDF in the hidden page.
pub fn view044_closing_the_viewer_releases_the_pdf() {
    let (h, _, tid) = open_pdf_file("r.pdf", &noriba_viewer::test_pdf::simple_text(2));
    wait_pdf(&h, 2);
    h.with_app(|app| app.close_viewer(tid));
    h.render();
    until_eval(&h, "document.querySelectorAll('#pdf-root').length", "0");
}

/// The visible area of the viewer column (`.pdfViewer`'s rect, widened to
/// its pages when they overflow it, clipped to the window viewport and
/// kept left of the open annotation panel), as JS `{left, top, right,
/// bottom}`; the same rule as pdf-view.js' `visibleArea`.
const VISIBLE_AREA: &str = "(() => { const de = document.documentElement; const v = document.querySelector('#pdf-root .pdfViewer').getBoundingClientRect(); let right = v.right; for (const p of document.querySelectorAll('#pdf-root .page')) right = Math.max(right, p.getBoundingClientRect().right); const left = Math.max(0, v.left); right = Math.min(de.clientWidth, right); const pa = document.getElementById('pdf-annots'); if (!pa.hidden) { const pr = pa.getBoundingClientRect(); if (pr.left > left) right = Math.min(right, pr.left); } return { left, top: Math.max(0, v.top), right, bottom: Math.min(de.clientHeight, v.bottom) }; })()";

/// A 1400 x 620 window: the viewer gets a realistic width, still shorter
/// than a fit-width page.
fn widen(h: &MacHarness) {
    let mut frame = h.main.window.frame();
    frame.size.width = 1400.0;
    frame.size.height = 620.0;
    h.main.window.setFrame_display(frame, false);
    h.pump();
    h.render();
    wait_page(h, "a wide viewer", |h| {
        h.render();
        h.page_eval("document.documentElement.clientWidth > 400") == "true"
    });
}

/// `edge_annotations` opened in a viewer widened beforehand (a Markdown
/// file is shown while the window grows), so the PDF loads at its final
/// size as in real use, every trigger built.
fn open_edges() -> MacHarness {
    open_edges_with_ids().0
}

/// `open_edges`, also returning the Markdown file's path (its folder holds
/// `e.pdf`) and the terminal.
fn open_edges_with_ids() -> (MacHarness, std::path::PathBuf, TerminalId) {
    let (h, doc, tid) = open_pdf_file("a.md", b"# A\n");
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"A\"",
    );
    widen(&h);
    let pdf = doc.with_file_name("e.pdf");
    std::fs::write(&pdf, noriba_viewer::test_pdf::edge_annotations()).unwrap();
    h.with_app(|a| a.open_viewer(tid, pdf.clone()));
    h.render();
    wait_pdf(&h, 1);
    wait_page(&h, "a fit-width page in the wide viewer", |h| {
        h.page_eval("document.querySelector('#pdf-root .page').offsetWidth > 300") == "true"
    });
    wait_triggers(&h);
    (h, doc, tid)
}

/// Wait until the page's five popup triggers are built and its layers
/// stay put for 400 ms (a resize or zoom rebuilds them, debounced); fails
/// after 30 s.
fn wait_triggers(h: &MacHarness) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        wait_page(h, "popup triggers", |h| {
            h.page_eval(
                "document.querySelectorAll('#pdf-root .annotationLayer .popupTriggerArea').length",
            ) == "5"
        });
        h.page_eval("document.querySelector('#pdf-root .annotationLayer').dataset.settle = '1'; 1");
        pump_for(h, 400);
        if h.page_eval("!!document.querySelector('#pdf-root .annotationLayer[data-settle=\"1\"]')")
            == "true"
        {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the annotation layer never settled"
        );
    }
}

/// Zoom in with Cmd+'+' until the page is wider than the viewer column
/// and the window.
fn zoom_past_the_viewer(h: &MacHarness) {
    for _ in 0..4 {
        h.page_eval(
            "window.dispatchEvent(new KeyboardEvent('keydown', { key: '+', metaKey: true, cancelable: true })); 1",
        );
    }
    wait_page(h, "page wider than the viewer", |h| {
        h.page_eval("(() => { const v = document.querySelector('#pdf-root .pdfViewer'); const p = document.querySelector('#pdf-root .page'); return p.offsetWidth > v.clientWidth + 100 && p.offsetWidth > document.documentElement.clientWidth; })()")
            == "true"
    });
    wait_triggers(h);
}

fn trigger_js(id: &str) -> String {
    format!(
        "document.querySelector('#pdf-root .annotationLayer .popupTriggerArea[data-annotation-id=\"{id}\"]')"
    )
}

fn popup_js(id: &str) -> String {
    format!(
        "document.querySelector('#pdf-root .popupAnnotation[aria-controls=\"pdfjs_internal_id_{id}\"]')"
    )
}

/// Run `scroll` (JS with the trigger as `t`), then show `id`'s popup the
/// way pdf.js does on hover (`pointerenter` on its trigger) and wait until
/// it is visible.
fn hover(h: &MacHarness, id: &str, scroll: &str) {
    h.page_eval(&format!(
        "(() => {{ const t = {}; {scroll}; }})(); 1",
        trigger_js(id)
    ));
    h.page_eval(&format!(
        "{}.dispatchEvent(new PointerEvent('pointerenter')); 1",
        trigger_js(id)
    ));
    until_eval(
        h,
        &format!(
            "(() => {{ const p = {}; return !!p && !p.hidden; }})()",
            popup_js(id)
        ),
        "true",
    );
}

/// Hide `id`'s popup the way pdf.js does when the pointer leaves.
fn unhover(h: &MacHarness, id: &str) {
    h.page_eval(&format!(
        "{}.dispatchEvent(new PointerEvent('pointerleave')); 1",
        trigger_js(id)
    ));
    until_eval(h, &format!("{}.hidden", popup_js(id)), "true");
}

/// `id`'s shown popup lies inside the visible viewer area.
fn assert_popup_inside(h: &MacHarness, id: &str, case: &str) {
    let js = format!(
        "(() => {{ const a = {VISIBLE_AREA}; const r = {}.getBoundingClientRect(); const de = document.documentElement; const pa = document.getElementById('pdf-annots'); const pr = pa.getBoundingClientRect(); const overPanel = !pa.hidden && r.left < pr.right && r.right > pr.left && r.top < pr.bottom && r.bottom > pr.top; const ok = r.width > 0 && r.left >= a.left - 0.5 && r.right <= a.right + 0.5 && r.top >= a.top - 0.5 && r.bottom <= a.bottom + 0.5 && r.left >= -0.5 && r.right <= de.clientWidth + 0.5 && r.top >= -0.5 && r.bottom <= de.clientHeight + 0.5 && !overPanel; return ok ? 'ok' : JSON.stringify({{ area: a, popup: r, panel: pa.hidden ? null : pr, scrollX, scrollY }}); }})()",
        popup_js(id)
    );
    let got = h.page_eval(&js);
    assert_eq!(
        got, "\"ok\"",
        "{case}: popup {id} outside the visible viewer area"
    );
}

/// `id`'s shown popup went left of its annotation (no room on the right),
/// so it does not cover it.
fn assert_popup_left_of_its_annotation(h: &MacHarness, id: &str, case: &str) {
    let js = format!(
        "(() => {{ const r = {}.getBoundingClientRect(); const t = {}.getBoundingClientRect(); return r.right <= t.left + 0.5 ? 'ok' : JSON.stringify({{ popup: r, annotation: t }}); }})()",
        popup_js(id),
        trigger_js(id)
    );
    let got = h.page_eval(&js);
    assert_eq!(
        got, "\"ok\"",
        "{case}: popup {id} not left of its annotation"
    );
}

/// The long-line popup is at most 360 px and the visible width - 16 wide,
/// and its unbroken line wraps inside it.
fn assert_long_popup_wraps(h: &MacHarness, case: &str) {
    let id = noriba_viewer::test_pdf::EDGE_LONG_ID;
    let js = format!(
        "(() => {{ const a = {VISIBLE_AREA}; const p = {}; const r = p.getBoundingClientRect(); const c = p.querySelector('.popupContent'); const rg = document.createRange(); rg.selectNodeContents(c); const lines = new Set([...rg.getClientRects()].map(x => Math.round(x.top))).size; const ok = r.width <= 360.5 && r.width <= a.right - a.left - 16 + 0.5 && lines >= 2 && c.scrollWidth <= c.clientWidth + 1; return ok ? 'ok' : JSON.stringify({{ area: a, width: r.width, lines, scrollWidth: c.scrollWidth, clientWidth: c.clientWidth }}); }})()",
        popup_js(id)
    );
    let got = h.page_eval(&js);
    assert_eq!(got, "\"ok\"", "{case}: the long popup's width or wrapping");
}

const AT_RIGHT: &str = "t.scrollIntoView({ block: 'center', inline: 'end' })";
const AT_BOTTOM: &str =
    "scrollBy(0, t.getBoundingClientRect().bottom - (document.documentElement.clientHeight - 4))";
const AT_LEFT: &str = "t.scrollIntoView({ block: 'center', inline: 'start' })";

/// VIEW-044 (owner's report): pdf.js opens a popup right of its annotation
/// at the annotation's top, so one at the right or bottom edge of the
/// viewer left it; noriba re-places every shown popup inside the visible
/// viewer area (fit-width).
pub fn view044_edge_popups_stay_inside_the_visible_viewer_area_at_fit_width() {
    use noriba_viewer::test_pdf::{EDGE_BOTTOM_ID, EDGE_LONG_ID, EDGE_RIGHT_ID};
    let h = open_edges();
    hover(&h, EDGE_RIGHT_ID, AT_RIGHT);
    assert_popup_inside(&h, EDGE_RIGHT_ID, "fit, right edge");
    assert_popup_left_of_its_annotation(&h, EDGE_RIGHT_ID, "fit, right edge");
    unhover(&h, EDGE_RIGHT_ID);
    hover(&h, EDGE_BOTTOM_ID, AT_BOTTOM);
    assert_popup_inside(&h, EDGE_BOTTOM_ID, "fit, bottom edge");
    unhover(&h, EDGE_BOTTOM_ID);
    // First shown mid-viewport, then again at the viewport bottom: pdf.js
    // keeps its first position, so the second show must be re-checked.
    hover(&h, EDGE_LONG_ID, AT_LEFT);
    assert_popup_inside(&h, EDGE_LONG_ID, "fit, long line, first show");
    assert_long_popup_wraps(&h, "fit");
    unhover(&h, EDGE_LONG_ID);
    hover(&h, EDGE_LONG_ID, AT_BOTTOM);
    assert_popup_inside(
        &h,
        EDGE_LONG_ID,
        "fit, long line, second show at the bottom",
    );
}

/// VIEW-044: the same with the page zoomed past the viewer's width, where
/// pdf.js' 45%-of-the-page cap let a long line run off the viewer.
pub fn view044_edge_popups_stay_inside_the_visible_viewer_area_when_zoomed_in() {
    use noriba_viewer::test_pdf::{EDGE_BOTTOM_ID, EDGE_LONG_ID, EDGE_RIGHT_ID};
    let h = open_edges();
    zoom_past_the_viewer(&h);
    hover(&h, EDGE_RIGHT_ID, AT_RIGHT);
    assert_popup_inside(&h, EDGE_RIGHT_ID, "zoomed, right edge");
    assert_popup_left_of_its_annotation(&h, EDGE_RIGHT_ID, "zoomed, right edge");
    unhover(&h, EDGE_RIGHT_ID);
    hover(&h, EDGE_BOTTOM_ID, AT_BOTTOM);
    assert_popup_inside(&h, EDGE_BOTTOM_ID, "zoomed, bottom edge");
    unhover(&h, EDGE_BOTTOM_ID);
    hover(&h, EDGE_LONG_ID, AT_LEFT);
    assert_popup_inside(&h, EDGE_LONG_ID, "zoomed, long line");
    assert_long_popup_wraps(&h, "zoomed");
    unhover(&h, EDGE_LONG_ID);
    // The largest zoom: the long note would be taller than the viewer.
    for _ in 0..8 {
        h.page_eval(
            "window.dispatchEvent(new KeyboardEvent('keydown', { key: '+', metaKey: true, cancelable: true })); 1",
        );
    }
    wait_page(&h, "zoom 5", |h| {
        h.page_eval("document.querySelector('#pdf-root .pdfViewer').style.getPropertyValue('--scale-factor')") == "\"5\""
    });
    wait_triggers(&h);
    hover(&h, EDGE_LONG_ID, AT_LEFT);
    assert_popup_inside(&h, EDGE_LONG_ID, "zoom 5, long line");
}

/// VIEW-044: with the annotation panel open (it takes the right third), a
/// popup at the page's right edge stays left of the panel.
pub fn view044_an_edge_popup_stays_left_of_the_open_annotation_panel() {
    use noriba_viewer::test_pdf::EDGE_RIGHT_ID;
    let h = open_edges();
    h.with_app(|a| a.viewer_toggle_annotations());
    h.render();
    until_eval(&h, "document.getElementById('pdf-annots').hidden", "false");
    wait_triggers(&h);
    hover(&h, EDGE_RIGHT_ID, AT_RIGHT);
    assert_popup_inside(&h, EDGE_RIGHT_ID, "panel open, right edge");
    assert_popup_left_of_its_annotation(&h, EDGE_RIGHT_ID, "panel open, right edge");
}

/// `id`'s shown popup does not overlap its annotation's trigger.
fn assert_popup_off_its_annotation(h: &MacHarness, id: &str, case: &str) {
    let js = format!(
        "(() => {{ const r = {}.getBoundingClientRect(); const t = {}.getBoundingClientRect(); const over = r.left < t.right && r.right > t.left && r.top < t.bottom && r.bottom > t.top; return over ? JSON.stringify({{ popup: r, annotation: t }}) : 'ok'; }})()",
        popup_js(id),
        trigger_js(id)
    );
    let got = h.page_eval(&js);
    assert_eq!(got, "\"ok\"", "{case}: popup {id} over its annotation");
}

/// VIEW-044 (review I1): a popup the PDF marks `/Open true` is shown by
/// pdf.js before its layer is in the document, so no `hidden` change is
/// observed. On page 1 the load's resizes would re-place it anyway; on the
/// last page its layer is built only when scrolled near, with no resize
/// after it, and it must still lie inside the visible viewer area with no
/// hover and keep pointer events (pinned: its text stays selectable).
pub fn view044_a_popup_open_on_load_stays_inside_the_visible_viewer_area() {
    use noriba_viewer::test_pdf::{EDGE_OPEN_ID, LAST_PAGE_OPEN_ID};
    let (h, doc, tid) = open_edges_with_ids();
    until_eval(
        &h,
        &format!(
            "(() => {{ const p = {}; return !!p && !p.hidden; }})()",
            popup_js(EDGE_OPEN_ID)
        ),
        "true",
    );
    assert_popup_inside(&h, EDGE_OPEN_ID, "open on load, page 1");
    assert_eq!(
        h.page_eval(&format!(
            "getComputedStyle({}.closest('.annotationLayer')).zIndex",
            popup_js(EDGE_OPEN_ID)
        )),
        "\"3\"",
        "the layer showing a popup stacks above the next page's layer"
    );
    assert_eq!(
        h.page_eval(&format!(
            "getComputedStyle({}.querySelector('.popup')).pointerEvents",
            popup_js(EDGE_OPEN_ID)
        )),
        "\"auto\"",
        "an open (pinned) popup keeps pointer events"
    );
    let pdf = doc.with_file_name("far.pdf");
    std::fs::write(&pdf, noriba_viewer::test_pdf::open_popup_on_last_page(4)).unwrap();
    h.with_app(|a| a.open_viewer(tid, pdf.clone()));
    h.render();
    until_eval(
        &h,
        "document.querySelectorAll('#pdf-root .page').length",
        "4",
    );
    wait_page(&h, "page 4 laid out at fit-width", |h| {
        h.page_eval("document.querySelector('#pdf-root .page[data-page=\"4\"]').offsetWidth > 300")
            == "true"
    });
    pump_for(&h, 500);
    h.page_eval(
        "scrollTo(0, document.querySelector('#pdf-root .page[data-page=\"4\"]').offsetTop); 1",
    );
    until_eval(
        &h,
        &format!(
            "(() => {{ const p = {}; return !!p && !p.hidden; }})()",
            popup_js(LAST_PAGE_OPEN_ID)
        ),
        "true",
    );
    assert_popup_inside(&h, LAST_PAGE_OPEN_ID, "open on load, last page");
    assert_popup_off_its_annotation(&h, LAST_PAGE_OPEN_ID, "open on load, last page");
}

/// VIEW-044 (review I2): with the panel open the viewer is too narrow for a
/// centred note's popup on either side; it goes below (or above) the note,
/// never over it (a hover popup under the pointer would flicker).
pub fn view044_a_popup_with_no_room_beside_its_note_never_covers_it() {
    use noriba_viewer::test_pdf::EDGE_CENTRE_ID;
    let h = open_edges();
    h.with_app(|a| a.viewer_toggle_annotations());
    h.render();
    until_eval(&h, "document.getElementById('pdf-annots').hidden", "false");
    wait_triggers(&h);
    hover(&h, EDGE_CENTRE_ID, "t.scrollIntoView({ block: 'center' })");
    assert_popup_inside(&h, EDGE_CENTRE_ID, "panel open, centre note");
    assert_popup_off_its_annotation(&h, EDGE_CENTRE_ID, "panel open, centre note");
    let pe = format!(
        "getComputedStyle({}.querySelector('.popup')).pointerEvents",
        popup_js(EDGE_CENTRE_ID)
    );
    assert_eq!(
        h.page_eval(&pe),
        "\"none\"",
        "a hover popup takes no pointer events"
    );
    h.page_eval(&format!("{}.click(); 1", trigger_js(EDGE_CENTRE_ID)));
    assert_eq!(
        h.page_eval(&pe),
        "\"auto\"",
        "a pinned popup keeps pointer events"
    );
}
