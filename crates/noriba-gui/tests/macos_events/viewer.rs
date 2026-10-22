//! v0.5.0 plan 3: the viewer WKWebView in the real window stack. The page
//! is checked through its DOM (evaluateJavaScript), never pixels (§9.4).

use crate::keys::display_order;
use noriba_gui::app::KeyRouted;
use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::os_state;
use noriba_gui::platform::macos::test_synth::events::{self, kc};
use noriba_gui::platform::macos::test_synth::{HarnessDir, MacHarness};
use noriba_gui::state::ids::TerminalId;
use objc2::ClassType;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEventModifierFlags as F, NSEventType as T, NSView};
use objc2_foundation::{NSObjectProtocol, NSPoint};
use objc2_quartz_core::CACornerMask;

/// Boot with the viewer enabled, run `before_open` (e.g. inject a failure),
/// open `md` (`<dir>/doc/a.md`) in a seeded active terminal and render
/// once, without waiting for the page.
pub fn open_viewer_without_waiting(
    md: &str,
    before_open: impl FnOnce(&MacHarness),
) -> (MacHarness, std::path::PathBuf, TerminalId) {
    let dir = HarnessDir::new();
    let doc_dir = dir.path().join("doc");
    std::fs::create_dir_all(&doc_dir).unwrap();
    let doc = doc_dir.join("a.md");
    std::fs::write(&doc, md).unwrap();
    let h = MacHarness::boot_with_viewer(dir);
    before_open(&h);
    let tid = h.with_app(|a| a.test_seed_active_terminal());
    h.with_app(|a| a.open_viewer(tid, doc.clone()));
    h.render();
    (h, doc, tid)
}

/// A harness with the viewer enabled and `md` open in the active terminal
/// (`<dir>/doc/a.md`), once the page exists.
pub fn open_viewer(md: &str) -> (MacHarness, std::path::PathBuf, TerminalId) {
    let (h, doc, tid) = open_viewer_without_waiting(md, |_| {});
    h.pump_until("page created", |h| {
        h.main_window_services().test_viewer_page().is_some()
    });
    (h, doc, tid)
}

