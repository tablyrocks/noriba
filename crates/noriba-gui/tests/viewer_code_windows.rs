//! v0.5.13: source files in the viewer, in the real WebView2: line quotes
//! from CRLF files, live reload keeping the scroll, a binary file, switching
//! a terminal between code and Markdown, and a file over the highlight limit.
//! The page is checked through its DOM, as in `viewer_webview_windows.rs`,
//! whose fixture this binary shares.
#![cfg(target_os = "windows")]

#[path = "support/webview_fixture.rs"]
mod fixture;

use fixture::Fixture;
use noriba_gui::dispatch::WidgetAction;
use noriba_gui::viewer::state::ViewMode;

const LINES: &str = "document.querySelectorAll('#code span.l').length";

#[test]
fn a_code_selection_copies_a_line_quote_even_from_a_crlf_file() {
    let mut f = Fixture::open_file("q.rs", b"fn a() {}\r\nlet b = 2;\r\nlet c = 3;\r\n");
    f.ready_page();
    f.until_eval(LINES, "3");
    assert_eq!(
        f.eval("document.getElementById('code').textContent.includes(String.fromCharCode(13))"),
        "false"
    );
    f.eval(
        "const l = document.querySelectorAll('#code span.l'); const r = document.createRange(); r.setStart(l[1], 0); r.setEnd(l[2], l[2].childNodes.length); getSelection().removeAllRanges(); getSelection().addRange(r); window.noriba.requestCopy(); 1",
    );
    f.until("clipboard", |f| {
        f.window
            .read_clipboard_text()
            .is_some_and(|t| t.ends_with("q.rs:2-3 \"let b = 2; let c = 3;\""))
    });
}

#[test]
fn saving_a_source_file_updates_the_lines_and_keeps_the_scroll() {
    let text = |n: usize| -> String { (0..n).map(|i| format!("let v{i} = {i};\n")).collect() };
    let mut f = Fixture::open_file("long.rs", text(400).as_bytes());
    f.ready_page();
    f.until_eval(LINES, "400");
    f.eval("window.__marker = 42; scrollTo(0, document.documentElement.scrollHeight); 1");
    let tid = f.tid;
    f.until("scroll saved", |f| {
        f.app()
            .state()
            .viewer
            .get(tid)
            .is_some_and(|s| s.scroll > 0.9)
    });
    std::fs::write(
        f.dir.path().join("doc").join("long.rs"),
        text(401).as_bytes(),
    )
    .unwrap();
    f.until_eval(LINES, "401");
    assert_eq!(f.eval("window.__marker"), "42", "the page was reloaded");
    assert_eq!(f.eval("scrollY > 0"), "true", "the scroll was lost");
}

#[test]
fn a_binary_file_shows_the_status_text_and_text_written_over_it_shows_lines() {
    let mut f = Fixture::open_file("a.bin", b"MZ\0\0");
    f.until("binary", |f| {
        f.app().test_viewer_header_status().as_deref() == Some("テキストファイルではありません")
    });
    std::fs::write(f.dir.path().join("doc").join("a.bin"), b"ok\n").unwrap();
    f.ready_page();
    f.until_eval(LINES, "1");
    f.until("ready", |f| f.app().test_viewer_header_status().is_none());
}

#[test]
fn switching_a_terminal_from_code_to_markdown_and_back_restores_each_view() {
    let mut f = Fixture::open_file("m.rs", b"fn main() {}\n");
    f.ready_page();
    f.until_eval(LINES, "1");
    let tid = f.tid;
    let md = f.dir.path().join("doc").join("a.md");
    std::fs::write(&md, "# Title\n").unwrap();
    f.app().open_viewer(tid, md);
    f.until_eval(
        "document.querySelector('#doc h1')?.textContent",
        "\"Title\"",
    );
    assert_eq!(f.eval("document.getElementById('code') === null"), "true");
    f.app()
        .dispatch(WidgetAction::ViewerSetMode(tid, ViewMode::Raw));
    f.until_eval("document.getElementById('raw').hidden", "false");

    let rs = f.dir.path().join("doc").join("m.rs");
    f.app().open_viewer(tid, rs);
    f.until_eval(LINES, "1");
    assert_eq!(f.eval("document.getElementById('raw').hidden"), "true");
}

#[test]
fn a_file_over_the_highlight_limit_has_line_numbers_but_no_colours() {
    const LINE: &str = "var a = 1;\n";
    let count = 600 * 1024 / LINE.len();
    let big = LINE.repeat(count);
    assert!(big.len() > 512 * 1024);
    let mut f = Fixture::open_file("big.js", big.as_bytes());
    f.ready_page();
    f.until_eval(LINES, &count.to_string());
    assert_eq!(
        f.eval("document.querySelectorAll('#code [class^=hljs-]').length"),
        "0"
    );
}
