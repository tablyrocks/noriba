//! v0.5.14: jumps and searches in a PDF in the real WebView2: `goto p.N`
//! reports that page, a find lists every page's matches and selects the
//! chosen one in its text layer (even on a page whose layers were never
//! built), `--next` steps through the pages and stops at the last match, and
//! the outline lists the bookmarks. The page is checked through its DOM,
//! sharing the `viewer_webview_windows.rs` fixture.
#![cfg(target_os = "windows")]

#[path = "support/webview_fixture.rs"]
mod fixture;

use std::sync::mpsc::Receiver;
use std::time::Duration;

use fixture::Fixture;
use noriba_viewer::location::Location;
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

/// The page's selection with whitespace runs folded to one space.
const SEL: &str = "getSelection().toString().replace(/\\s+/g,' ').trim()";
const PAGES_RENDERED: &str = "document.querySelectorAll('#pdf-root .page canvas').length";

/// Page ready, `pages` page boxes laid out, a canvas and a text layer built
/// (as in `viewer_pdf_windows.rs`).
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

/// A shown PDF `<tmp>/doc/r.pdf` whose terminal's cwd is `<tmp>/doc`, so
/// replies display the bare file name.
fn open_pdf(bytes: &[u8], pages: usize) -> Fixture {
    let mut f = Fixture::open_file("r.pdf", bytes);
    let cwd = f.dir.path().join("doc").display().to_string();
    let tid = f.tid;
    f.app().test_set_terminal_cwd(tid, &cwd);
    wait_pdf(&mut f, pages);
    f
}

fn terminal(f: &Fixture) -> String {
    f.tid.into_uuid().to_string()
}

/// Park `req` (it is answered by the page) and pump until its answer.
fn park(f: &mut Fixture, req: IpcRequest) -> IpcResponse {
    let rx: Receiver<IpcResponse> = f.app().test_park_request(req);
    let mut reply = None;
    f.until("parked request answered", |_| {
        reply = rx.try_recv().ok();
        reply.is_some()
    });
    reply.unwrap()
}

fn find(f: &mut Fixture, query: &str, nth: Option<u32>) -> IpcResponse {
    let t = terminal(f);
    park(
        f,
        IpcRequest::Find {
            terminal: t,
            query: query.into(),
            list: false,
            nth,
        },
    )
}

fn step(f: &mut Fixture, forward: bool) -> IpcResponse {
    let t = terminal(f);
    park(
        f,
        IpcRequest::FindStep {
            terminal: t,
            forward,
        },
    )
}

fn shown_page(f: &mut Fixture) -> Option<u32> {
    let tid = f.tid;
    f.app()
        .state()
        .viewer
        .get(tid)
        .unwrap()
        .pdf_view
        .map(|v| v.page)
}

fn until_page(f: &mut Fixture, page: u32) {
    f.until(&format!("page {page} reported"), |f| {
        shown_page(f) == Some(page)
    });
}

/// The page's own position as `pdf-view.js`'s `currentPosition` computes it
/// (v0.5.8): the page at the viewport top and how far down it the viewport
/// top is, in thousandths, as `"<page>:<ratio>"`.
const POS: &str = "(() => { const ps = [...document.querySelectorAll('#pdf-root .page')]; let i = ps.findIndex((p) => p.offsetTop + p.offsetHeight > scrollY); if (i < 0) i = ps.length - 1; const p = ps[i]; return (i + 1) + ':' + Math.round(1000 * Math.min(1, Math.max(0, (scrollY - p.offsetTop) / (p.offsetHeight || 1)))); })()";

/// The page the selection starts on (`""` without a selection).
const SEL_PAGE: &str = "getSelection().rangeCount ? getSelection().getRangeAt(0).startContainer.parentElement.closest('.page').dataset.page : ''";

/// Wait until the host holds the page's current scroll position (the report
/// a jump ends with) and return its page.
fn until_reported(f: &mut Fixture) -> u32 {
    let tid = f.tid;
    let mut page = 0;
    f.until("the position after the jump reported", |f| {
        let pos = f.eval(POS);
        let (p, r) = pos.trim_matches('"').split_once(':').unwrap();
        let (p, r): (u32, i64) = (p.parse().unwrap(), r.parse().unwrap());
        let v = f.app().state().viewer.get(tid).unwrap().pdf_view;
        if v.is_some_and(|v| v.page == p && ((v.y_ratio * 1000.0).round() as i64 - r).abs() <= 2) {
            page = p;
            return true;
        }
        false
    });
    page
}

