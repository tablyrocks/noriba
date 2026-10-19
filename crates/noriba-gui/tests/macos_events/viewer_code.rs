//! v0.5.13: source files in the viewer, in the real WKWebView, mirroring
//! `viewer_webview_windows.rs` / `viewer_code_windows.rs`: numbered
//! highlighted lines, a block comment's colour on every line, line quotes
//! from a CRLF file, live reload keeping the scroll, a binary file and a
//! terminal switching between code and Markdown. The page is checked through
//! its DOM.

use noriba_gui::dispatch::WidgetAction;
use noriba_gui::platform::macos::test_synth::{HarnessDir, MacHarness};
use noriba_gui::state::ids::TerminalId;
use noriba_gui::viewer::state::ViewMode;

use super::viewer::{CHANGE_WAIT, ready, until_eval, until_eval_for, wait_page, wait_page_for};

const LINES: &str = "document.querySelectorAll('#code span.l').length";

/// Boot with the viewer, open `<dir>/doc/<name>` holding `bytes` in a seeded
/// terminal and wait for the page to report `ready`.
pub fn open_viewer_file(name: &str, bytes: &[u8]) -> (MacHarness, std::path::PathBuf, TerminalId) {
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
    (h, doc, tid)
}

pub fn view052_a_source_file_renders_numbered_highlighted_lines() {
    let (h, _, _) = open_viewer_file("m.rs", b"fn main() {\n    let x = 1;\n}\n");
    until_eval(&h, LINES, "3");
    assert_eq!(
        h.page_eval("document.querySelector('#code span.l').dataset.line"),
        "\"1\""
    );
    assert_eq!(
        h.page_eval("document.querySelectorAll('#code span.l')[2].dataset.line"),
        "\"3\""
    );
    assert_eq!(
        h.page_eval("document.querySelector('#code .hljs-keyword')?.textContent"),
        "\"fn\""
    );
    assert_eq!(h.page_eval("document.getElementById('raw').hidden"), "true");
    assert_eq!(
        h.page_eval("document.getElementById('code').style.getPropertyValue('--gutter')"),
        "\"1ch\""
    );
}

pub fn view052_a_block_comment_keeps_its_colour_on_every_line() {
    let (h, _, _) = open_viewer_file("c.rs", b"/* one\ntwo\nthree */\nfn x() {}\n");
    until_eval(&h, LINES, "4");
    for i in 0..3 {
        assert_eq!(
            h.page_eval(&format!(
                "document.querySelectorAll('#code span.l')[{i}].querySelector('.hljs-comment') !== null"
            )),
            "true",
            "line {}",
            i + 1
        );
    }
    assert_eq!(
        h.page_eval("document.querySelectorAll('#code span.l')[3].querySelector('.hljs-comment')"),
        "null"
    );
}

pub fn view052_a_code_selection_copies_a_line_quote() {
    let (h, _, _) = open_viewer_file("q.rs", b"fn a() {}\r\nlet b = 2;\r\nlet c = 3;\r\n");
    until_eval(&h, LINES, "3");
    assert_eq!(
        h.page_eval(
            "document.getElementById('code').textContent.includes(String.fromCharCode(13))"
        ),
        "false"
    );
    h.page_eval(
        "const l = document.querySelectorAll('#code span.l'); const r = document.createRange(); r.setStart(l[1], 0); r.setEnd(l[2], l[2].childNodes.length); getSelection().removeAllRanges(); getSelection().addRange(r); window.noriba.requestCopy(); 1",
    );
    wait_page(&h, "clipboard", |h| {
        h.main_window_services()
            .read_clipboard_text()
            .is_some_and(|t| t.ends_with("q.rs:2-3 \"let b = 2; let c = 3;\""))
    });
}

pub fn view052_saving_a_source_file_keeps_the_scroll() {
    let text = |n: usize| -> String { (0..n).map(|i| format!("let v{i} = {i};\n")).collect() };
    let (h, doc, tid) = open_viewer_file("long.rs", text(400).as_bytes());
    until_eval(&h, LINES, "400");
    h.page_eval("window.__marker = 42; scrollTo(0, document.documentElement.scrollHeight); 1");
    wait_page(&h, "scroll saved", |h| {
        h.with_app(|a| a.state().viewer.get(tid).is_some_and(|s| s.scroll > 0.9))
    });
    // 401 lines differ from the 400 of the first render, so the wait cannot
    // be satisfied by it.
    std::fs::write(&doc, text(401).as_bytes()).unwrap();
    until_eval_for(&h, LINES, "401", CHANGE_WAIT);
    assert_eq!(
        h.page_eval("window.__marker"),
        "42",
        "the page was reloaded"
    );
    assert_eq!(h.page_eval("scrollY > 0"), "true", "the scroll was lost");
}

pub fn view052_a_binary_file_shows_the_status_text() {
    let (h, doc, _) = open_viewer_file("a.bin", b"MZ\0\0");
    wait_page_for(&h, "binary status", CHANGE_WAIT, |h| {
        h.with_app(|a| a.test_viewer_header_status()).as_deref()
            == Some("テキストファイルではありません")
    });
    std::fs::write(&doc, b"ok\n").unwrap();
    until_eval_for(&h, LINES, "1", CHANGE_WAIT);
    wait_page(&h, "status cleared", |h| {
        h.with_app(|a| a.test_viewer_header_status()).is_none()
    });
}

pub fn view052_switching_from_code_to_markdown_restores_the_raw_toggle() {
    let (h, doc, tid) = open_viewer_file("m.rs", b"fn main() {}\n");
    until_eval(&h, LINES, "1");
    let md = doc.with_file_name("a.md");
    std::fs::write(&md, "# Title\n").unwrap();
    h.with_app(|a| a.open_viewer(tid, md));
    h.render();
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"Title\"",
    );
    assert_eq!(
        h.page_eval("document.getElementById('code') === null"),
        "true"
    );
    h.with_app(|a| a.dispatch(WidgetAction::ViewerSetMode(tid, ViewMode::Raw)));
    h.render();
    until_eval(&h, "document.getElementById('raw').hidden", "false");

    h.with_app(|a| a.open_viewer(tid, doc));
    h.render();
    until_eval(&h, LINES, "1");
    assert_eq!(h.page_eval("document.getElementById('raw').hidden"), "true");
}
