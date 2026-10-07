//! v0.5.0 plan 3: the viewer WKWebView in the real window stack. The page
//! is checked through its DOM (evaluateJavaScript), never pixels (§9.4).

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

/// Resets the viewer scheme's process-wide read delay when dropped.
struct ResetAssetDelay(noriba_gui::platform::macos::window::Window);

impl Drop for ResetAssetDelay {
    fn drop(&mut self) {
        self.0.test_set_doc_asset_delay(std::time::Duration::ZERO);
    }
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
    // The delay is process-wide: reset it even if this test panics.
    let _reset = ResetAssetDelay(services.clone());
    std::fs::write(doc.parent().unwrap().join("big.png"), &big).unwrap();
    std::fs::write(&doc, "![big](big.png)\n").unwrap();
    ready(&h);
    until_eval(&h, "document.images.length", "1");
    // Gone once a reload replaced the document.
    h.page_eval("window.__marker = 1");
    for _ in 0..5 {
        h.page_eval("location.reload(); 1");
        h.pump();
    }
    until_eval(&h, "window.__marker === undefined", "true");
    ready(&h);
    // The reloaded shell got the document again.
    until_eval(&h, "document.images.length", "1");
    // A read that finished after its task was stopped came back and was
    // dropped, not answered.
    wait_page(&h, "a stopped task's read came back", |_| {
        services.test_viewer_dropped_asset_answers() > dropped_before
    });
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
    focus_page(&h);
    let win = h.window_number();
    // Delivered as AppKit delivers it; the local monitor sees it first.
    h.main
        .app
        .sendEvent(&events::flags_changed(win, F::Command, kc::COMMAND));
    let down = events::key_down(win, F::Command, "\u{F701}", "\u{F701}", kc::DOWN);
    assert!(h.main.window.performKeyEquivalent(&down));
    let (active, front) = h.with_app(|app| {
        let st = app.test_state_mut();
        (st.active_project, st.projects[0].id)
    });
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
    let (active, front) = h.with_app(|app| {
        let st = app.test_state_mut();
        (st.active_project, st.projects[0].id)
    });
    assert_eq!(
        Some(front),
        active,
        "releasing Cmd committed the MRU reorder"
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
