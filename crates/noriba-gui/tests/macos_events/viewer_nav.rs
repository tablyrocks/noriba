//! v0.5.14: jumps, finds and the outline in the real WKWebView, mirroring
//! `viewer_nav_windows.rs` / `viewer_nav_pdf_windows.rs`: a jumped-to line
//! is centred and selected without taking focus, ranges stop before the next
//! block (D17), soft-broken and fenced lines select only themselves, a find
//! selects only the match, code selections leave the gutter out, heading
//! links scroll (#29), the first scroll report carries the lines on screen,
//! and in a PDF `goto p.N` reports that page, a find selects the match even
//! on a far page and the outline lists the bookmarks. The page is checked
//! through its DOM. macOS differences: hidden harness windows get no
//! animation frames (the PDF tests install the rAF test seam), and host
//! state is polled with a render per turn, as the Windows fixture paints.

use std::sync::mpsc::Receiver;

use noriba_gui::app::App;
use noriba_gui::platform::macos::test_synth::{HarnessDir, MacHarness};
use noriba_gui::state::ids::TerminalId;
use noriba_viewer::location::Location;
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

use super::viewer::{ready, until_eval, wait_page};
use super::viewer_code::open_viewer_file;

/// The page's selection with whitespace runs folded to one space.
const SEL: &str = "getSelection().toString().replace(/\\s+/g,' ').trim()";
const PAGES_RENDERED: &str = "document.querySelectorAll('#pdf-root .page canvas').length";

/// `n` paragraphs; paragraph `i` is on source line `2i - 1`.
fn paras(n: usize) -> String {
    (1..=n).map(|i| format!("para {i}\n\n")).collect::<String>()
}

/// Render, pump, until `f` holds (the Windows fixture paints every turn, so
/// Phase A applies page reports and answers parked requests).
fn until_host(h: &MacHarness, what: &str, mut f: impl FnMut(&MacHarness) -> bool) {
    wait_page(h, what, |h| {
        h.render();
        f(h)
    });
}

/// A ready viewer on `<tmp>/doc/<name>` whose terminal's cwd is `<tmp>/doc`,
/// so replies display the bare file name.
fn open(name: &str, bytes: &[u8]) -> (MacHarness, TerminalId) {
    let (h, doc, tid) = open_viewer_file(name, bytes);
    let cwd = doc.parent().unwrap().display().to_string();
    h.with_app(|a| a.test_set_terminal_cwd(tid, &cwd));
    (h, tid)
}

/// Answer `req` on the UI thread and render, so the jump reaches the page.
fn request(h: &MacHarness, req: IpcRequest) -> IpcResponse {
    let r = h.with_app(|a| a.handle_ipc_request(req));
    h.render();
    r
}

fn goto(h: &MacHarness, tid: TerminalId, first: u32, last: u32) -> IpcResponse {
    request(
        h,
        IpcRequest::Goto {
            terminal: tid.into_uuid().to_string(),
            at: Location::Lines { first, last },
        },
    )
}

fn lines_on_screen(a: &mut App, tid: TerminalId) -> Option<(u32, u32)> {
    a.state().viewer.get(tid).unwrap().lines_on_screen
}

pub fn view062_goto_a_markdown_line_centres_and_selects_it_without_focus() {
    let (h, tid) = open("a.md", paras(60).as_bytes());
    until_eval(&h, "document.querySelectorAll('#doc p').length", "60");
    let r = goto(&h, tid, 59, 59);
    assert_eq!(r.data.as_deref(), Some("a.md:59 \"para 30\""), "{r:?}");
    until_eval(&h, SEL, "\"para 30\"");
    assert_eq!(
        h.page_eval(
            "(() => { const r = getSelection().getRangeAt(0).getBoundingClientRect(); return Math.abs(r.top + r.height / 2 - innerHeight / 2) < r.height * 2; })()"
        ),
        "true"
    );
    assert_eq!(h.page_eval("scrollY > 0"), "true");
    assert_eq!(
        h.page_eval("document.activeElement === document.body"),
        "true"
    );
    assert!(!h.with_app(|a| a.test_viewer_focused()));
    until_host(&h, "lines reported", |h| {
        h.with_app(|a| lines_on_screen(a, tid))
            .is_some_and(|(a, b)| a <= 59 && 59 <= b && a > 1)
    });
}

pub fn view062_goto_a_range_stops_before_the_next_block() {
    let (h, tid) = open("a.md", paras(10).as_bytes());
    until_eval(&h, "document.querySelectorAll('#doc p').length", "10");
    // Line 8 is the blank line between para 4 and para 5 (D17).
    let r = goto(&h, tid, 3, 8);
    assert!(r.ok, "{r:?}");
    until_eval(&h, SEL, "\"para 2 para 3 para 4\"");
    // A range starting on a blank line starts at the next block.
    goto(&h, tid, 4, 5);
    until_eval(&h, SEL, "\"para 3\"");
}

