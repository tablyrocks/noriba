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
use noriba_gui::state::ids::TerminalId;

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

/// VIEW-044: the annotated PDF's three annotations (a Text note, a
/// Highlight and the second page's note) are drawn by the annotation layer,
/// and the sticky note's popup shows its author and text on hover.
#[test]
fn the_annotation_layer_draws_the_annotated_pdfs_annotations() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::annotated());
    wait_pdf(&mut f, 2);
    f.eval("scrollTo(0, document.documentElement.scrollHeight); 1");
    f.until_eval(
        "document.querySelectorAll('#pdf-root .annotationLayer section:not(.popupAnnotation)').length",
        "3",
    );
    // pdf.js fills a popup when it is first shown (hover on its trigger).
    f.eval("document.querySelector('#pdf-root .popupTriggerArea[data-annotation-id=\"6R\"]').dispatchEvent(new PointerEvent('pointerenter')); 1");
    f.until_eval(
        "(() => { const p = document.querySelector('#pdf-root .popupAnnotation[aria-controls=\"pdfjs_internal_id_6R\"]'); return !p.hidden && p.textContent.includes('agent-claude') && p.textContent.includes('please rewrite the intro'); })()",
        "true",
    );
}

/// #33: a popup pinned from the keyboard (Enter on its annotation, as
/// pdf.js binds it) takes pointer events like one pinned with a click, so
/// its text can be selected; Escape unpins it; and an Enter with a modifier,
/// which pdf.js ignores, does not make a hover popup take pointer events.
#[test]
fn a_popup_pinned_with_enter_takes_pointer_events() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::annotated());
    wait_pdf(&mut f, 2);
    f.eval("scrollTo(0, document.documentElement.scrollHeight); 1");
    f.until_eval(
        "document.querySelectorAll('#pdf-root .annotationLayer section:not(.popupAnnotation)').length",
        "3",
    );
    let trigger =
        "document.querySelector('#pdf-root .popupTriggerArea[data-annotation-id=\"6R\"]')";
    let key = |f: &mut Fixture, init: &str| {
        f.eval(&format!(
            "{trigger}.dispatchEvent(new KeyboardEvent('keydown', {{ bubbles: true, {init} }})); 1"
        ));
    };
    // "<shown> <pinned class> <pointer-events of the popup's box>"
    let state = |f: &mut Fixture| {
        f.eval("(() => { const p = document.querySelector('#pdf-root .popupAnnotation[aria-controls=\"pdfjs_internal_id_6R\"]'); const b = p.querySelector('.popup'); return [!p.hidden, p.classList.contains('noriba-pinned'), b ? getComputedStyle(b).pointerEvents : 'no box'].join(' '); })()")
    };
    key(&mut f, "key: 'Enter'");
    assert_eq!(
        state(&mut f),
        "\"true true auto\"",
        "Enter pins the popup and it takes pointer events"
    );
    key(&mut f, "key: 'Escape'");
    assert_eq!(
        state(&mut f),
        "\"false false none\"",
        "Escape unpins and hides it"
    );
    f.eval(&format!(
        "{trigger}.dispatchEvent(new PointerEvent('pointerenter')); 1"
    ));
    key(&mut f, "key: 'Enter', ctrlKey: true");
    assert_eq!(
        state(&mut f),
        "\"true false none\"",
        "an Enter that pdf.js ignores leaves a hover popup unpinned"
    );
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
    assert!(status.starts_with("Could not display"), "{status}");
}

/// The viewer status of `tid` when it is an error, polled for up to 5 s.
fn error_status(f: &mut Fixture, tid: TerminalId) -> Option<String> {
    let read = |f: &mut Fixture| match &f.app().state().viewer.get(tid).unwrap().status {
        noriba_gui::viewer::state::DocStatus::Error(m) => Some(m.clone()),
        _ => None,
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while read(f).is_none() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
        f.h.pump_all();
    }
    read(f)
}

