//! v0.5.14: jumps in the real WebView2 for Markdown and source files: a
//! jumped-to line is centred and selected without taking focus, ranges stop
//! before the next block (D17), soft-broken and fenced lines select only
//! themselves, a find selects only the match, code selections leave the
//! gutter out, heading links scroll (#29), a jump for another version is
//! ignored, and scroll reports carry the lines on screen. The page is
//! checked through its DOM, sharing the `viewer_webview_windows.rs` fixture.
#![cfg(target_os = "windows")]

#[path = "support/webview_fixture.rs"]
mod fixture;

use fixture::Fixture;
use noriba_gui::dispatch::WidgetAction;
use noriba_gui::viewer::state::ViewMode;
use noriba_viewer::location::Location;
use noriba_viewer::protocol::IpcRequest;

/// The page's selection with whitespace runs folded to one space.
const SEL: &str = "getSelection().toString().replace(/\\s+/g,' ').trim()";

/// `n` paragraphs; paragraph `i` is on source line `2i - 1`.
fn paras(n: usize) -> String {
    (1..=n).map(|i| format!("para {i}\n\n")).collect::<String>()
}

/// A viewer on `<tmp>/doc/<name>` whose terminal's cwd is `<tmp>/doc`, so
/// replies display the bare file name.
fn open(name: &str, bytes: &[u8]) -> Fixture {
    let mut f = Fixture::open_file(name, bytes);
    let cwd = f.dir.path().join("doc").display().to_string();
    let tid = f.tid;
    f.app().test_set_terminal_cwd(tid, &cwd);
    f.ready_page();
    f
}

fn goto(f: &mut Fixture, first: u32, last: u32) -> noriba_viewer::protocol::IpcResponse {
    let t = f.tid.into_uuid().to_string();
    f.app().handle_ipc_request(IpcRequest::Goto {
        terminal: t,
        at: Location::Lines { first, last },
    })
}

#[test]
fn goto_a_markdown_line_centres_and_selects_it_without_focus() {
    let mut f = open("a.md", paras(60).as_bytes());
    f.until_eval("document.querySelectorAll('#doc p').length", "60");
    let tid = f.tid;
    let r = goto(&mut f, 59, 59);
    assert_eq!(r.data.as_deref(), Some("a.md:59 \"para 30\""), "{r:?}");
    f.until_eval(SEL, "\"para 30\"");
    assert_eq!(
        f.eval(
            "(() => { const r = getSelection().getRangeAt(0).getBoundingClientRect(); return Math.abs(r.top + r.height / 2 - innerHeight / 2) < r.height * 2; })()"
        ),
        "true"
    );
    assert_eq!(f.eval("scrollY > 0"), "true");
    assert_eq!(f.eval("document.activeElement === document.body"), "true");
    assert!(!f.app().test_viewer_focused());
    f.until("lines reported", |f| {
        f.app()
            .state()
            .viewer
            .get(tid)
            .unwrap()
            .lines_on_screen
            .is_some_and(|(a, b)| a <= 59 && 59 <= b && a > 1)
    });
}

#[test]
fn goto_a_range_selects_across_blocks_and_stops_before_the_next_block() {
    let mut f = open("a.md", paras(10).as_bytes());
    f.until_eval("document.querySelectorAll('#doc p').length", "10");
    // Line 8 is the blank line between para 4 and para 5 (D17).
    let r = goto(&mut f, 3, 8);
    assert!(r.ok, "{r:?}");
    f.until_eval(SEL, "\"para 2 para 3 para 4\"");
    // A range starting on a blank line starts at the next block.
    goto(&mut f, 4, 5);
    f.until_eval(SEL, "\"para 3\"");
}

#[test]
fn goto_a_soft_broken_line_and_a_fenced_line_select_only_that_line() {
    let mut f = open(
        "a.md",
        b"one\ntwo\nthree\n\n```\nlet a = 1;\nlet b = 2;\n```\n",
    );
    f.until_eval("document.querySelectorAll('#doc pre').length", "1");
    goto(&mut f, 2, 2);
    f.until_eval(SEL, "\"two\"");
    goto(&mut f, 7, 7);
    f.until_eval(SEL, "\"let b = 2;\"");
    goto(&mut f, 6, 6);
    f.until_eval(SEL, "\"let a = 1;\"");
}

#[test]
fn find_selects_only_the_matched_text() {
    let mut f = open("a.md", b"the quick brown fox\n");
    f.until_eval("document.querySelectorAll('#doc p').length", "1");
    let t = f.tid.into_uuid().to_string();
    let r = f.app().handle_ipc_request(IpcRequest::Find {
        terminal: t,
        query: "BROWN".into(),
        list: false,
        nth: None,
    });
    let data = r.data.clone().unwrap_or_default();
    assert!(data.starts_with("1 match for \"BROWN\""), "{r:?}");
    f.until_eval(SEL, "\"brown\"");
}

#[test]
fn goto_in_a_code_file_selects_the_lines_without_the_gutter() {
    let text: String = (1..=50).map(|i| format!("line_{i}\n")).collect();
    let mut f = open("c.rs", text.as_bytes());
    f.until_eval("document.querySelectorAll('#code span.l').length", "50");
    let r = goto(&mut f, 10, 12);
    assert!(r.ok, "{r:?}");
    f.until_eval(
        "getSelection().toString()",
        "\"line_10\\nline_11\\nline_12\"",
    );
}