pub fn view062_goto_a_soft_broken_line_selects_only_that_line() {
    let (h, tid) = open(
        "a.md",
        b"one\ntwo\nthree\n\n```\nlet a = 1;\nlet b = 2;\n```\n",
    );
    until_eval(&h, "document.querySelectorAll('#doc pre').length", "1");
    goto(&h, tid, 2, 2);
    until_eval(&h, SEL, "\"two\"");
    goto(&h, tid, 7, 7);
    until_eval(&h, SEL, "\"let b = 2;\"");
    goto(&h, tid, 6, 6);
    until_eval(&h, SEL, "\"let a = 1;\"");
}

/// CommonMark renders a line ending inside an inline code span as a space,
/// so a span crossing a source line leaves no "\n" in the block's text.
const CODE_SPAN_DOC: &[u8] =
    b"intro\n\n- item one `code that\n  spans lines` and more\n  line three here\n  line four here\n\nafter\n";

pub fn view062_goto_after_a_code_span_crossing_lines_selects_the_right_line() {
    let (h, tid) = open("a.md", CODE_SPAN_DOC);
    until_eval(&h, "document.querySelectorAll('#doc li').length", "1");
    goto(&h, tid, 6, 6);
    until_eval(&h, SEL, "\"line four here\"");
    goto(&h, tid, 5, 5);
    until_eval(&h, SEL, "\"line three here\"");
    // A line inside the span selects the whole span.
    goto(&h, tid, 4, 4);
    until_eval(
        &h,
        &format!(
            "(() => {{ const s = {SEL}; return s.length > 0 && s.includes('spans lines'); }})()"
        ),
        "true",
    );
    goto(&h, tid, 8, 8);
    until_eval(&h, SEL, "\"after\"");
    // A find's jump carries the text, matched inside the right line.
    let r = find(&h, tid, "line four", None);
    assert!(r.ok, "{r:?}");
    until_eval(&h, SEL, "\"line four\"");
    let r = find(&h, tid, "line three", None);
    assert!(r.ok, "{r:?}");
    until_eval(&h, SEL, "\"line three\"");
}

pub fn view062_find_selects_only_the_matched_text() {
    let (h, tid) = open("a.md", b"the quick brown fox\n");
    until_eval(&h, "document.querySelectorAll('#doc p').length", "1");
    let r = request(
        &h,
        IpcRequest::Find {
            terminal: tid.into_uuid().to_string(),
            query: "BROWN".into(),
            list: false,
            nth: None,
        },
    );
    let data = r.data.clone().unwrap_or_default();
    assert!(data.starts_with("1 match for \"BROWN\""), "{r:?}");
    until_eval(&h, SEL, "\"brown\"");
}

pub fn view062_goto_in_a_code_file_selects_the_lines_without_the_gutter() {
    let text: String = (1..=50).map(|i| format!("line_{i}\n")).collect();
    let (h, tid) = open("c.rs", text.as_bytes());
    until_eval(&h, "document.querySelectorAll('#code span.l').length", "50");
    let r = goto(&h, tid, 10, 12);
    assert!(r.ok, "{r:?}");
    until_eval(
        &h,
        "getSelection().toString()",
        "\"line_10\\nline_11\\nline_12\"",
    );
}

pub fn view062_a_heading_link_scrolls_to_the_heading() {
    // Paragraphs after the headings so each can reach the viewport top.
    let md = format!(
        "[go](#overview)\n\n[jp](#概要)\n\n[none](#nope)\n\n{}## Overview\n\ntext\n\n## 概要\n\nj\n\n{}",
        paras(80),
        paras(40)
    );
    let (h, _) = open("a.md", md.as_bytes());
    until_eval(&h, "!!document.getElementById('h-概要')", "true");
    let click = |text: &str| {
        format!(
            "[...document.querySelectorAll('#doc a')].find((a) => a.textContent === '{text}').click(); 1"
        )
    };
    h.page_eval(&click("go"));
    until_eval(
        &h,
        "scrollY > 0 && Math.abs(document.getElementById('h-overview').getBoundingClientRect().top) < 40",
        "true",
    );
    assert_eq!(h.page_eval("location.hash"), "\"\"");
    h.page_eval("scrollTo(0, 0); 1");
    h.page_eval(&click("jp"));
    until_eval(
        &h,
        "scrollY > 0 && Math.abs(document.getElementById('h-概要').getBoundingClientRect().top) < 40",
        "true",
    );
    assert_eq!(h.page_eval("location.hash"), "\"\"");
    h.page_eval("scrollTo(0, 0); 1");
    h.page_eval(&click("none"));
    assert_eq!(h.page_eval("scrollY"), "0");
    assert_eq!(h.page_eval("location.hash"), "\"\"");
}