/// #32: a `TypeError` thrown by `getDocument` itself (here: pdf.js's
/// first statement, `Promise.withResolvers()`, as on an engine without it)
/// is reported as an open error, not taken for the refused fetch of a stale
/// version and dropped.
#[test]
fn a_type_error_thrown_by_get_document_is_reported() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(2));
    wait_pdf(&mut f, 2);
    // Record the status of the next fetch of PDF bytes, and make
    // `getDocument` throw.
    f.eval("const f0 = window.fetch; window.fetch = async (...a) => { const r = await f0(...a); if (String(a[0]).includes('/pdf/')) window.__status = r.status; return r; }; Promise.withResolvers = () => { throw new TypeError('no withResolvers'); }; 1");
    std::fs::write(
        f.dir.path().join("doc").join("r.pdf"),
        noriba_viewer::test_pdf::simple_text(3),
    )
    .unwrap();
    // The reload's bytes were fetched, so what fails next is `getDocument`.
    f.until_eval("window.__status", "200");
    let tid = f.tid;
    let status = error_status(&mut f, tid);
    assert_eq!(
        f.eval("document.querySelectorAll('#pdf-root .page').length"),
        "2",
        "the new document did not open and the old one stays"
    );
    assert_eq!(
        status.as_deref(),
        Some("no withResolvers"),
        "the error from getDocument reaches the host as the error status"
    );
}

/// #32: the other side stays as it was: a `TypeError` from the fetch itself
/// (how macOS refuses a version no longer declared) is a stale version, and
/// no error is shown for it.
#[test]
fn a_type_error_from_the_fetch_itself_stays_quiet() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(2));
    wait_pdf(&mut f, 2);
    f.eval("const f0 = window.fetch; window.fetch = async (...a) => { if (String(a[0]).includes('/pdf/')) { window.__refused = true; throw new TypeError('refused'); } return f0(...a); }; 1");
    std::fs::write(
        f.dir.path().join("doc").join("r.pdf"),
        noriba_viewer::test_pdf::simple_text(3),
    )
    .unwrap();
    f.until_eval("window.__refused", "true");
    std::thread::sleep(Duration::from_millis(500));
    f.h.pump_all();
    let tid = f.tid;
    assert_eq!(
        f.eval("document.querySelectorAll('#pdf-root .page').length"),
        "2",
        "the old document stays"
    );
    assert!(
        !matches!(
            f.app().state().viewer.get(tid).unwrap().status,
            noriba_gui::viewer::state::DocStatus::Error(_)
        ),
        "a refused fetch shows no error"
    );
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

/// A second terminal with its own PDF viewer (`<tmp>/doc/<name>`), made
/// active; returns once its `pages` page boxes are shown.
fn second_pdf_terminal(f: &mut Fixture, name: &str, bytes: &[u8], pages: usize) -> TerminalId {
    let path = f.dir.path().join("doc").join(name);
    std::fs::write(&path, bytes).unwrap();
    let t = f.app().test_seed_active_terminal();
    f.app().open_viewer(t, path);
    f.until_eval(
        "document.querySelectorAll('#pdf-root .page').length",
        &pages.to_string(),
    );
    t
}

/// Records, right after the synchronous part of each PDF push, whether a
/// root marked `old` is still in the page and what the loading placeholder
/// says.
const RECORD_PUSHES: &str = "(() => { window.__pushes = []; const orig = window.noriba.setPdfDocument.bind(window.noriba); window.noriba.setPdfDocument = (a, r) => { const p = orig(a, r); window.__pushes.push({ old: !!document.querySelector('#pdf-root[data-mark=\"old\"]'), loading: document.getElementById('pdf-loading')?.textContent ?? null }); return p; }; })(); 1";

/// I1 (final review): a switch from one PDF terminal to another drops the
/// shown document at once (with the loading placeholder in its place), so
/// the previous terminal's pages are never shown under the new header.
#[test]
fn switching_between_pdf_terminals_never_shows_the_previous_terminals_pages() {
    let mut f = Fixture::open_file("a.pdf", &noriba_viewer::test_pdf::simple_text(4));
    wait_pdf(&mut f, 4);
    let a = f.tid;
    second_pdf_terminal(&mut f, "b.pdf", &noriba_viewer::test_pdf::simple_text(2), 2);
    f.eval("document.getElementById('pdf-root').dataset.mark = 'old'; 1");
    f.eval(RECORD_PUSHES);
    f.app().set_active_terminal(a);
    f.until_eval("document.querySelectorAll('#pdf-root .page').length", "4");
    let pushes = f.eval("JSON.stringify(window.__pushes)");
    assert_eq!(
        f.eval("window.__pushes.length > 0 && window.__pushes.every(p => !p.old)"),
        "true",
        "the previous terminal's pages must be gone as soon as the switch is pushed: {pushes}"
    );
    assert_eq!(
        f.eval("window.__pushes[0].loading"),
        "\"Loading…\"",
        "the placeholder stands in while the document opens: {pushes}"
    );
    assert_eq!(f.eval("document.querySelectorAll('#pdf-root').length"), "1");
    assert_eq!(
        f.eval("document.querySelectorAll('#pdf-loading').length"),
        "0",
        "the placeholder goes once the document opens"
    );
}

