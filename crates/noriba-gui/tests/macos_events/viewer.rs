//! v0.5.0 plan 3: the viewer WKWebView in the real window stack. The page
//! is checked through its DOM (evaluateJavaScript), never pixels (§9.4).

use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::test_synth::{HarnessDir, MacHarness};
use noriba_gui::state::ids::TerminalId;
use objc2::ClassType;
use objc2_app_kit::NSView;
use objc2_quartz_core::CACornerMask;

/// A harness with the viewer enabled and `md` open in the active terminal
/// (`<dir>/doc/a.md`), once the page exists.
pub fn open_viewer(md: &str) -> (MacHarness, std::path::PathBuf, TerminalId) {
    let dir = HarnessDir::new();
    let doc_dir = dir.path().join("doc");
    std::fs::create_dir_all(&doc_dir).unwrap();
    let doc = doc_dir.join("a.md");
    std::fs::write(&doc, md).unwrap();
    let h = MacHarness::boot_with_viewer(dir);
    let tid = h.with_app(|a| a.test_seed_active_terminal());
    h.with_app(|a| a.open_viewer(tid, doc.clone()));
    h.render();
    h.pump_until("page created", |h| {
        h.main_window_services().test_viewer_page().is_some()
    });
    (h, doc, tid)
}

pub fn viewer_page_is_created_in_the_container_above_the_terminal() {
    let (h, _, _) = open_viewer("# Hello\n");
    let page = h.main_window_services().test_viewer_page().unwrap();
    let subviews = h.main.container.subviews();
    assert_eq!(subviews.count(), 2, "the terminal and the page");
    let terminal: &NSView = h.main.view.as_super();
    let page_view: &NSView = page.as_super();
    assert!(std::ptr::eq(&*subviews.objectAtIndex(0), terminal));
    assert!(std::ptr::eq(&*subviews.objectAtIndex(1), page_view));
    let spec = h.main_window_services().test_viewer_surface().unwrap();
    let f = h.main_window_services().test_viewer_frame().unwrap();
    assert_eq!(
        (f.origin.x, f.origin.y),
        (
            f64::from(spec.body_rect_dip.x),
            f64::from(spec.body_rect_dip.y)
        )
    );
    assert_eq!(
        (f.size.width, f.size.height),
        (
            f64::from(spec.body_rect_dip.width),
            f64::from(spec.body_rect_dip.height)
        )
    );
    assert_eq!(h.main_window_services().test_viewer_hidden(), Some(false));
    // Only the body's two bottom corners are rounded. The page renders
    // flipped inside the flipped container, so its MaxY edge is the bottom.
    let layer = page.layer().expect("a layer-backed page");
    assert!(layer.contentsAreFlipped());
    assert_eq!(layer.cornerRadius(), 8.0);
    assert!(layer.masksToBounds());
    assert_eq!(
        layer.maskedCorners(),
        CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner
    );
    // The App heard about the page.
    assert!(h.take_dispatched().contains(&PendingInput::ViewerCreated));
}

pub fn closing_the_viewer_hides_the_page_without_destroying_it() {
    let (h, _, tid) = open_viewer("# Hide\n");
    let page = h.main_window_services().test_viewer_page().unwrap();
    h.with_app(|a| a.close_viewer(tid));
    h.render();
    h.pump_until("hidden", |h| {
        h.main_window_services().test_viewer_hidden() == Some(true)
    });
    let again = h.main_window_services().test_viewer_page().unwrap();
    assert!(
        std::ptr::eq(&*page, &*again),
        "the same WKWebView is reused"
    );
    assert_eq!(
        h.main.container.subviews().count(),
        2,
        "still in the container"
    );
}

pub fn without_the_viewer_enabled_no_page_is_created() {
    let h = MacHarness::new();
    let tid = h.with_app(|a| a.test_seed_active_terminal());
    let dir = HarnessDir::new();
    let doc = dir.path().join("a.md");
    std::fs::write(&doc, "x").unwrap();
    h.with_app(|a| a.open_viewer(tid, doc));
    h.render();
    h.pump();
    assert!(h.main_window_services().test_viewer_surface().is_some());
    assert!(h.main_window_services().test_viewer_page().is_none());
    assert_eq!(h.main.container.subviews().count(), 1);
}