pub fn view062_the_first_scroll_report_carries_the_lines_on_screen() {
    let (h, tid) = open("a.md", paras(5).as_bytes());
    // The report posted at the end of setDocument, with no scroll at all.
    until_host(&h, "first report", |h| {
        h.with_app(|a| lines_on_screen(a, tid)) == Some((1, 9))
    });
}

/// Boot with the viewer, open `<dir>/doc/r.pdf` holding `bytes` in a seeded
/// terminal whose cwd is `<dir>/doc`, wait for the page and install the rAF
/// test seam (as `viewer_pdf.rs`'s `open_pdf_file` does), then wait until
/// `pages` page boxes, a canvas and a text layer are built.
fn open_pdf(bytes: &[u8], pages: usize) -> (MacHarness, TerminalId) {
    let dir = HarnessDir::new();
    let doc_dir = dir.path().join("doc");
    std::fs::create_dir_all(&doc_dir).unwrap();
    let doc = doc_dir.join("r.pdf");
    std::fs::write(&doc, bytes).unwrap();
    let h = MacHarness::boot_with_viewer(dir);
    let tid = h.with_app(|a| a.test_seed_active_terminal());
    let cwd = doc_dir.display().to_string();
    h.with_app(|a| a.test_set_terminal_cwd(tid, &cwd));
    h.with_app(|a| a.open_viewer(tid, doc.clone()));
    h.render();
    h.pump_until("page created", |h| {
        h.main_window_services().test_viewer_page().is_some()
    });
    ready(&h);
    // Hidden harness windows get no animation frames: pdf.js rendering would
    // stall, so the test seam swaps rAF for a timer.
    h.page_eval("window.noriba.testPolyfillRaf(); 1");
    until_eval(
        &h,
        "document.querySelectorAll('#pdf-root .page').length",
        &pages.to_string(),
    );
    wait_page(&h, "first canvas", |h| h.page_eval(PAGES_RENDERED) != "0");
    wait_page(&h, "text layer", |h| {
        h.page_eval("document.querySelectorAll('#pdf-root .page .textLayer span').length") != "0"
    });
    (h, tid)
}

/// Park `req` (it is answered by the page) and pump until its answer.
fn park(h: &MacHarness, req: IpcRequest) -> IpcResponse {
    let rx: Receiver<IpcResponse> = h.with_app(|a| a.test_park_request(req));
    let mut reply = None;
    until_host(h, "parked request answered", |_| {
        reply = rx.try_recv().ok();
        reply.is_some()
    });
    reply.unwrap()
}

fn find(h: &MacHarness, tid: TerminalId, query: &str, nth: Option<u32>) -> IpcResponse {
    park(
        h,
        IpcRequest::Find {
            terminal: tid.into_uuid().to_string(),
            query: query.into(),
            list: false,
            nth,
        },
    )
}

fn shown_page(h: &MacHarness, tid: TerminalId) -> Option<u32> {
    h.with_app(|a| a.state().viewer.get(tid).unwrap().pdf_view.map(|v| v.page))
}

/// The page's own position as `pdf-view.js`'s `currentPosition` computes it
/// (v0.5.8): the page at the viewport top and how far down it the viewport
/// top is, in thousandths, as `"<page>:<ratio>"`.
const POS: &str = "(() => { const ps = [...document.querySelectorAll('#pdf-root .page')]; let i = ps.findIndex((p) => p.offsetTop + p.offsetHeight > scrollY); if (i < 0) i = ps.length - 1; const p = ps[i]; return (i + 1) + ':' + Math.round(1000 * Math.min(1, Math.max(0, (scrollY - p.offsetTop) / (p.offsetHeight || 1)))); })()";

/// The page the selection starts on (`""` without a selection).
const SEL_PAGE: &str = "getSelection().rangeCount ? getSelection().getRangeAt(0).startContainer.parentElement.closest('.page').dataset.page : ''";