/// I1 (final review): switching to a terminal whose PDF cannot open shows
/// its error and none of the other terminal's pages.
#[test]
fn switching_to_a_terminal_whose_pdf_cannot_open_shows_its_error_and_no_other_pages() {
    let mut f = Fixture::open_file("bad.pdf", &noriba_viewer::test_pdf::broken());
    f.ready_page();
    let a = f.tid;
    f.until("error status", |f| {
        matches!(
            f.app().state().viewer.get(a).unwrap().status,
            noriba_gui::viewer::state::DocStatus::Error(_)
        )
    });
    second_pdf_terminal(&mut f, "b.pdf", &noriba_viewer::test_pdf::simple_text(2), 2);
    f.app().set_active_terminal(a);
    f.until_eval(
        "(() => { const s = document.getElementById('status'); return !document.getElementById('pdf-loading') && !s.hidden && s.textContent.startsWith('Could not display'); })()",
        "true",
    );
    assert_eq!(
        f.eval("document.querySelectorAll('#doc .page').length"),
        "0",
        "no page of the other terminal's document"
    );
    assert_eq!(f.eval("document.querySelectorAll('#pdf-root').length"), "0");
}

/// I1 (final review): each terminal's PDF opens at its own saved page and
/// zoom (page 1 / fit-width without one), never the previous terminal's.
#[test]
fn each_terminal_opens_its_pdf_at_its_own_page_and_zoom() {
    let mut f = Fixture::open_file("a.pdf", &noriba_viewer::test_pdf::simple_text(5));
    wait_pdf(&mut f, 5);
    let a = f.tid;
    // The page scale while A is fit-width (the clamped minimum in a small
    // test window, which is still a different value from B's zoom).
    const SCALE: &str =
        "document.querySelector('#pdf-root .pdfViewer').style.getPropertyValue('--scale-factor')";
    let a_fit = f.eval(SCALE);
    f.eval("scrollTo(0, document.querySelector('#pdf-root .page[data-page=\"4\"]').offsetTop); 1");
    f.until("A saved page 4", |f| {
        f.app()
            .state()
            .viewer
            .get(a)
            .unwrap()
            .pdf_view
            .is_some_and(|v| v.page == 4)
    });
    let b = second_pdf_terminal(&mut f, "b.pdf", &noriba_viewer::test_pdf::simple_text(6), 6);
    f.until("B's first position", |f| {
        f.app().state().viewer.get(b).unwrap().pdf_view.is_some()
    });
    let v = f.app().state().viewer.get(b).unwrap().pdf_view.unwrap();
    assert_eq!(
        (v.page, v.zoom),
        (1, None),
        "B (no saved view) opens at page 1, fit-width, not at A's page"
    );
    // An explicit zoom on B (Ctrl + '+').
    f.eval(
        "window.dispatchEvent(new KeyboardEvent('keydown', { key: '+', ctrlKey: true, cancelable: true })); 1",
    );
    f.until("B's zoom saved", |f| {
        f.app()
            .state()
            .viewer
            .get(b)
            .unwrap()
            .pdf_view
            .is_some_and(|v| v.zoom.is_some())
    });
    assert_ne!(f.eval(SCALE), a_fit, "B's zoom is another scale");
    f.app().set_active_terminal(a);
    f.until_eval("document.querySelectorAll('#pdf-root .page').length", "5");
    f.until_eval(
        "(() => { const p = document.querySelector('#pdf-root .page[data-page=\"4\"]'); return p.offsetTop <= scrollY + 1 && scrollY < p.offsetTop + p.offsetHeight; })()",
        "true",
    );
    assert_eq!(f.eval(SCALE), a_fit, "A is fit-width again, not B's zoom");
    std::thread::sleep(Duration::from_millis(500));
    f.h.pump_all();
    let v = f.app().state().viewer.get(a).unwrap().pdf_view.unwrap();
    assert_eq!((v.page, v.zoom), (4, None), "A's saved view is its own");
}