#[test]
fn goto_in_raw_mode_selects_the_source_lines_and_keeps_the_mode() {
    let mut f = open("a.md", paras(30).as_bytes());
    f.until_eval("document.querySelectorAll('#doc p').length", "30");
    let tid = f.tid;
    f.app()
        .dispatch(WidgetAction::ViewerSetMode(tid, ViewMode::Raw));
    f.until_eval("document.getElementById('raw').hidden", "false");
    goto(&mut f, 41, 43);
    f.until_eval(SEL, "\"para 21 para 22\"");
    assert_eq!(f.eval("document.getElementById('raw').hidden"), "false");
    f.until("raw lines reported", |f| {
        f.app()
            .state()
            .viewer
            .get(tid)
            .unwrap()
            .lines_on_screen
            .is_some_and(|(a, b)| a <= 41 && 43 <= b)
    });
}

#[test]
fn goto_a_table_row_and_a_blank_quote_line_select_the_nearest_text() {
    let mut f = open(
        "a.md",
        b"> q1
>
> q2

| a | b |
|---|---|
| 1 | 2 |
",
    );
    f.until_eval("document.querySelectorAll('#doc td').length", "2");
    // Every cell of the row.
    goto(&mut f, 7, 7);
    f.until_eval(SEL, "\"1 2\"");
    // A blank line inside the quote starts at the next paragraph (D17).
    goto(&mut f, 2, 3);
    f.until_eval(SEL, "\"q2\"");
    // ...and a range ending on it ends at the previous one.
    goto(&mut f, 1, 2);
    f.until_eval(SEL, "\"q1\"");
}

#[test]
fn a_heading_link_scrolls_to_the_heading_and_a_missing_one_does_nothing() {
    // Paragraphs after the headings so each can reach the viewport top.
    let md = format!(
        "[go](#overview)\n\n[jp](#概要)\n\n[none](#nope)\n\n{}## Overview\n\ntext\n\n## 概要\n\nj\n\n{}",
        paras(80),
        paras(40)
    );
    let mut f = open("a.md", md.as_bytes());
    f.until_eval("!!document.getElementById('h-概要')", "true");
    let click = |text: &str| {
        format!(
            "[...document.querySelectorAll('#doc a')].find((a) => a.textContent === '{text}').click(); 1"
        )
    };
    f.eval(&click("go"));
    f.until_eval(
        "scrollY > 0 && Math.abs(document.getElementById('h-overview').getBoundingClientRect().top) < 40",
        "true",
    );
    assert_eq!(f.eval("location.hash"), "\"\"");
    f.eval("scrollTo(0, 0); 1");
    f.eval(&click("jp"));
    f.until_eval(
        "scrollY > 0 && Math.abs(document.getElementById('h-概要').getBoundingClientRect().top) < 40",
        "true",
    );
    assert_eq!(f.eval("location.hash"), "\"\"");
    f.eval("scrollTo(0, 0); 1");
    f.eval(&click("none"));
    assert_eq!(f.eval("scrollY"), "0");
    assert_eq!(f.eval("location.hash"), "\"\"");
}

#[test]
fn a_jump_for_another_version_is_ignored_and_the_first_report_carries_lines() {
    let mut f = open("a.md", paras(5).as_bytes());
    let tid = f.tid;
    // The report posted at the end of setDocument, with no scroll at all.
    f.until("first report", |f| {
        f.app().state().viewer.get(tid).unwrap().lines_on_screen == Some((1, 9))
    });
    f.eval(
        "window.noriba.jumpTo({seq:99, version:123456, target:{kind:'lines',first:9,last:9,text:null}}); 1",
    );
    assert_eq!(f.eval(SEL), "\"\"");
    assert_eq!(f.eval("scrollY"), "0");
}

/// CommonMark renders a line ending inside an inline code span as a space,
/// so a span crossing a source line leaves no "\n" in the block's text.
const CODE_SPAN_DOC: &[u8] =
    b"intro\n\n- item one `code that\n  spans lines` and more\n  line three here\n  line four here\n\nafter\n";

fn find(f: &mut Fixture, query: &str) -> noriba_viewer::protocol::IpcResponse {
    let t = f.tid.into_uuid().to_string();
    f.app().handle_ipc_request(IpcRequest::Find {
        terminal: t,
        query: query.into(),
        list: false,
        nth: None,
    })
}

#[test]
fn goto_after_a_code_span_crossing_lines_selects_the_right_line() {
    let mut f = open("a.md", CODE_SPAN_DOC);
    f.until_eval("document.querySelectorAll('#doc li').length", "1");
    goto(&mut f, 6, 6);
    f.until_eval(SEL, "\"line four here\"");
    goto(&mut f, 5, 5);
    f.until_eval(SEL, "\"line three here\"");
    // A line inside the span selects the whole span.
    goto(&mut f, 4, 4);
    f.until_eval(
        &format!(
            "(() => {{ const s = {SEL}; return s.length > 0 && s.includes('spans lines'); }})()"
        ),
        "true",
    );
    goto(&mut f, 8, 8);
    f.until_eval(SEL, "\"after\"");
    // A find's jump carries the text, matched inside the right line.
    let r = find(&mut f, "line four");
    assert!(r.ok, "{r:?}");
    f.until_eval(SEL, "\"line four\"");
    let r = find(&mut f, "line three");
    assert!(r.ok, "{r:?}");
    f.until_eval(SEL, "\"line three\"");
}