/// Wait until the host holds the page's current scroll position (the report
/// a jump ends with) and return its page.
fn until_reported(h: &MacHarness, tid: TerminalId) -> u32 {
    let mut page = 0;
    until_host(h, "the position after the jump reported", |h| {
        let pos = h.page_eval(POS);
        let (p, r) = pos.trim_matches('"').split_once(':').unwrap();
        let (p, r): (u32, i64) = (p.parse().unwrap(), r.parse().unwrap());
        let v = h.with_app(|a| a.state().viewer.get(tid).unwrap().pdf_view);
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
/// a mapping that did not skip it would select "line 8". With the match
/// centred the viewport top (the reported page, v0.5.8's position contract)
/// may be on the page before it.
fn until_match_shown(h: &MacHarness, tid: TerminalId, page: u32) {
    until_eval(h, SEL_PAGE, &format!("\"{page}\""));
    until_eval(h, SEL, "\"line 7\"");
    assert_eq!(
        h.page_eval(
            "(() => { const r = getSelection().getRangeAt(0).getBoundingClientRect(); const max = document.documentElement.scrollHeight - innerHeight; return r.top >= 0 && r.bottom <= innerHeight && (Math.abs(r.top + r.height / 2 - innerHeight / 2) < 40 || scrollY <= 0 || scrollY >= max - 1); })()"
        ),
        "true",
        "the match is on screen, centred unless the scroll is at an end"
    );
    let shown = until_reported(h, tid);
    assert!(
        shown == page || shown + 1 == page,
        "reported p.{shown} for a match on p.{page}"
    );
}

pub fn view063_goto_a_pdf_page_reports_that_page() {
    let (h, tid) = open_pdf(&noriba_viewer::test_pdf::simple_text(5), 5);
    let r = request(
        &h,
        IpcRequest::Goto {
            terminal: tid.into_uuid().to_string(),
            at: Location::Pages { first: 4, last: 4 },
        },
    );
    assert_eq!(r.data.as_deref(), Some("r.pdf p.4 of 5"), "{r:?}");
    until_host(&h, "page 4 reported", |h| shown_page(h, tid) == Some(4));
    // D12: the page's top is at the viewport's top, nothing is selected.
    assert_eq!(
        h.page_eval(
            "Math.abs(document.querySelectorAll('#pdf-root .page')[3].getBoundingClientRect().top) < 2"
        ),
        "true"
    );
    assert_eq!(h.page_eval("getSelection().isCollapsed"), "true");
}

pub fn view063_find_in_a_pdf_selects_the_match_on_a_far_page() {
    let (h, tid) = open_pdf(&noriba_viewer::test_pdf::simple_text(5), 5);
    // The harness renders, so `viewer_declared` is already set; harmless.
    h.with_app(|a| a.test_set_viewer_declared(Some(tid)));
    let r = find(&h, tid, "LINE 7", None);
    let data = r.data.clone().unwrap_or_default();
    assert!(
        data.starts_with("5 matches for \"LINE 7\" in r.pdf\n1  r.pdf p.1  "),
        "{r:?}"
    );
    assert!(
        data.contains("\n5  r.pdf p.5  ") && data.ends_with("\njumped to #1 (r.pdf p.1)"),
        "{data}"
    );
    until_match_shown(&h, tid, 1);
    // The excerpt is the folded text around the match, cut with an ellipsis.
    assert!(
        data.contains("\n1  r.pdf p.1  …ck brown fox jumps over the lazy dog p1 line 7: the quick brown fox jumps over the laz…\n"),
        "{data}"
    );
    // Page 5 is past the observer's margin: its layers were never built.
    assert_eq!(
        h.page_eval(
            "document.querySelectorAll('#pdf-root .page')[4].querySelector('.textLayer') === null"
        ),
        "true",
        "page 5 starts without a text layer"
    );
    let r = find(&h, tid, "line 7", Some(5));
    assert!(
        r.data
            .as_deref()
            .is_some_and(|d| d.ends_with("jumped to #5 (r.pdf p.5)")),
        "{r:?}"
    );
    until_match_shown(&h, tid, 5);
    assert_eq!(
        h.page_eval(
            "document.querySelectorAll('#pdf-root .page')[4].querySelector('.textLayer') !== null"
        ),
        "true",
        "the far page's text layer was built"
    );
    assert_eq!(
        h.page_eval("document.activeElement === document.body"),
        "true"
    );
    assert!(!h.with_app(|a| a.test_viewer_focused()));
}

pub fn view063_outline_lists_the_bookmarks() {
    let (h, tid) = open_pdf(&noriba_viewer::test_pdf::with_outline(3), 3);
    let r = park(
        &h,
        IpcRequest::Outline {
            terminal: tid.into_uuid().to_string(),
        },
    );
    assert_eq!(
        r.data.as_deref(),
        Some("p.1  Chapter One\np.2  Chapter Two\np.2    Section 2.1"),
        "{r:?}"
    );
    // One harness at a time: the first is dropped before the second boots.
    drop(h);
    let (h, tid) = open_pdf(&noriba_viewer::test_pdf::simple_text(2), 2);
    let r = park(
        &h,
        IpcRequest::Outline {
            terminal: tid.into_uuid().to_string(),
        },
    );
    assert_eq!(
        r.data.as_deref(),
        Some("no outline (the PDF has no bookmarks)"),
        "{r:?}"
    );
}