/// #31: a reload (`position` null) that replaces a switch's open still in
/// flight opens at the page and zoom that open carried, not at page 1 with
/// fit-width.
#[test]
fn a_reload_that_replaces_a_switch_open_in_flight_keeps_its_position() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(5));
    wait_pdf(&mut f, 5);
    let tid = f.tid;
    f.until("first position", |f| {
        f.app().state().viewer.get(tid).unwrap().pdf_view.is_some()
    });
    let version = f.app().state().viewer.get(tid).unwrap().version;
    // One script task, so the order is fixed: a switch push whose version
    // cannot be fetched (it drops the shown document and its open stays in
    // flight), then the reload of the declared version that replaces it.
    f.eval(&format!(
        "window.noriba.setDocument({{kind:'pdf', version:{}, position:{{page:4, pages:5, y_ratio:0, zoom:1.5}}}}); window.noriba.setDocument({{kind:'pdf', version:{version}, position:null}}); 1",
        version + 1000
    ));
    f.until_eval("document.querySelectorAll('#pdf-root .page').length", "5");
    // The page reports its position 150 ms after it opens: poll for the
    // report instead of trusting one fixed wait, then compare.
    let saved = |f: &mut Fixture| {
        let v = f.app().state().viewer.get(tid).unwrap().pdf_view.unwrap();
        (v.page, v.zoom)
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while saved(&mut f) != (4, Some(1.5)) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
        f.h.pump_all();
    }
    assert_eq!(
        saved(&mut f),
        (4, Some(1.5)),
        "the reload opens where the replaced open was going to"
    );
    assert_eq!(
        f.eval(
            "document.querySelector('#pdf-root .pdfViewer').style.getPropertyValue('--scale-factor')"
        ),
        "\"1.5\"",
        "the page itself is at the carried zoom"
    );
    assert_eq!(
        f.eval("(() => { const p = document.querySelector('#pdf-root .page[data-page=\"4\"]'); return p.offsetTop <= scrollY + 1 && scrollY < p.offsetTop + p.offsetHeight; })()"),
        "true",
        "the page itself is scrolled to the carried page"
    );
}

/// #31: the same when the replaced open has already ended on a version the
/// host no longer serves (the refused fetch came back before the reload
/// push): the carried position is still there for the reload.
#[test]
fn a_reload_after_a_switch_open_ended_on_a_stale_version_keeps_its_position() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(5));
    wait_pdf(&mut f, 5);
    let tid = f.tid;
    f.until("first position", |f| {
        f.app().state().viewer.get(tid).unwrap().pdf_view.is_some()
    });
    let version = f.app().state().viewer.get(tid).unwrap().version;
    f.eval("const f0 = window.fetch; window.fetch = async (...a) => { const r = await f0(...a); window.__status = r.status; return r; }; 1");
    f.eval(&format!(
        "window.noriba.setDocument({{kind:'pdf', version:{}, position:{{page:4, pages:5, y_ratio:0, zoom:1.5}}}}); 1",
        version + 1000
    ));
    // The refused fetch has come back before the reload is pushed.
    f.until_eval("window.__status", "404");
    f.eval(&format!(
        "window.noriba.setDocument({{kind:'pdf', version:{version}, position:null}}); 1"
    ));
    f.until_eval("document.querySelectorAll('#pdf-root .page').length", "5");
    let saved = |f: &mut Fixture| {
        let v = f.app().state().viewer.get(tid).unwrap().pdf_view.unwrap();
        (v.page, v.zoom)
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while saved(&mut f) != (4, Some(1.5)) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
        f.h.pump_all();
    }
    assert_eq!(
        saved(&mut f),
        (4, Some(1.5)),
        "the reload opens where the open that ended on a stale version was going to"
    );
}