pub fn viewer_page_is_created_in_the_container_above_the_terminal() {
    let (h, _, _) = open_viewer("# Hello\n");
    let page = h.main_window_services().test_viewer_page().unwrap();
    let subviews = h.main.container.subviews();
    assert_eq!(subviews.count(), 3, "the terminal, the page, the overlay");
    let terminal: &NSView = h.main.view.as_super();
    let page_view: &NSView = page.as_super();
    assert!(std::ptr::eq(&*subviews.objectAtIndex(0), terminal));
    assert!(std::ptr::eq(&*subviews.objectAtIndex(1), page_view));
    assert!(
        subviews
            .objectAtIndex(2)
            .isKindOfClass(noriba_gui::platform::macos::viewer::OverlayView::class()),
        "the toast overlay on top"
    );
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
    // A Force click / three-finger tap on a link must not open WebKit's
    // link-preview popover: it would load the URL outside the navigation
    // delegate and the shell CSP (spec §7.1 / §7.3).
    // SAFETY: main thread; a plain BOOL getter.
    assert!(
        !unsafe { page.allowsLinkPreview() },
        "link preview is disabled"
    );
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
        3,
        "still in the container, under the overlay"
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

/// How long a test waits for a saved change to reach the page. notify
/// 8.2.0's FSEvents watcher sends fseventsd a device-wide
/// `FSEventsPurgeEventsForDeviceUpToEventId` on every stop; in a full run the
/// earlier harnesses' teardowns queue them up and hold the next watcher's
/// events back past 15 s (roadmap §5.3).
pub(crate) const CHANGE_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// Pump until `f` holds; panics with `what` after `PAGE_WAIT`.
pub(crate) fn wait_page(h: &MacHarness, what: &str, f: impl FnMut(&MacHarness) -> bool) {
    wait_page_for(h, what, PAGE_WAIT, f);
}

/// Pump until `f` holds; panics with `what` after `limit`.
pub(crate) fn wait_page_for(
    h: &MacHarness,
    what: &str,
    limit: std::time::Duration,
    mut f: impl FnMut(&MacHarness) -> bool,
) {
    let deadline = std::time::Instant::now() + limit;
    while !f(h) {
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        h.pump();
    }
}

/// Evaluate `js` until its JSON result is `want`.
pub(crate) fn until_eval(h: &MacHarness, js: &str, want: &str) {
    until_eval_for(h, js, want, PAGE_WAIT);
}

/// Evaluate `js` until its JSON result is `want`; panics after `limit`.
pub(crate) fn until_eval_for(h: &MacHarness, js: &str, want: &str, limit: std::time::Duration) {
    let deadline = std::time::Instant::now() + limit;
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
pub(crate) fn ready(h: &MacHarness) {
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
    until_eval_for(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"Two\"",
        CHANGE_WAIT,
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
    // WebKit normalises `../` away before the scheme sees it, so the
    // folder / symlink check of the scheme is reached through an in-folder
    // link pointing outside the document's folder.
    std::os::unix::fs::symlink("../../secret.png", dir.join("img").join("link.png")).unwrap();
    std::fs::write(
        &doc,
        "![in](img/a.png)\n\n![out](../secret.png)\n\n![link](img/link.png)\n",
    )
    .unwrap();
    ready(&h);
    until_eval(
        &h,
        "[...document.images].every(i => i.complete) && document.images.length",
        "3",
    );
    assert_eq!(h.page_eval("document.images[0].naturalWidth"), "1");
    assert_eq!(h.page_eval("document.images[1].naturalWidth"), "0");
    assert_eq!(
        h.page_eval("document.images[2].naturalWidth"),
        "0",
        "a link out of the folder is refused"
    );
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

/// A heading link scrolls the page itself (#29: no `location.hash`, no
/// navigation): the shell stays loaded and later saves still reach it.
pub fn view024_an_anchor_link_keeps_the_page_fed() {
    // Enough paragraphs before the heading for the page to scroll to it.
    let paras: String = (1..=40).map(|i| format!("para {i}\n\n")).collect();
    let (h, doc, _) = open_viewer(&format!("[down](#one)\n\n{paras}# One\n"));
    ready(&h);
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"One\"",
    );
    h.page_eval("document.querySelector('a').click(); 1");
    until_eval(&h, "scrollY > 0", "true");
    assert_eq!(h.page_eval("location.hash"), "\"\"");
    for _ in 0..10 {
        h.pump();
    }
    assert!(h.main_window_services().test_viewer_page_ready());
    std::fs::write(&doc, format!("[down](#one)\n\n{paras}# Two\n")).unwrap();
    until_eval_for(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"Two\"",
        CHANGE_WAIT,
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

/// VIEW-035 (macOS; `viewer.js` is shared with Windows): a pushed
/// document restores its scroll inside `setDocument` itself, so a scroll
/// that lands right after the push is kept. The harness page is hidden
/// (off-screen window), where WebKit runs no animation frames, so the
/// frame-based undo the Windows test watches for cannot run here; this
/// checks the restore is synchronous (the old frame-deferred restore left
/// `scrollY` at 0 here) and that a later timer turn does not undo a scroll.
pub fn view035_a_scroll_right_after_a_document_arrives_is_kept() {
    let long: String = (0..400).map(|i| format!("line {i}\n\n")).collect();
    let (h, _, _) = open_viewer(&long);
    ready(&h);
    until_eval(&h, "document.querySelectorAll('#doc p').length", "400");
    assert_eq!(h.page_eval("scrollY"), "0");
    assert_eq!(
        h.page_eval(
            "window.noriba.setDocument({ html: document.querySelector('#doc').innerHTML, \
             raw: '', mode: 'preview', scroll: 1 }); scrollY > 0",
        ),
        "true",
        "the scroll was not restored inside setDocument"
    );
    h.page_eval(
        "window.noriba.setDocument({ html: document.querySelector('#doc').innerHTML, \
         raw: '', mode: 'preview', scroll: 0 }); \
         scrollTo(0, document.documentElement.scrollHeight); \
         window.__later = 0; setTimeout(() => window.__later = 1, 50); 1",
    );
    until_eval(&h, "window.__later", "1");
    assert_eq!(h.page_eval("scrollY > 0"), "true", "the scroll was undone");
}

/// Resets the viewer scheme's process-wide read delay when dropped.
struct ResetAssetDelay(noriba_gui::platform::macos::window::Window);

impl Drop for ResetAssetDelay {
    fn drop(&mut self) {
        self.0.test_set_doc_asset_delay(std::time::Duration::ZERO);
    }
}

/// Review Focus 3: a scheme task WebKit stopped while its image is read on
/// a background queue is never answered (answering raises an exception).
/// The reads are slowed down so a reload stops one in flight; the page is
/// reloaded until a stopped read has come back (not a fixed count, which
/// could miss every in-flight read on a loaded machine).
pub fn view024_reloading_while_an_image_is_loading_does_not_crash() {
    let big = vec![0u8; 8 * 1024 * 1024];
    let (h, doc, _) = open_viewer("x\n");
    let services = h.main_window_services();
    let dropped_before = services.test_viewer_dropped_asset_answers();
    services.test_set_doc_asset_delay(std::time::Duration::from_millis(300));
    // The delay is process-wide: reset it even if this test panics.
    let _reset = ResetAssetDelay(services.clone());
    std::fs::write(doc.parent().unwrap().join("big.png"), &big).unwrap();
    std::fs::write(&doc, "![big](big.png)\n").unwrap();
    ready(&h);
    until_eval(&h, "document.images.length", "1");
    // Gone once a reload replaced the document.
    h.page_eval("window.__marker = 1");
    // A read that finished after its task was stopped comes back and is
    // dropped, not answered.
    let dropped = || services.test_viewer_dropped_asset_answers() > dropped_before;
    let deadline = std::time::Instant::now() + PAGE_WAIT;
    let mut reloads = 0;
    while !dropped() {
        assert!(
            std::time::Instant::now() < deadline,
            "no stopped task's read came back after {reloads} reloads"
        );
        h.page_eval("location.reload(); 1");
        reloads += 1;
        // Give the slowed read (300 ms) time to come back before the next
        // reload.
        let settle = std::time::Instant::now() + std::time::Duration::from_millis(400);
        while std::time::Instant::now() < settle && !dropped() {
            h.pump();
        }
    }
    until_eval(&h, "window.__marker === undefined", "true");
    ready(&h);
    // The reloaded shell got the document again.
    until_eval(&h, "document.images.length", "1");
    assert_eq!(h.page_eval("1 + 1"), "2", "still alive");
}

/// `open_viewer`, but the active terminal is a `FakePty` session (a
/// selection needs a grid), laid out by one frame before the viewer opens.
fn open_viewer_with_session(md: &str) -> (MacHarness, TerminalId) {
    let dir = HarnessDir::new();
    let doc = dir.path().join("a.md");
    std::fs::write(&doc, md).unwrap();
    let h = MacHarness::boot_with_viewer(dir);
    let (tid, _fake) = h.seed_fake_session();
    h.with_app(|a| a.open_viewer(tid, doc));
    h.render();
    h.pump_until("page created", |h| {
        h.main_window_services().test_viewer_page().is_some()
    });
    ready(&h);
    h.render();
    (h, tid)
}

/// Make the viewer page the main window's first responder.
fn focus_page(h: &MacHarness) {
    let page = h.main_window_services().test_viewer_page().unwrap();
    assert!(h.main.window.makeFirstResponder(Some(page.as_super())));
    assert!(h.main.container.page_has_focus(), "the page has focus");
}

/// Give WebKit time to re-send a key equivalent the page did not use
/// (spike M2 (e)): it does so after the web process answered.
fn settle_webkit(h: &MacHarness) {
    for _ in 0..25 {
        h.pump();
    }
}

/// A Command chord through AppKit's key-equivalent search: the window's
/// (content view first), then the main menu's.
fn send_chord(h: &MacHarness, chars: &str, code: u16) {
    let ev = events::key_down(h.window_number(), F::Command, chars, chars, code);
    if !h.main.window.performKeyEquivalent(&ev) {
        h.main.app.mainMenu().unwrap().performKeyEquivalent(&ev);
    }
}

/// A point inside the page body, `(dx, dy)` from its top-left corner, in
/// window coordinates (what `locationInWindow` carries).
fn page_point(h: &MacHarness, dx: f64, dy: f64) -> NSPoint {
    let spec = h.main_window_services().test_viewer_surface().unwrap();
    let p = NSPoint::new(
        f64::from(spec.body_rect_dip.x) + dx,
        f64::from(spec.body_rect_dip.y) + dy,
    );
    let container: &NSView = h.main.container.as_super();
    container.convertPoint_toView(p, None)
}

/// MEV-028 / Review Focus 1: a noriba chord pressed while the page has
/// focus is decided once, by the router, and runs once (WebKit never gets
/// it, so it is never re-sent).
pub fn mev028_a_noriba_chord_in_the_page_runs_once() {
    let (h, _, _) = open_viewer("# K\n");
    ready(&h);
    focus_page(&h);
    let before = h.with_app(|a| a.test_fake_spawns().len());
    h.take_key_routed();
    send_chord(&h, "t", kc::T);
    settle_webkit(&h);
    assert_eq!(
        h.take_key_routed(),
        vec![KeyRouted::Consumed],
        "one router decision"
    );
    assert_eq!(
        h.with_app(|a| a.test_fake_spawns().len()),
        before + 1,
        "exactly one new terminal"
    );
}

/// MEV-028: the page's edit chords are not taken by noriba while it has
/// focus: the decision is a pure check (so a WebKit re-send gets the same
/// answer) and Cmd+A through the window's key-equivalent search reaches no
/// router; `selectAll:` (Edit > Select All's action) selects the document
/// text. With the terminal focused the router is asked as before.
pub fn mev028_page_edit_chords_are_left_to_the_page() {
    let (h, _, _) = open_viewer("# K\n\nsome text\n");
    ready(&h);
    until_eval(
        &h,
        "document.querySelector('#doc p')?.textContent",
        "\"some text\"",
    );
    focus_page(&h);
    let a = events::key_down(h.window_number(), F::Command, "a", "a", kc::A);
    for (chars, code) in [
        ("a", kc::A),
        ("c", kc::C),
        ("v", kc::V),
        ("x", kc::X),
        ("z", kc::Z),
    ] {
        let ev = events::key_down(h.window_number(), F::Command, chars, chars, code);
        assert!(
            !h.main.container.test_would_ask_router(&ev),
            "Cmd+{chars} is the page's"
        );
    }
    let t = events::key_down(h.window_number(), F::Command, "t", "t", kc::T);
    assert!(
        h.main.container.test_would_ask_router(&t),
        "Cmd+T is noriba's"
    );
    h.take_key_routed();
    send_chord(&h, "a", kc::A);
    settle_webkit(&h);
    assert!(h.take_key_routed().is_empty(), "the router was not asked");
    // Edit > Select All sends `selectAll:` with a nil target, i.e. to the
    // key window's first responder. No harness window is ever key (v0.4.18
    // spike), so the action is sent to the first responder directly: the
    // focused page implements it and selects the whole document.
    let responder = h.main.window.firstResponder().expect("first responder");
    assert!(responder.respondsToSelector(objc2::sel!(selectAll:)));
    // SAFETY: `selectAll:` takes one optional sender; the page implements it.
    let _: () = unsafe { objc2::msg_send![&*responder, selectAll: Option::<&AnyObject>::None] };
    // The heading and the paragraph: the whole document's text.
    until_eval(
        &h,
        "(() => { const t = getSelection().toString(); \
           return t.includes('K') && t.includes('some text'); })()",
        "true",
    );
    // The terminal has focus again: Cmd+A is noriba's to decide.
    assert!(
        h.main
            .window
            .makeFirstResponder(Some(h.main.view.as_super()))
    );
    assert!(!h.main.container.page_has_focus());
    assert!(h.main.container.test_would_ask_router(&a));
}

/// Ruling P3 (the page-focused MEV-021): with the page focused and a New
/// Project sheet attached, Cmd+V offered to the sheet is consumed there,
/// decided once by the router and pasted once into the field; the page
/// never sees it.
pub fn mev021_cmd_v_in_a_sheet_over_a_focused_page_pastes_once() {
    let (h, _, _) = open_viewer("# K\n");
    ready(&h);
    h.page_eval(
        "window.__keys = 0; window.__pastes = 0;\
         addEventListener('keydown', () => window.__keys++, true);\
         addEventListener('paste', () => window.__pastes++, true); 1",
    );
    focus_page(&h);
    h.with_app(|a| assert!(a.window().write_clipboard_text("pasted")));
    let n = events::key_down(h.window_number(), F::Command, "n", "n", kc::N);
    assert!(h.main.window.performKeyEquivalent(&n), "Cmd+N consumed");
    h.wait_for_sheets(1);
    h.take_key_routed();
    let sheet = h.sheet(0).expect("sheet");
    let ev = events::key_down(sheet.windowNumber(), F::Command, "v", "v", kc::V);
    assert!(
        sheet.performKeyEquivalent(&ev),
        "the sheet's view routed Cmd+V"
    );
    settle_webkit(&h);
    assert_eq!(h.take_key_routed().len(), 1, "one router decision");
    let field = h.with_app(|app| {
        app.modal_stack()
            .last()
            .and_then(|m| m.text_field())
            .map(|t| t.text.clone())
            .unwrap_or_default()
    });
    assert_eq!(field, "pasted", "pasted exactly once");
    assert_eq!(h.page_eval("[window.__keys, window.__pastes]"), "[0,0]");
}

/// MEV-029 / Review Focus 4: hovering the page sends one MouseLeave to the
/// terminal side and nothing more; back over the terminal the moves flow
/// again, and re-entering the page leaves once more.
pub fn mev029_moving_over_the_page_sends_one_leave() {
    let (h, _, _) = open_viewer("# M\n");
    ready(&h);
    h.render();
    let win = h.window_number();
    let moved = |p: NSPoint| {
        h.main
            .view
            .mouseMoved(&events::mouse(T::MouseMoved, win, p, F::empty(), 0));
    };
    h.take_dispatched();
    for dx in 0..3 {
        moved(page_point(&h, 20.0 + f64::from(dx), 20.0));
    }
    assert_eq!(h.take_dispatched(), vec![PendingInput::MouseLeave]);
    // Left of the page: the terminal side.
    moved(page_point(&h, -40.0, 20.0));
    let back = h.take_dispatched();
    assert!(
        matches!(back.as_slice(), [PendingInput::MouseMove { .. }]),
        "{back:?}"
    );
    moved(page_point(&h, 30.0, 30.0));
    moved(page_point(&h, 31.0, 30.0));
    assert_eq!(h.take_dispatched(), vec![PendingInput::MouseLeave]);
}

/// MEV-029 / Review Focus 4: a terminal selection started on a cell keeps
/// going while the drag crosses the page body (AppKit sends the drag to
/// the view that took the press).
pub fn mev029_a_terminal_selection_continues_over_the_page() {
    let (h, _) = open_viewer_with_session("# S\n");
    let win = h.window_number();
    let start = h.cell_point(1, 1);
    h.main
        .view
        .mouseDown(&events::mouse(T::LeftMouseDown, win, start, F::empty(), 1));
    os_state::update_overrides_for_test(|o| o.pressed_mouse_buttons = Some(0b1));
    let over = page_point(&h, 40.0, 40.0);
    h.main.view.mouseDragged(&events::mouse(
        T::LeftMouseDragged,
        win,
        over,
        F::empty(),
        1,
    ));
    os_state::update_overrides_for_test(|o| o.pressed_mouse_buttons = Some(0));
    h.main
        .view
        .mouseUp(&events::mouse(T::LeftMouseUp, win, over, F::empty(), 1));
    h.pump();
    assert!(
        h.with_app(|a| a
            .active_session()
            .is_some_and(|s| s.terminal().selection().is_some())),
        "the drag over the page made a selection"
    );
}

/// MEV-030: the page's real focus reaches the App both ways
/// (`becomeFirstResponder` / `resignFirstResponder` on `NoribaPageView`).
pub fn mev030_page_focus_follows_the_first_responder_both_ways() {
    let (h, _, _) = open_viewer("# F\n");
    ready(&h);
    focus_page(&h);
    h.pump_until("app sees page focus", |h| {
        h.with_app(|a| a.viewer_focused())
    });
    assert!(
        h.main
            .window
            .makeFirstResponder(Some(h.main.view.as_super()))
    );
    h.pump_until("app sees terminal focus", |h| {
        !h.with_app(|a| a.viewer_focused())
    });
}

/// MEV-030: the declared focus moves the real first responder, both ways.
pub fn mev030_declared_focus_moves_the_first_responder() {
    let (h, _, _) = open_viewer("# F\n");
    ready(&h);
    h.with_app(|a| a.set_viewer_focused(true));
    h.render();
    h.pump_until("page is first responder", |h| {
        h.main.container.page_has_focus()
    });
    assert!(h.with_app(|a| a.viewer_focused()));
    h.with_app(|a| a.set_viewer_focused(false));
    h.render();
    h.pump_until("terminal is first responder", |h| {
        is_terminal_first_responder(h)
    });
    assert!(!h.with_app(|a| a.viewer_focused()));
}

/// MEV-030: hiding the page while it has focus hands focus to the terminal
/// (not to whatever AppKit picks as the next key view), and a hidden page
/// is never focused.
pub fn mev030_hiding_the_focused_page_hands_focus_to_the_terminal() {
    let (h, _, tid) = open_viewer("# F\n");
    ready(&h);
    focus_page(&h);
    h.pump_until("app sees page focus", |h| {
        h.with_app(|a| a.viewer_focused())
    });
    h.with_app(|a| a.close_viewer(tid));
    h.render();
    h.pump_until("hidden", |h| {
        h.main_window_services().test_viewer_hidden() == Some(true)
    });
    assert!(is_terminal_first_responder(&h), "the terminal has focus");
    assert!(!h.with_app(|a| a.viewer_focused()));
    // A focus declared while the page is hidden is not applied.
    h.with_app(|a| a.set_viewer_focused(true));
    h.render();
    for _ in 0..10 {
        h.pump();
    }
    assert!(
        !h.main.container.page_has_focus(),
        "a hidden page never gets focus"
    );
}

fn is_terminal_first_responder(h: &MacHarness) -> bool {
    let terminal: &AnyObject = h.main.view.as_ref();
    h.main
        .window
        .firstResponder()
        .is_some_and(|r| std::ptr::eq::<AnyObject>(r.as_ref(), terminal))
}

/// MEV-031: the project cycle commits on the Cmd release even when the
/// page has focus (flagsChanged then reaches only the WKWebView; the local
/// monitor hands it to the terminal view).
pub fn mev031_cmd_release_in_the_page_commits_the_project_cycle() {
    let (h, _, _) = open_viewer("# C\n");
    ready(&h);
    h.with_app(|app| app.test_state_mut().add_project("second".into()));
    h.render();
    let first = h.with_app(|app| app.test_state_mut().active_project);
    let order = h.with_app(display_order);
    focus_page(&h);
    let win = h.window_number();
    // Delivered as AppKit delivers it; the local monitor sees it first.
    h.main
        .app
        .sendEvent(&events::flags_changed(win, F::Command, kc::COMMAND));
    let down = events::key_down(win, F::Command, "\u{F701}", "\u{F701}", kc::DOWN);
    assert!(h.main.window.performKeyEquivalent(&down));
    let (active, front) =
        h.with_app(|app| (app.test_state_mut().active_project, app.project_mru()[0]));
    assert_ne!(active, first, "the cycle activates the next project");
    assert_eq!(Some(front), first, "not committed while Cmd is held");
    h.take_dispatched();
    h.main
        .app
        .sendEvent(&events::flags_changed(win, F::empty(), kc::COMMAND));
    h.pump();
    let key_ups = h
        .take_dispatched()
        .iter()
        .filter(|i| matches!(i, PendingInput::KeyUp(_)))
        .count();
    assert_eq!(key_ups, 1, "one release");
    let (active, front) =
        h.with_app(|app| (app.test_state_mut().active_project, app.project_mru()[0]));
    assert_eq!(
        Some(front),
        active,
        "releasing Cmd committed the MRU reorder"
    );
    assert_eq!(
        h.with_app(display_order),
        order,
        "releasing Cmd leaves the display order alone"
    );
}

/// MEV-032 (spec §4.7): with the page up, toasts are drawn on a transparent
/// overlay above it; the overlay takes only the toast cards (the page body
/// still hits the page) and a click on a card reaches the router.
pub fn mev032_toasts_draw_on_the_overlay_above_the_page_and_take_clicks() {
    use noriba_gui::platform::macos::viewer::OverlayView;
    use noriba_gui::widget_id::{ToastKind, WidgetId};
    let (h, _, tid) = open_viewer("# T\n");
    ready(&h);
    h.render();
    h.pump_until("overlay", |h| {
        h.with_app(|a| a.test_overlay_present_count())
            .is_some_and(|n| n > 0)
    });
    h.with_app(|a| a.test_push_completion_toast(tid));
    h.render();
    let subviews = h.main.container.subviews();
    assert_eq!(subviews.count(), 3, "terminal, page, overlay");
    let top = subviews.lastObject().unwrap();
    assert!(
        top.isKindOfClass(OverlayView::class()),
        "overlay is topmost"
    );
    let layer = top.layer().expect("the overlay has a layer");
    assert!(!layer.isOpaque(), "the overlay layer is transparent");
    // hitTest: the toast card hits the overlay, the page body hits the page.
    let card = h
        .with_app(|a| a.test_widget_rect(&WidgetId::ToastCard(tid, ToastKind::Completion)))
        .expect("the toast card in the last frame");
    // The centre: the router hit-tests the card's rounded rect.
    let in_card = h.dip_to_container_point(card.x + card.width / 2.0, card.y + card.height / 2.0);
    let hit = h.container_hit_test(in_card).expect("a view at the card");
    assert!(
        hit.isKindOfClass(OverlayView::class()),
        "the card hits the overlay"
    );
    let spec = h.main_window_services().test_viewer_surface().unwrap();
    let in_body =
        h.dip_to_container_point(spec.body_rect_dip.x + 10.0, spec.body_rect_dip.y + 10.0);
    let hit = h.container_hit_test(in_body).expect("a view in the body");
    assert!(
        !hit.isKindOfClass(OverlayView::class()),
        "the page body is not taken by the overlay"
    );
    // What the overlay presented: the card is drawn, the rest is clear, and
    // every pixel is premultiplied (no colour brighter than its alpha, which
    // Core Animation would composite as a fringe).
    let (px, w, _) = h
        .with_app(|a| a.test_read_overlay_bgra())
        .expect("an overlay frame");
    let scale = h.main.window.backingScaleFactor();
    let alpha_at = |x: f64, y: f64| {
        let i = ((y * scale) as usize * w as usize + (x * scale) as usize) * 4;
        px[i + 3]
    };
    assert_eq!(alpha_at(in_card.x, in_card.y), 255, "the card is opaque");
    assert_eq!(alpha_at(in_body.x, in_body.y), 0, "the page shows through");
    assert!(
        px.as_chunks::<4>()
            .0
            .iter()
            .all(|[b, g, r, a]| b <= a && g <= a && r <= a),
        "premultiplied alpha"
    );
    let services = h.main_window_services();
    assert!(
        services.viewer_body_contains((in_card.x, in_card.y)),
        "precondition: the toast lies over the page"
    );
    let container: &NSView = h.main.container.as_super();
    let at = container.convertPoint_toView(in_card, None);
    let win = h.window_number();
    // A scroll over the card goes to the overlay and on to the terminal
    // view's handler (a Wheel at the card).
    h.take_dispatched();
    h.main
        .window
        .sendEvent(&events::scroll(-3, at, h.primary_screen_height()));
    assert!(
        h.take_dispatched()
            .iter()
            .any(|i| matches!(i, PendingInput::Wheel { .. })),
        "the overlay hands the scroll to the terminal view"
    );
    // Hover over a card above the page stays with the terminal side (the
    // toast's hover), not a leave for the page.
    h.main
        .view
        .mouseMoved(&events::mouse(T::MouseMoved, win, at, F::empty(), 0));
    let moved = h.take_dispatched();
    assert!(
        moved
            .iter()
            .any(|i| matches!(i, PendingInput::MouseMove { .. })),
        "a move over the card is a move: {moved:?}"
    );
    assert!(!moved.contains(&PendingInput::MouseLeave));
    // A click on the card reaches the router (it activates the terminal and
    // drops the toast).
    h.click_at_container_point(in_card);
    h.pump();
    assert!(h.with_app(|a| a.state().completion_toasts.is_empty()));
    // Without toasts the overlay takes nothing.
    h.render();
    let hit = h
        .container_hit_test(in_card)
        .expect("a view at the old card");
    assert!(
        !hit.isKindOfClass(OverlayView::class()),
        "no toast, no overlay hit"
    );
}

/// What the body shows when the WKWebView cannot be created (merged plan M4).
const UNAVAILABLE: &str = "Viewer unavailable (could not create the WebView)";
/// What the body shows once a terminated page is given up on (spec §7.4).
const CRASHED: &str = "Could not display";

fn platform_error(h: &MacHarness) -> Option<String> {
    h.with_app(|a| a.test_viewer_platform_error())
}

/// VIEW-032 (macOS): a WKWebView that cannot be created is reported in the
/// body, nothing is added to the container, and it is never retried.
pub fn view032_a_failed_page_is_reported_in_the_body() {
    let (h, _, _) = open_viewer_without_waiting("# Fail\n", |h| {
        h.main_window_services().test_fail_next_viewer();
    });
    h.pump_until("reported", |h| {
        platform_error(h).as_deref() == Some(UNAVAILABLE)
    });
    assert!(h.main_window_services().test_viewer_page().is_none());
    assert_eq!(h.main.container.subviews().count(), 1, "only the terminal");
    assert!(
        h.take_dispatched()
            .contains(&PendingInput::ViewerUnavailable(UNAVAILABLE.into()))
    );
    // Not retried on later declarations.
    h.with_app(|a| a.set_viewer_focused(true));
    h.render();
    for _ in 0..10 {
        h.pump();
    }
    assert!(h.main_window_services().test_viewer_page().is_none());
    assert!(!h.take_dispatched().contains(&PendingInput::ViewerCreated));
}

/// VIEW-032 (macOS, spec §7.4): a terminated page is reloaded once and
/// shows its document again; another termination soon after that reload
/// is reported, the page is hidden and a later one changes nothing.
pub fn view032_a_terminated_page_is_reloaded_once_then_reported() {
    let (h, _, _) = open_viewer("# Crash\n");
    ready(&h);
    let services = h.main_window_services();
    h.page_eval("window.__marker = 1");
    services.test_viewer_process_terminated();
    assert!(
        !services.test_viewer_page_ready(),
        "nothing is pushed until the reloaded shell is ready"
    );
    ready(&h);
    until_eval(
        &h,
        "window.__marker === undefined && document.querySelector('#doc h1')?.textContent",
        "\"Crash\"",
    );
    assert_eq!(
        platform_error(&h),
        None,
        "the first termination is not reported"
    );
    services.test_viewer_process_terminated();
    services.test_viewer_process_terminated();
    h.pump_until("reported", |h| {
        platform_error(h).as_deref() == Some(CRASHED)
    });
    h.pump_until("hidden", |h| {
        h.main_window_services().test_viewer_hidden() == Some(true)
    });
    // Given up for good: a new declaration does not show it again.
    h.with_app(|a| a.set_viewer_focused(false));
    h.render();
    for _ in 0..10 {
        h.pump();
    }
    assert_eq!(services.test_viewer_hidden(), Some(true));
    assert!(!services.test_viewer_page_ready());
    // A termination after giving up reloads nothing.
    h.page_eval("window.__after = 1");
    services.test_viewer_process_terminated();
    for _ in 0..25 {
        h.pump();
    }
    assert_eq!(h.page_eval("window.__after"), "1", "not reloaded");
    assert_eq!(platform_error(&h).as_deref(), Some(CRASHED));
    assert!(
        !services.viewer_body_contains((
            f64::from(services.test_viewer_surface().unwrap().body_rect_dip.x) + 5.0,
            f64::from(services.test_viewer_surface().unwrap().body_rect_dip.y) + 5.0,
        )),
        "a given-up page does not own the pointer"
    );
}

/// VIEW-032 (macOS): giving up on a focused page hands focus to the
/// terminal and clears the App's viewer focus.
pub fn view032_giving_up_on_a_focused_page_hands_focus_to_the_terminal() {
    let (h, _, _) = open_viewer("# Crash\n");
    ready(&h);
    focus_page(&h);
    h.pump_until("app sees page focus", |h| {
        h.with_app(|a| a.viewer_focused())
    });
    let services = h.main_window_services();
    services.test_viewer_process_terminated();
    services.test_viewer_process_terminated();
    h.pump_until("reported", |h| {
        platform_error(h).as_deref() == Some(CRASHED)
    });
    h.pump_until("terminal is first responder", |h| {
        is_terminal_first_responder(h)
    });
    assert!(!h.with_app(|a| a.viewer_focused()));
    assert_eq!(services.test_viewer_hidden(), Some(true));
}

/// MEV-033: a real WebContent process termination reaches
/// `webViewWebContentProcessDidTerminate:` (the process found through
/// WebKit's `_webProcessIdentifier` is killed with SIGKILL): the page is reloaded once and shows its
/// document again; a second real termination soon after is reported.
pub fn mev033_a_killed_web_content_process_reloads_once_then_is_reported() {
    let (h, _, _) = open_viewer("# Killed\n");
    ready(&h);
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"Killed\"",
    );
    h.page_eval("window.__marker = 1");
    // `_killWebContentProcess` counts as a termination the client asked
    // for and is not reported to the navigation delegate, so the process
    // is killed with SIGKILL, as a crash would end it.
    let kill = |h: &MacHarness| {
        let page = h.main_window_services().test_viewer_page().unwrap();
        let sel = objc2::sel!(_webProcessIdentifier);
        assert!(page.respondsToSelector(sel), "WebKit's pid seam exists");
        // SAFETY: a WKWebView getter taking no arguments, returning pid_t.
        let pid: libc::pid_t = unsafe { objc2::msg_send![&*page, _webProcessIdentifier] };
        assert!(pid > 0, "a WebContent process");
        // SAFETY: plain kill(2) of the page's own WebContent process.
        assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
    };
    kill(&h);
    wait_page(&h, "the termination is seen", |h| {
        !h.main_window_services().test_viewer_page_ready()
    });
    ready(&h);
    until_eval(
        &h,
        "window.__marker === undefined && document.querySelector('#doc h1')?.textContent",
        "\"Killed\"",
    );
    assert_eq!(platform_error(&h), None);
    kill(&h);
    wait_page(&h, "reported", |h| {
        platform_error(h).as_deref() == Some(CRASHED)
    });
    h.pump_until("hidden", |h| {
        h.main_window_services().test_viewer_hidden() == Some(true)
    });
}

/// VIEW-027 (macOS): an inline modal hides the page (the App declares it
/// not visible) and popping it shows the page again.
pub fn view027_an_inline_modal_hides_the_page() {
    let (h, _, _) = open_viewer("# M\n");
    ready(&h);
    h.pump_until("shown", |h| {
        h.main_window_services().test_viewer_hidden() == Some(false)
    });
    h.with_app(|a| a.test_force_inline_modals());
    h.with_app(|a| a.dispatch(noriba_gui::dispatch::WidgetAction::NewProject));
    assert!(h.sheet(0).is_none(), "the modal is inline");
    h.render();
    h.pump_until("hidden", |h| {
        h.main_window_services().test_viewer_hidden() == Some(true)
    });
    h.with_app(|a| a.test_pop_modal());
    h.render();
    h.pump_until("shown again", |h| {
        h.main_window_services().test_viewer_hidden() == Some(false)
    });
}

/// VIEW-027 / MEV-034 (macOS): `windowDidMiniaturize:` hides the page
/// (the App renders nothing while minimized, so no declaration would) and
/// `windowDidDeminiaturize:` shows it again.
pub fn view027_minimizing_hides_the_page_and_restoring_shows_it() {
    let (h, _, _) = open_viewer("# M\n");
    ready(&h);
    h.pump_until("shown", |h| {
        h.main_window_services().test_viewer_hidden() == Some(false)
    });
    // SAFETY: AppKit's notification name constants are immutable statics.
    h.notify_window(unsafe { objc2_app_kit::NSWindowDidMiniaturizeNotification });
    h.pump_until("hidden", |h| {
        h.main_window_services().test_viewer_hidden() == Some(true)
    });
    assert!(h.with_app(|a| a.state().window_state.minimized));
    // SAFETY: as above.
    h.notify_window(unsafe { objc2_app_kit::NSWindowDidDeminiaturizeNotification });
    h.pump_until("shown again", |h| {
        h.main_window_services().test_viewer_hidden() == Some(false)
    });
}

/// Seed a second terminal with its own viewer (`b.md` next to `doc`) and
/// make `back` the active terminal again; waits until the page is ready.
fn second_viewer_terminal(h: &MacHarness, doc: &std::path::Path, back: TerminalId) -> TerminalId {
    let other = doc.with_file_name("b.md");
    std::fs::write(&other, "# B\n").unwrap();
    let tid = h.with_app(|a| {
        let t = a.test_seed_active_terminal();
        a.open_viewer(t, other.clone());
        a.set_active_terminal(back);
        t
    });
    h.render();
    ready(h);
    tid
}

/// MEV-030: with the page focused, switching to another terminal that has
/// a viewer (the page stays visible, the declared focus goes false) gives
/// the first responder back to the terminal.
pub fn mev030_switching_terminal_returns_focus_to_the_terminal() {
    let (h, doc, tid) = open_viewer("# A\n");
    ready(&h);
    let other = second_viewer_terminal(&h, &doc, tid);
    focus_page(&h);
    h.pump_until("app sees page focus", |h| {
        h.with_app(|a| a.viewer_focused())
    });
    h.with_app(|a| a.set_active_terminal(other));
    h.render();
    h.pump_until("terminal is first responder", |h| {
        is_terminal_first_responder(h)
    });
    assert!(!h.with_app(|a| a.viewer_focused()));
    let spec = h.main_window_services().test_viewer_surface().unwrap();
    assert!(spec.visible && !spec.focus && spec.terminal == other);
}

/// MEV-030 (Task 6 carry): a click-reported page focus is tracked, so a
/// focus: true then focus: false declared before one coalesced
/// `apply_viewer` turn still takes the focus back from the page.
pub fn mev030_a_reported_focus_then_a_switch_in_one_turn_returns_focus() {
    let (h, doc, tid) = open_viewer("# A\n");
    ready(&h);
    let other = second_viewer_terminal(&h, &doc, tid);
    for _ in 0..5 {
        h.pump();
    }
    focus_page(&h);
    assert!(h.with_app(|a| a.viewer_focused()), "the report was applied");
    // Declares focus: true, then (no turn in between) focus: false.
    h.render();
    h.with_app(|a| a.set_active_terminal(other));
    h.render();
    h.pump_until("terminal is first responder", |h| {
        is_terminal_first_responder(h)
    });
    assert!(!h.with_app(|a| a.viewer_focused()));
}

/// A completion toast over the page; returns the card centre in container
/// points.
fn toast_over_page(h: &MacHarness, tid: TerminalId) -> NSPoint {
    use noriba_gui::widget_id::{ToastKind, WidgetId};
    h.render();
    h.pump_until("overlay", |h| {
        h.with_app(|a| a.test_overlay_present_count())
            .is_some_and(|n| n > 0)
    });
    h.with_app(|a| a.test_push_completion_toast(tid));
    h.render();
    let card = h
        .with_app(|a| a.test_widget_rect(&WidgetId::ToastCard(tid, ToastKind::Completion)))
        .expect("the toast card in the last frame");
    let p = h.dip_to_container_point(card.x + card.width / 2.0, card.y + card.height / 2.0);
    assert!(
        h.main_window_services().viewer_body_contains((p.x, p.y)),
        "precondition: the toast lies over the page"
    );
    p
}

/// MEV-032: the overlay's other mouse selectors - `acceptsFirstMouse:`
/// answers YES; a right press / drag / release on a toast card sent
/// through the window reaches the terminal view as a right MouseDown, a
/// MouseMove and a right MouseUp (the router drops a right press off the
/// terminal body, so the toast stays); a left drag on the card reaches it
/// as MouseDown, a MouseMove with the left button and MouseUp.
pub fn mev032_right_clicks_and_drags_on_a_toast_card_reach_the_terminal_view() {
    use noriba_gui::platform::macos::MouseButton;
    use noriba_gui::platform::macos::viewer::OverlayView;
    let (h, _, tid) = open_viewer("# T\n");
    ready(&h);
    let in_card = toast_over_page(&h, tid);
    let overlay = h.container_hit_test(in_card).expect("a view at the card");
    assert!(overlay.isKindOfClass(OverlayView::class()));
    // SAFETY: `acceptsFirstMouse:` takes an optional event and returns BOOL.
    let first: bool =
        unsafe { objc2::msg_send![&*overlay, acceptsFirstMouse: Option::<&AnyObject>::None] };
    assert!(first, "a toast is clickable in an inactive window");
    let container: &NSView = h.main.container.as_super();
    let at = container.convertPoint_toView(in_card, None);
    let near = NSPoint::new(at.x + 2.0, at.y);
    let win = h.window_number();
    h.take_dispatched();
    h.main
        .window
        .sendEvent(&events::mouse(T::RightMouseDown, win, at, F::empty(), 1));
    os_state::update_overrides_for_test(|o| o.pressed_mouse_buttons = Some(0b10));
    h.main.window.sendEvent(&events::mouse(
        T::RightMouseDragged,
        win,
        near,
        F::empty(),
        1,
    ));
    os_state::update_overrides_for_test(|o| o.pressed_mouse_buttons = Some(0));
    h.main
        .window
        .sendEvent(&events::mouse(T::RightMouseUp, win, near, F::empty(), 1));
    h.pump();
    let got = h.take_dispatched();
    let kinds: Vec<&str> = got
        .iter()
        .filter_map(|i| match i {
            PendingInput::MouseDown {
                button: MouseButton::Right,
                ..
            } => Some("right-down"),
            PendingInput::MouseMove { .. } => Some("move"),
            PendingInput::MouseUp {
                button: MouseButton::Right,
                ..
            } => Some("right-up"),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, ["right-down", "move", "right-up"], "{got:?}");
    assert_eq!(
        h.with_app(|a| a.state().completion_toasts.len()),
        1,
        "a right click does not act on the toast"
    );
    // A left drag on the card.
    h.main
        .window
        .sendEvent(&events::mouse(T::LeftMouseDown, win, at, F::empty(), 1));
    os_state::update_overrides_for_test(|o| o.pressed_mouse_buttons = Some(0b1));
    h.main.window.sendEvent(&events::mouse(
        T::LeftMouseDragged,
        win,
        near,
        F::empty(),
        1,
    ));
    os_state::update_overrides_for_test(|o| o.pressed_mouse_buttons = Some(0));
    h.main
        .window
        .sendEvent(&events::mouse(T::LeftMouseUp, win, near, F::empty(), 1));
    h.pump();
    let got = h.take_dispatched();
    let kinds: Vec<&str> = got
        .iter()
        .filter_map(|i| match i {
            PendingInput::MouseDown {
                button: MouseButton::Left,
                ..
            } => Some("left-down"),
            PendingInput::MouseMove { buttons, .. } if *buttons & 1 != 0 => Some("left-move"),
            PendingInput::MouseUp {
                button: MouseButton::Left,
                ..
            } => Some("left-up"),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, ["left-down", "left-move", "left-up"], "{got:?}");
}

/// MEV-035: `applicationWillTerminate:` releases the viewer page while it
/// has focus: the page and the toast overlay leave the view tree, the
/// navigation delegate is gone, nothing is loading, and the script message
/// handler is removed (the page's JavaScript can no longer reach noriba).
pub fn mev035_will_terminate_releases_a_focused_page() {
    let (h, _, _) = open_viewer("# Bye\n");
    ready(&h);
    focus_page(&h);
    assert_eq!(
        h.page_eval("typeof window.webkit?.messageHandlers?.noriba"),
        "\"object\""
    );
    let page = h.main_window_services().test_viewer_page().unwrap();
    h.app_will_terminate();
    assert!(h.main_window_services().test_viewer_page().is_none());
    assert_eq!(h.main.container.subviews().count(), 1, "only the terminal");
    // SAFETY: plain WKWebView getters on the main thread.
    unsafe {
        assert!(page.superview().is_none(), "the page left the view tree");
        assert!(
            page.navigationDelegate().is_none(),
            "no navigation delegate"
        );
        assert!(!page.isLoading(), "loading stopped");
    }
    // The released page still runs scripts (it is alive while held here);
    // its message handler is gone.
    let services = h.main_window_services();
    let script =
        objc2_foundation::NSString::from_str("typeof window.webkit?.messageHandlers?.noriba");
    let got = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
    let sink = got.clone();
    let block = block2::RcBlock::new(
        move |result: *mut AnyObject, _error: *mut objc2_foundation::NSError| {
            // SAFETY: WebKit passes null or a valid NSString for this script.
            let text = unsafe { result.as_ref() }
                .and_then(|r| r.downcast_ref::<objc2_foundation::NSString>())
                .map(|s| s.to_string())
                .unwrap_or_default();
            *sink.borrow_mut() = Some(text);
        },
    );
    // SAFETY: main thread; the block owns what it captures.
    unsafe { page.evaluateJavaScript_completionHandler(&script, Some(&block)) };
    wait_page(&h, "the released page answers", |_| got.borrow().is_some());
    assert_eq!(got.borrow().as_deref(), Some("undefined"));
    // A later render declares nothing that recreates the page.
    h.render();
    h.pump();
    assert!(services.test_viewer_page().is_none());
}

/// MEV-033: a WebContent process killed (SIGKILL) while the shell's first
/// navigation is still loading reaches `webViewWebContentProcessDidTerminate:`
/// and the page still becomes ready and shows its document (WebKit's
/// `reload` returns nil when nothing has committed; the shell is then
/// loaded again).
pub fn view032_a_termination_before_the_first_commit_loads_the_shell() {
    let (h, _, _) = open_viewer_without_waiting("# Early\n", |_| {});
    let services = h.main_window_services();
    // Step the run loop one source at a time until the page's WebContent
    // process is up, then kill it before the shell is ready.
    let sel = objc2::sel!(_webProcessIdentifier);
    let deadline = std::time::Instant::now() + PAGE_WAIT;
    let pid = loop {
        assert!(
            std::time::Instant::now() < deadline,
            "no WebContent process"
        );
        if let Some(page) = services.test_viewer_page() {
            assert!(page.respondsToSelector(sel), "WebKit's pid seam exists");
            // SAFETY: a WKWebView getter taking no arguments, returning pid_t.
            let pid: libc::pid_t = unsafe { objc2::msg_send![&*page, _webProcessIdentifier] };
            if pid > 0 {
                break pid;
            }
        }
        // SAFETY: main thread; the default mode is a valid mode.
        unsafe {
            objc2_core_foundation::CFRunLoop::run_in_mode(
                objc2_core_foundation::kCFRunLoopDefaultMode,
                0.0,
                true,
            )
        };
    };
    assert!(
        !services.test_viewer_page_ready(),
        "the shell had already loaded"
    );
    // SAFETY: plain kill(2) of the page's own WebContent process.
    assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
    ready(&h);
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"Early\"",
    );
    assert_eq!(platform_error(&h), None);
}

/// Gate 2 C-I1 (MEV-032): the overlay is presented only when its toasts
/// change. Idle frames, with or without a toast, leave its drawable alone
/// (mac.5b's partial frames stay partial), and a skipped frame keeps the
/// toast's hit target and the overlay's `hitTest:` rects.
pub fn mev032_the_overlay_presents_only_when_its_toasts_change() {
    use noriba_gui::widget_id::{ToastKind, WidgetId};
    let (h, _, tid) = open_viewer("# T\n");
    ready(&h);
    h.render();
    h.pump_until("overlay", |h| {
        h.with_app(|a| a.test_overlay_present_count())
            .is_some_and(|n| n > 0)
    });
    let count = |h: &MacHarness| h.with_app(|a| a.test_overlay_present_count()).unwrap();
    let first = count(&h);
    h.render();
    h.render();
    assert_eq!(count(&h), first, "idle frames without toasts");
    h.with_app(|a| a.test_push_completion_toast(tid));
    h.render();
    assert_eq!(count(&h), first + 1, "the new toast is drawn");
    h.render();
    assert_eq!(count(&h), first + 1, "an unchanged toast is not redrawn");
    let card = h
        .with_app(|a| a.test_widget_rect(&WidgetId::ToastCard(tid, ToastKind::Completion)))
        .expect("the card stays a hit target on a skipped frame");
    let p = h.dip_to_container_point(card.x + card.width / 2.0, card.y + card.height / 2.0);
    let hit = h.container_hit_test(p).expect("a view at the card");
    assert!(
        hit.isKindOfClass(noriba_gui::platform::macos::viewer::OverlayView::class()),
        "the overlay still takes the card"
    );
}

/// Gate 2 C-M3: an `evaluateJavaScript` result JSON cannot hold (a Date
/// arrives as an NSDate) is reported as an error string instead of raising
/// inside `NSJSONSerialization`; JSON values still round-trip.
pub fn view024_an_unserialisable_eval_result_is_an_error() {
    let (h, _, _) = open_viewer("# T\n");
    ready(&h);
    assert_eq!(h.page_eval("[1, 'a', null]"), r#"[1,"a",null]"#);
    let out = h.page_eval("new Date(0)");
    assert!(out.starts_with("error:"), "{out}");
}