pub fn a_turn_queued_before_shutdown_does_not_recreate_the_page() {
    let dir = HarnessDir::new();
    let doc = dir.path().join("a.md");
    std::fs::write(&doc, "# Queued\n").unwrap();
    let h = MacHarness::boot_with_viewer(dir);
    let tid = h.with_app(|a| a.test_seed_active_terminal());
    h.with_app(|a| a.open_viewer(tid, doc));
    // Declares a visible surface and queues an `apply_viewer` turn, which
    // has not run yet.
    h.render();
    assert!(h.main_window_services().test_viewer_surface().is_some());
    h.shutdown_viewer();
    h.pump();
    h.pump();
    assert!(h.main_window_services().test_viewer_page().is_none());
    assert_eq!(h.main.container.subviews().count(), 1, "only the terminal");
    assert!(!h.take_dispatched().contains(&PendingInput::ViewerCreated));
}

/// How long a page may take to load (the first WKWebView of the process
/// loads WebKit's frameworks).
const PAGE_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// Pump until `f` holds; panics with `what` after `PAGE_WAIT`.
fn wait_page(h: &MacHarness, what: &str, mut f: impl FnMut(&MacHarness) -> bool) {
    let deadline = std::time::Instant::now() + PAGE_WAIT;
    while !f(h) {
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        h.pump();
    }
}

/// Evaluate `js` until its JSON result is `want`.
fn until_eval(h: &MacHarness, js: &str, want: &str) {
    let deadline = std::time::Instant::now() + PAGE_WAIT;
    loop {
        let got = h.page_eval(js);
        if got == want {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{js} never became {want} (last: {got})"
        );
    }
}

/// Wait until the page reported `ready`.
fn ready(h: &MacHarness) {
    wait_page(h, "page ready", |h| {
        h.main_window_services().test_viewer_page_ready()
    });
}

/// A 1x1 PNG (the same bytes as the Windows test).
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49, 0x44, 0x41, 0x54,
    0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

pub fn view024_markdown_reaches_the_page_dom_with_sourcepos() {
    let (h, _, _) = open_viewer("# Title\r\n\r\nline two\r\n");
    ready(&h);
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"Title\"",
    );
    assert_eq!(
        h.page_eval("document.querySelector('#doc p').dataset.sourcepos"),
        "\"3:1-3:8\""
    );
    assert_eq!(
        h.page_eval("location.href"),
        "\"noriba-viewer://app/index.html\""
    );
}

pub fn view024_a_saved_change_updates_the_page_without_reloading_it() {
    let (h, doc, _) = open_viewer("# One\n");
    ready(&h);
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"One\"",
    );
    h.page_eval("window.__marker = 42");
    std::fs::write(&doc, "# Two\n").unwrap();
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"Two\"",
    );
    assert_eq!(
        h.page_eval("window.__marker"),
        "42",
        "the page was reloaded"
    );
}

pub fn view024_images_load_from_the_document_folder_and_escapes_do_not() {
    let (h, doc, _) = open_viewer("x\n");
    let dir = doc.parent().unwrap();
    std::fs::create_dir_all(dir.join("img")).unwrap();
    std::fs::write(dir.join("img").join("a.png"), PNG).unwrap();
    std::fs::write(dir.parent().unwrap().join("secret.png"), PNG).unwrap();
    std::fs::write(&doc, "![in](img/a.png)\n\n![out](../secret.png)\n").unwrap();
    ready(&h);
    until_eval(
        &h,
        "[...document.images].every(i => i.complete) && document.images.length",
        "2",
    );
    assert_eq!(h.page_eval("document.images[0].naturalWidth"), "1");
    assert_eq!(h.page_eval("document.images[1].naturalWidth"), "0");
}