/// Wait until match `page`'s text "line 7" is selected and centred, and its
/// position reported. pdf.js gives each `simple_text` page an empty `hasEOL`
/// item after the heading (no DOM span), so "line 7" is item 8 but span 7:
/// a mapping that did not skip it would select "line 8". The test window's
/// pages are shorter than its viewport, so with the match centred the
/// viewport top (the reported page, v0.5.8's position contract) may be on
/// the page before it.
fn until_match_shown(f: &mut Fixture, page: u32) {
    f.until_eval(SEL_PAGE, &format!("\"{page}\""));
    f.until_eval(SEL, "\"line 7\"");
    assert_eq!(
        f.eval(
            "(() => { const r = getSelection().getRangeAt(0).getBoundingClientRect(); const max = document.documentElement.scrollHeight - innerHeight; return r.top >= 0 && r.bottom <= innerHeight && (Math.abs(r.top + r.height / 2 - innerHeight / 2) < 40 || scrollY <= 0 || scrollY >= max - 1); })()"
        ),
        "true",
        "the match is on screen, centred unless the scroll is at an end"
    );
    let shown = until_reported(f);
    assert!(
        shown == page || shown + 1 == page,
        "reported p.{shown} for a match on p.{page}"
    );
}

#[test]
fn goto_a_pdf_page_reports_that_page() {
    let mut f = open_pdf(&noriba_viewer::test_pdf::simple_text(5), 5);
    let t = terminal(&f);
    let r = f.app().handle_ipc_request(IpcRequest::Goto {
        terminal: t,
        at: Location::Pages { first: 4, last: 4 },
    });
    assert_eq!(r.data.as_deref(), Some("r.pdf p.4 of 5"), "{r:?}");
    until_page(&mut f, 4);
    // D12: the page's top is at the viewport's top, nothing is selected.
    assert_eq!(
        f.eval("Math.abs(document.querySelectorAll('#pdf-root .page')[3].getBoundingClientRect().top) < 2"),
        "true"
    );
    assert_eq!(f.eval("getSelection().isCollapsed"), "true");
}

#[test]
fn find_in_a_pdf_lists_every_page_and_selects_the_match_even_on_a_far_page() {
    let mut f = open_pdf(&noriba_viewer::test_pdf::simple_text(5), 5);
    let tid = f.tid;
    // The fixture renders, so `viewer_declared` is already set; harmless.
    f.app().test_set_viewer_declared(Some(tid));
    let r = find(&mut f, "LINE 7", None);
    let data = r.data.clone().unwrap_or_default();
    assert!(
        data.starts_with("5 matches for \"LINE 7\" in r.pdf\n1  r.pdf p.1  "),
        "{r:?}"
    );
    assert!(
        data.contains("\n5  r.pdf p.5  ") && data.ends_with("\njumped to #1 (r.pdf p.1)"),
        "{data}"
    );
    until_match_shown(&mut f, 1);
    // The excerpt is the folded text around the match, cut with an ellipsis.
    assert!(
        data.contains("\n1  r.pdf p.1  …ck brown fox jumps over the lazy dog p1 line 7: the quick brown fox jumps over the laz…\n"),
        "{data}"
    );
    // Page 5 is past the observer's margin: its layers were never built.
    assert_eq!(
        f.eval(
            "document.querySelectorAll('#pdf-root .page')[4].querySelector('.textLayer') === null"
        ),
        "true",
        "page 5 starts without a text layer"
    );
    let r = find(&mut f, "line 7", Some(5));
    assert!(
        r.data
            .as_deref()
            .is_some_and(|d| d.ends_with("jumped to #5 (r.pdf p.5)")),
        "{r:?}"
    );
    until_match_shown(&mut f, 5);
    assert_eq!(
        f.eval(
            "document.querySelectorAll('#pdf-root .page')[4].querySelector('.textLayer') !== null"
        ),
        "true",
        "the far page's text layer was built"
    );
    assert_eq!(f.eval("document.activeElement === document.body"), "true");
    assert!(!f.app().test_viewer_focused());
}

#[test]
fn outline_lists_the_bookmarks_and_a_plain_pdf_has_none() {
    let mut f = open_pdf(&noriba_viewer::test_pdf::with_outline(3), 3);
    let t = terminal(&f);
    let r = park(&mut f, IpcRequest::Outline { terminal: t });
    assert_eq!(
        r.data.as_deref(),
        Some("p.1  Chapter One\np.2  Chapter Two\np.2    Section 2.1"),
        "{r:?}"
    );
    drop(f);
    let mut f = open_pdf(&noriba_viewer::test_pdf::simple_text(2), 2);
    let t = terminal(&f);
    let r = park(&mut f, IpcRequest::Outline { terminal: t });
    assert_eq!(
        r.data.as_deref(),
        Some("no outline (the PDF has no bookmarks)"),
        "{r:?}"
    );
}