/// I2 (final review, spec §4.2): with no PDF shown the body says
/// "Loading…" until the document opens, and keeps saying it for a
/// version that cannot be fetched (the page waits for the next push).
#[test]
fn the_loading_placeholder_shows_until_a_pdf_opens() {
    let mut f = Fixture::open_file("a.md", b"# A\n");
    f.ready_page();
    f.until_eval("document.querySelector('#doc h1')?.textContent", "\"A\"");
    f.eval(RECORD_PUSHES);
    let pdf = f.dir.path().join("doc").join("r.pdf");
    std::fs::write(&pdf, noriba_viewer::test_pdf::simple_text(2)).unwrap();
    let tid = f.tid;
    f.app().open_viewer(tid, pdf);
    f.until_eval("document.querySelectorAll('#pdf-root .page').length", "2");
    assert_eq!(f.eval("window.__pushes[0].loading"), "\"Loading…\"");
    assert_eq!(
        f.eval("document.querySelectorAll('#pdf-loading').length"),
        "0"
    );
    let version = f.app().state().viewer.get(tid).unwrap().version;
    f.eval(&format!(
        "window.noriba.setDocument({{kind:'pdf', version:{}, position:{{page:1, pages:0, y_ratio:0, zoom:null}}}}); 1",
        version + 1000
    ));
    f.until_eval(
        "document.getElementById('pdf-loading')?.textContent",
        "\"Loading…\"",
    );
    std::thread::sleep(Duration::from_millis(500));
    f.h.pump_all();
    assert_eq!(
        f.eval("document.getElementById('pdf-loading')?.textContent"),
        "\"Loading…\"",
        "an unfetchable version keeps the placeholder"
    );
    assert_eq!(f.eval("document.querySelectorAll('#pdf-root').length"), "0");
}

/// M1 (final review): closing the viewer releases the PDF in the hidden page.
#[test]
fn closing_the_viewer_releases_the_pdf() {
    let mut f = Fixture::open_file("r.pdf", &noriba_viewer::test_pdf::simple_text(2));
    wait_pdf(&mut f, 2);
    let tid = f.tid;
    f.app().close_viewer(tid);
    f.until("hidden", |f| f.window.test_viewer_visible() == Some(false));
    f.until_eval("document.querySelectorAll('#pdf-root').length", "0");
}

/// The visible area of the viewer column (`.pdfViewer`'s rect, widened to
/// its pages when they overflow it, clipped to the window viewport), as JS
/// `{left, top, right, bottom}`; the same rule as pdf-view.js' `visibleArea`.
const VISIBLE_AREA: &str = "(() => { const de = document.documentElement; const v = document.querySelector('#pdf-root .pdfViewer').getBoundingClientRect(); let right = v.right; for (const p of document.querySelectorAll('#pdf-root .page')) right = Math.max(right, p.getBoundingClientRect().right); const left = Math.max(0, v.left); right = Math.min(de.clientWidth, right); return { left, top: Math.max(0, v.top), right, bottom: Math.min(de.clientHeight, v.bottom) }; })()";

/// A 1400 x 620 window: the viewer gets a realistic width (the 800 x 600
/// test window leaves it ~120 px), still shorter than a fit-width page.
fn widen(f: &mut Fixture) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
    };
    unsafe {
        SetWindowPos(
            f.window.hwnd(),
            None,
            0,
            0,
            1400,
            620,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .unwrap();
    }
    f.until("a wide viewer", |f| {
        f.eval("document.documentElement.clientWidth > 400") == "true"
    });
}

/// `edge_annotations` opened in a viewer widened beforehand (a Markdown
/// file is shown while the window grows), so the PDF loads at its final
/// size as in real use, every trigger built.
fn open_edges() -> Fixture {
    let mut f = Fixture::open_file("a.md", b"# A\n");
    f.ready_page();
    f.until_eval("document.querySelector('#doc h1')?.textContent", "\"A\"");
    widen(&mut f);
    let pdf = f.dir.path().join("doc").join("e.pdf");
    std::fs::write(&pdf, noriba_viewer::test_pdf::edge_annotations()).unwrap();
    let tid = f.tid;
    f.app().open_viewer(tid, pdf);
    wait_pdf(&mut f, 1);
    f.until("a fit-width page in the wide viewer", |f| {
        f.eval("document.querySelector('#pdf-root .page').offsetWidth > 300") == "true"
    });
    wait_triggers(&mut f);
    f
}

/// Wait until the page's five popup triggers are built and its layers
/// stay put for 400 ms (a resize or zoom rebuilds them, debounced); fails
/// after 30 s.
fn wait_triggers(f: &mut Fixture) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        f.until("popup triggers", |f| {
            f.eval(
                "document.querySelectorAll('#pdf-root .annotationLayer .popupTriggerArea').length",
            ) == "5"
        });
        f.eval("document.querySelector('#pdf-root .annotationLayer').dataset.settle = '1'; 1");
        let until = std::time::Instant::now() + Duration::from_millis(400);
        f.until("400 ms", |_| std::time::Instant::now() >= until);
        if f.eval("!!document.querySelector('#pdf-root .annotationLayer[data-settle=\"1\"]')")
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