pub fn view024_the_page_cannot_navigate_away_from_the_shell() {
    let (h, _, _) = open_viewer("# Stay\n");
    ready(&h);
    h.page_eval("location.href = 'https://example.com/'; 1");
    for _ in 0..50 {
        h.pump();
    }
    assert_eq!(
        h.page_eval("location.href"),
        "\"noriba-viewer://app/index.html\""
    );
    assert!(
        h.main_window_services().test_viewer_page_ready(),
        "the shell was not unloaded"
    );
}

/// An in-page anchor is a same-document navigation: the shell stays
/// loaded and later saves still reach it.
pub fn view024_an_anchor_link_keeps_the_page_fed() {
    let (h, doc, _) = open_viewer("[down](#end)\n\n# One\n");
    ready(&h);
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"One\"",
    );
    h.page_eval("document.querySelector('a').click(); 1");
    until_eval(&h, "location.hash", "\"#end\"");
    for _ in 0..10 {
        h.pump();
    }
    assert!(h.main_window_services().test_viewer_page_ready());
    std::fs::write(&doc, "[down](#end)\n\n# Two\n").unwrap();
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"Two\"",
    );
}

pub fn view026_a_page_copy_reaches_the_clipboard_as_a_quote() {
    let (h, _, _) = open_viewer("# Title\n\nquoted text\n");
    ready(&h);
    until_eval(
        &h,
        "document.querySelector('#doc p')?.textContent",
        "\"quoted text\"",
    );
    h.page_eval(
        "const r = document.createRange(); r.selectNodeContents(document.querySelector('#doc p'));\
         getSelection().removeAllRanges(); getSelection().addRange(r); window.noriba.requestCopy(); 1",
    );
    wait_page(&h, "clipboard", |h| {
        h.main_window_services()
            .read_clipboard_text()
            .is_some_and(|t| t.ends_with("a.md:3 \"quoted text\""))
    });
}

pub fn view026_a_link_opens_through_the_side_effect_and_a_scroll_is_remembered() {
    let long: String = (0..400).map(|i| format!("line {i}\n\n")).collect();
    let (h, _, tid) = open_viewer(&format!("[out](https://example.com/)\n\n{long}"));
    ready(&h);
    until_eval(&h, "document.querySelectorAll('#doc p').length", "401");
    h.page_eval("document.querySelector('a').click(); 1");
    wait_page(&h, "url opened", |h| {
        h.main_window_services()
            .test_opened_urls()
            .contains(&"https://example.com/".to_string())
    });
    assert_eq!(
        h.page_eval("location.href"),
        "\"noriba-viewer://app/index.html\"",
        "the link did not navigate the page"
    );
    h.page_eval("scrollTo(0, document.documentElement.scrollHeight); 1");
    wait_page(&h, "scroll saved", |h| {
        h.with_app(|a| a.test_viewer_scroll(tid))
            .is_some_and(|r| r > 0.9)
    });
}

/// Review Focus 3: a scheme task WebKit stopped while its image is read on
/// a background queue is never answered (answering raises an exception).
/// The reads are slowed down so every reload stops one in flight.
pub fn view024_reloading_while_an_image_is_loading_does_not_crash() {
    let big = vec![0u8; 8 * 1024 * 1024];
    let (h, doc, _) = open_viewer("x\n");
    let services = h.main_window_services();
    let dropped_before = services.test_viewer_dropped_asset_answers();
    services.test_set_doc_asset_delay(std::time::Duration::from_millis(300));
    std::fs::write(doc.parent().unwrap().join("big.png"), &big).unwrap();
    std::fs::write(&doc, "![big](big.png)\n").unwrap();
    ready(&h);
    until_eval(&h, "document.images.length", "1");
    for _ in 0..5 {
        h.page_eval("location.reload(); 1");
        h.pump();
    }
    ready(&h);
    // The reloaded shell got the document again.
    until_eval(&h, "document.images.length", "1");
    // A read that finished after its task was stopped came back and was
    // dropped, not answered.
    wait_page(&h, "a stopped task's read came back", |_| {
        services.test_viewer_dropped_asset_answers() > dropped_before
    });
    services.test_set_doc_asset_delay(std::time::Duration::ZERO);
    assert_eq!(h.page_eval("1 + 1"), "2", "still alive");
}