#[test]
fn find_next_steps_through_the_pages_and_stops_at_the_last_match() {
    let mut f = open_pdf(&noriba_viewer::test_pdf::simple_text(3), 3);
    let r = find(&mut f, "line 7", None);
    let data = r.data.clone().unwrap_or_default();
    assert!(
        data.starts_with("3 matches for \"line 7\" in r.pdf\n"),
        "{r:?}"
    );
    until_match_shown(&mut f, 1);

    let r = step(&mut f, true);
    let data = r.data.clone().unwrap_or_default();
    assert!(data.starts_with("jumped to #2 of 3 (r.pdf p.2)"), "{r:?}");
    until_match_shown(&mut f, 2);

    let r = step(&mut f, true);
    let data = r.data.clone().unwrap_or_default();
    assert!(data.starts_with("jumped to #3 of 3 (r.pdf p.3)"), "{r:?}");
    until_match_shown(&mut f, 3);
    let tid = f.tid;
    let at_last = f.app().state().viewer.get(tid).unwrap().pdf_view;

    let r = step(&mut f, true);
    assert!(!r.ok, "{r:?}");
    assert_eq!(
        r.error.as_deref(),
        Some("no more matches (3 of 3)"),
        "{r:?}"
    );
    // Nothing moved: still the third match, at the same position.
    assert_eq!(f.eval(SEL_PAGE), "\"3\"");
    assert_eq!(f.app().state().viewer.get(tid).unwrap().pdf_view, at_last);

    let r = find(&mut f, "zzz", None);
    assert!(!r.ok, "{r:?}");
    assert_eq!(r.error.as_deref(), Some("no matches for \"zzz\""), "{r:?}");
}

/// WebKit (macOS 26) has no `ReadableStream.prototype[Symbol.asyncIterator]`,
/// which pdf.js's `getTextContent()` needs (`for await` over the stream).
/// Removing it here simulates that page: the search index must still read
/// every page's text through the stream's reader.
#[test]
fn find_in_a_pdf_works_without_readable_stream_async_iteration() {
    let mut f = open_pdf(&noriba_viewer::test_pdf::simple_text(3), 3);
    assert_eq!(
        f.eval(
            "delete ReadableStream.prototype[Symbol.asyncIterator]; typeof ReadableStream.prototype[Symbol.asyncIterator]"
        ),
        "\"undefined\""
    );
    let r = find(&mut f, "line 7", None);
    let data = r.data.clone().unwrap_or_default();
    assert!(
        data.starts_with("3 matches for \"line 7\" in r.pdf"),
        "{r:?}"
    );
    f.until_eval(SEL, "\"line 7\"");
}

/// A match on page 1 sits in the top half of the viewport, so centring it
/// clamps the scroll at 0 (inside the top margin above page 1). A resize
/// notification that keeps the fit (only the viewer's height changes) must
/// leave that scroll alone: `currentPosition` cannot represent the top
/// margin, so restoring it would snap the scroll to page 1's top.
#[test]
fn a_resize_that_keeps_the_fit_leaves_a_centred_match_where_it_is() {
    let mut f = open_pdf(&noriba_viewer::test_pdf::simple_text(3), 3);
    let r = find(&mut f, "line 7", None);
    assert!(r.ok, "{r:?}");
    f.until_eval(SEL, "\"line 7\"");
    f.until_eval("scrollY", "0");
    assert_eq!(
        f.eval("scrollY"),
        "0",
        "centring page 1's match clamps at 0"
    );
    // Grow only the viewer column's height: the width, hence the fit, stays.
    assert_eq!(
        f.eval(
            "window.__t0 = Date.now(); const d = document.createElement('div'); d.style.height = '1px'; document.querySelector('#pdf-root .pdfViewer').appendChild(d); 1"
        ),
        "1"
    );
    // Past the observer callback's 100 ms debounce.
    f.until("resize settled", |f| {
        std::thread::sleep(Duration::from_millis(50));
        f.eval("Date.now() - window.__t0 > 300") == "true"
    });
    assert_eq!(f.eval("scrollY"), "0", "the resize kept the scroll");
    assert_eq!(f.eval(SEL), "\"line 7\"");
}