/// Zoom in with Ctrl+'+' until the page is wider than the viewer column
/// and the window.
fn zoom_past_the_viewer(f: &mut Fixture) {
    for _ in 0..4 {
        f.eval(
            "window.dispatchEvent(new KeyboardEvent('keydown', { key: '+', ctrlKey: true, cancelable: true })); 1",
        );
    }
    f.until("page wider than the viewer", |f| {
        f.eval("(() => { const v = document.querySelector('#pdf-root .pdfViewer'); const p = document.querySelector('#pdf-root .page'); return p.offsetWidth > v.clientWidth + 100 && p.offsetWidth > document.documentElement.clientWidth; })()")
            == "true"
    });
    wait_triggers(f);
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
fn hover(f: &mut Fixture, id: &str, scroll: &str) {
    f.eval(&format!(
        "(() => {{ const t = {}; {scroll}; }})(); 1",
        trigger_js(id)
    ));
    f.eval(&format!(
        "{}.dispatchEvent(new PointerEvent('pointerenter')); 1",
        trigger_js(id)
    ));
    f.until_eval(
        &format!(
            "(() => {{ const p = {}; return !!p && !p.hidden; }})()",
            popup_js(id)
        ),
        "true",
    );
}

/// Hide `id`'s popup the way pdf.js does when the pointer leaves.
fn unhover(f: &mut Fixture, id: &str) {
    f.eval(&format!(
        "{}.dispatchEvent(new PointerEvent('pointerleave')); 1",
        trigger_js(id)
    ));
    f.until_eval(&format!("{}.hidden", popup_js(id)), "true");
}

/// `id`'s shown popup lies inside the visible viewer area.
fn assert_popup_inside(f: &mut Fixture, id: &str, case: &str) {
    let js = format!(
        "(() => {{ const a = {VISIBLE_AREA}; const r = {}.getBoundingClientRect(); const de = document.documentElement; const ok = r.width > 0 && r.left >= a.left - 0.5 && r.right <= a.right + 0.5 && r.top >= a.top - 0.5 && r.bottom <= a.bottom + 0.5 && r.left >= -0.5 && r.right <= de.clientWidth + 0.5 && r.top >= -0.5 && r.bottom <= de.clientHeight + 0.5; return ok ? 'ok' : JSON.stringify({{ area: a, popup: r, scrollX, scrollY }}); }})()",
        popup_js(id)
    );
    let got = f.eval(&js);
    assert_eq!(
        got, "\"ok\"",
        "{case}: popup {id} outside the visible viewer area"
    );
}

/// `id`'s shown popup went left of its annotation (no room on the right),
/// so it does not cover it.
fn assert_popup_left_of_its_annotation(f: &mut Fixture, id: &str, case: &str) {
    let js = format!(
        "(() => {{ const r = {}.getBoundingClientRect(); const t = {}.getBoundingClientRect(); return r.right <= t.left + 0.5 ? 'ok' : JSON.stringify({{ popup: r, annotation: t }}); }})()",
        popup_js(id),
        trigger_js(id)
    );
    let got = f.eval(&js);
    assert_eq!(
        got, "\"ok\"",
        "{case}: popup {id} not left of its annotation"
    );
}

/// The long-line popup is at most 360 px and the visible width - 16 wide,
/// and its unbroken line wraps inside it.
fn assert_long_popup_wraps(f: &mut Fixture, case: &str) {
    let id = noriba_viewer::test_pdf::EDGE_LONG_ID;
    let js = format!(
        "(() => {{ const a = {VISIBLE_AREA}; const p = {}; const r = p.getBoundingClientRect(); const c = p.querySelector('.popupContent'); const rg = document.createRange(); rg.selectNodeContents(c); const lines = new Set([...rg.getClientRects()].map(x => Math.round(x.top))).size; const ok = r.width <= 360.5 && r.width <= a.right - a.left - 16 + 0.5 && lines >= 2 && c.scrollWidth <= c.clientWidth + 1; return ok ? 'ok' : JSON.stringify({{ area: a, width: r.width, lines, scrollWidth: c.scrollWidth, clientWidth: c.clientWidth }}); }})()",
        popup_js(id)
    );
    let got = f.eval(&js);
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
#[test]
fn edge_popups_stay_inside_the_visible_viewer_area_at_fit_width() {
    use noriba_viewer::test_pdf::{EDGE_BOTTOM_ID, EDGE_LONG_ID, EDGE_RIGHT_ID};
    let mut f = open_edges();
    hover(&mut f, EDGE_RIGHT_ID, AT_RIGHT);
    assert_popup_inside(&mut f, EDGE_RIGHT_ID, "fit, right edge");
    assert_popup_left_of_its_annotation(&mut f, EDGE_RIGHT_ID, "fit, right edge");
    unhover(&mut f, EDGE_RIGHT_ID);
    hover(&mut f, EDGE_BOTTOM_ID, AT_BOTTOM);
    assert_popup_inside(&mut f, EDGE_BOTTOM_ID, "fit, bottom edge");
    unhover(&mut f, EDGE_BOTTOM_ID);
    // First shown mid-viewport, then again at the viewport bottom: pdf.js
    // keeps its first position, so the second show must be re-checked.
    hover(&mut f, EDGE_LONG_ID, AT_LEFT);
    assert_popup_inside(&mut f, EDGE_LONG_ID, "fit, long line, first show");
    assert_long_popup_wraps(&mut f, "fit");
    unhover(&mut f, EDGE_LONG_ID);
    hover(&mut f, EDGE_LONG_ID, AT_BOTTOM);
    assert_popup_inside(
        &mut f,
        EDGE_LONG_ID,
        "fit, long line, second show at the bottom",
    );
}

/// VIEW-044: the same with the page zoomed past the viewer's width, where
/// pdf.js' 45%-of-the-page cap let a long line run off the viewer.
#[test]
fn edge_popups_stay_inside_the_visible_viewer_area_when_zoomed_in() {
    use noriba_viewer::test_pdf::{EDGE_BOTTOM_ID, EDGE_LONG_ID, EDGE_RIGHT_ID};
    let mut f = open_edges();
    zoom_past_the_viewer(&mut f);
    hover(&mut f, EDGE_RIGHT_ID, AT_RIGHT);
    assert_popup_inside(&mut f, EDGE_RIGHT_ID, "zoomed, right edge");
    assert_popup_left_of_its_annotation(&mut f, EDGE_RIGHT_ID, "zoomed, right edge");
    unhover(&mut f, EDGE_RIGHT_ID);
    hover(&mut f, EDGE_BOTTOM_ID, AT_BOTTOM);
    assert_popup_inside(&mut f, EDGE_BOTTOM_ID, "zoomed, bottom edge");
    unhover(&mut f, EDGE_BOTTOM_ID);
    hover(&mut f, EDGE_LONG_ID, AT_LEFT);
    assert_popup_inside(&mut f, EDGE_LONG_ID, "zoomed, long line");
    assert_long_popup_wraps(&mut f, "zoomed");
    unhover(&mut f, EDGE_LONG_ID);
    // The largest zoom: the long note would be taller than the viewer.
    for _ in 0..8 {
        f.eval(
            "window.dispatchEvent(new KeyboardEvent('keydown', { key: '+', ctrlKey: true, cancelable: true })); 1",
        );
    }
    f.until("zoom 5", |f| {
        f.eval("document.querySelector('#pdf-root .pdfViewer').style.getPropertyValue('--scale-factor')") == "\"5\""
    });
    wait_triggers(&mut f);
    hover(&mut f, EDGE_LONG_ID, AT_LEFT);
    assert_popup_inside(&mut f, EDGE_LONG_ID, "zoom 5, long line");
}

/// `id`'s shown popup does not overlap its annotation's trigger.
fn assert_popup_off_its_annotation(f: &mut Fixture, id: &str, case: &str) {
    let js = format!(
        "(() => {{ const r = {}.getBoundingClientRect(); const t = {}.getBoundingClientRect(); const over = r.left < t.right && r.right > t.left && r.top < t.bottom && r.bottom > t.top; return over ? JSON.stringify({{ popup: r, annotation: t }}) : 'ok'; }})()",
        popup_js(id),
        trigger_js(id)
    );
    let got = f.eval(&js);
    assert_eq!(got, "\"ok\"", "{case}: popup {id} over its annotation");
}

/// `id`'s shown popup went below or above its annotation (no room on
/// either side of it in this viewer).
fn assert_popup_above_or_below_its_annotation(f: &mut Fixture, id: &str, case: &str) {
    let js = format!(
        "(() => {{ const r = {}.getBoundingClientRect(); const t = {}.getBoundingClientRect(); return r.top >= t.bottom - 0.5 || r.bottom <= t.top + 0.5 ? 'ok' : JSON.stringify({{ popup: r, annotation: t }}); }})()",
        popup_js(id),
        trigger_js(id)
    );
    let got = f.eval(&js);
    assert_eq!(
        got, "\"ok\"",
        "{case}: popup {id} not below or above its annotation"
    );
}

/// VIEW-044 (review I1): a popup the PDF marks `/Open true` is shown by
/// pdf.js before its layer is in the document, so no `hidden` change is
/// observed. On page 1 the load's resizes would re-place it anyway; on the
/// last page its layer is built only when scrolled near, with no resize
/// after it, and it must still lie inside the visible viewer area with no
/// hover, keep pointer events (pinned: its text stays selectable) and its
/// layer must stack above the next page's.
#[test]
fn a_popup_open_on_load_stays_inside_the_visible_viewer_area() {
    use noriba_viewer::test_pdf::{EDGE_OPEN_ID, LAST_PAGE_OPEN_ID};
    let mut f = open_edges();
    f.until_eval(
        &format!(
            "(() => {{ const p = {}; return !!p && !p.hidden; }})()",
            popup_js(EDGE_OPEN_ID)
        ),
        "true",
    );
    assert_popup_inside(&mut f, EDGE_OPEN_ID, "open on load, page 1");
    assert_eq!(
        f.eval(&format!(
            "getComputedStyle({}.closest('.annotationLayer')).zIndex",
            popup_js(EDGE_OPEN_ID)
        )),
        "\"3\"",
        "the layer showing a popup stacks above the next page's layer"
    );
    assert_eq!(
        f.eval(&format!(
            "getComputedStyle({}.querySelector('.popup')).pointerEvents",
            popup_js(EDGE_OPEN_ID)
        )),
        "\"auto\"",
        "an open (pinned) popup keeps pointer events"
    );
    let pdf = f.dir.path().join("doc").join("far.pdf");
    std::fs::write(&pdf, noriba_viewer::test_pdf::open_popup_on_last_page(4)).unwrap();
    let tid = f.tid;
    f.app().open_viewer(tid, pdf);
    f.until_eval("document.querySelectorAll('#pdf-root .page').length", "4");
    f.until("page 4 laid out at fit-width", |f| {
        f.eval("document.querySelector('#pdf-root .page[data-page=\"4\"]').offsetWidth > 300")
            == "true"
    });
    let until = std::time::Instant::now() + Duration::from_millis(500);
    f.until("load resizes done", |_| std::time::Instant::now() >= until);
    f.eval("scrollTo(0, document.querySelector('#pdf-root .page[data-page=\"4\"]').offsetTop); 1");
    f.until_eval(
        &format!(
            "(() => {{ const p = {}; return !!p && !p.hidden; }})()",
            popup_js(LAST_PAGE_OPEN_ID)
        ),
        "true",
    );
    assert_popup_inside(&mut f, LAST_PAGE_OPEN_ID, "open on load, last page");
    assert_popup_off_its_annotation(&mut f, LAST_PAGE_OPEN_ID, "open on load, last page");
}

/// VIEW-044 (review I2): the widened test viewer (~420 px) is too narrow
/// for a centred note's popup on either side; it goes below (or above) the
/// note, never over it (a hover popup under the pointer would flicker).
#[test]
fn a_popup_with_no_room_beside_its_note_never_covers_it() {
    use noriba_viewer::test_pdf::EDGE_CENTRE_ID;
    let mut f = open_edges();
    hover(
        &mut f,
        EDGE_CENTRE_ID,
        "t.scrollIntoView({ block: 'center' })",
    );
    assert_popup_inside(&mut f, EDGE_CENTRE_ID, "centre note");
    assert_popup_off_its_annotation(&mut f, EDGE_CENTRE_ID, "centre note");
    assert_popup_above_or_below_its_annotation(&mut f, EDGE_CENTRE_ID, "centre note");
    let pe = format!(
        "getComputedStyle({}.querySelector('.popup')).pointerEvents",
        popup_js(EDGE_CENTRE_ID)
    );
    assert_eq!(
        f.eval(&pe),
        "\"none\"",
        "a hover popup takes no pointer events"
    );
    f.eval(&format!("{}.click(); 1", trigger_js(EDGE_CENTRE_ID)));
    assert_eq!(
        f.eval(&pe),
        "\"auto\"",
        "a pinned popup keeps pointer events"
    );
}
