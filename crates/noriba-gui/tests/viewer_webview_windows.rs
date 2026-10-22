//! v0.5.0 plan 2: the real WebView2 in a real-proc test window. The page is
//! checked through its DOM (ExecuteScript), never through pixels (spec §9.4).
//! One WebView at a time per binary, each with its own data folder. The
//! fixture lives in `support/webview_fixture.rs` (shared with the PDF tests
//! in `viewer_pdf_windows.rs`).
#![cfg(target_os = "windows")]

#[path = "support/webview_fixture.rs"]
mod fixture;

use std::time::Duration;

use fixture::{Fixture, WEBVIEW_LOCK};
use noriba_gui::app::App;
use noriba_gui::window::test_synth::install_handler_for_test;
use noriba_gui::window::{Runner, Window};
use windows::Win32::UI::WindowsAndMessaging::WM_PAINT;

impl Fixture {
    /// A viewer on `markdown` (written to `<tmp>/doc/a.md`), rendered until
    /// the WebView exists.
    pub fn open(markdown: &str) -> Fixture {
        Fixture::open_file("a.md", markdown.as_bytes())
    }

    /// The same setup as `open`, but nothing is pumped yet: the caller may
    /// arm a test seam before the first frame creates the WebView.
    pub fn open_without_waiting(markdown: &str) -> Fixture {
        Fixture::open_file_without_waiting("a.md", markdown.as_bytes())
    }

    /// Wait until the page has drawn a frame of its current content (two
    /// animation frames). Pointer input sent before the first composited
    /// frame finds nothing to hit-test and is dropped, so a test that sends
    /// input right after the DOM is built waits for this first.
    pub fn until_painted(&mut self) {
        self.eval(
            "window.__painted = false; \
             requestAnimationFrame(() => requestAnimationFrame(() => { window.__painted = true; })); 1",
        );
        self.until_eval("window.__painted", "true");
    }
}

#[test]
fn opening_a_viewer_creates_the_webview_and_closing_it_hides_it() {
    let mut f = Fixture::open("# Hello\n");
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
fn without_a_data_folder_no_webview_is_created() {
    let _g = WEBVIEW_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let window = Window::create_test_with_real_proc_shown().unwrap();
    let mut app = App::new_test_app_on(
        window,
        noriba_config::settings::SettingsState::default(),
        Vec::new(),
    )
    .unwrap();
    let tid = app.test_seed_active_terminal();
    let tmp = tempfile::tempdir().unwrap();
    let doc = tmp.path().join("a.md");
    std::fs::write(&doc, "x").unwrap();
    app.open_viewer(tid, doc);
    let mut h = install_handler_for_test(window, Runner::new(app));
    for _ in 0..20 {
        h.send(WM_PAINT, 0, 0);
        h.pump_all();
    }
    assert_eq!(window.test_viewer_phase(), "idle");
}

#[test]
fn the_markdown_reaches_the_page_dom_with_sourcepos() {
    let mut f = Fixture::open("# Title\r\n\r\nline two\r\n");
    f.ready_page();
    f.until_eval(
        "document.querySelector('#doc h1')?.textContent",
        "\"Title\"",
    );
    assert_eq!(
        f.eval("document.querySelector('#doc p').dataset.sourcepos"),
        "\"3:1-3:8\""
    );
}

#[test]
fn a_saved_change_updates_the_page_without_reloading_it() {
    let mut f = Fixture::open("# One\n");
    f.ready_page();
    f.until_eval("document.querySelector('#doc h1')?.textContent", "\"One\"");
    f.eval("window.__marker = 42");
    std::fs::write(f.dir.path().join("doc").join("a.md"), "# Two\n").unwrap();
    f.until_eval("document.querySelector('#doc h1')?.textContent", "\"Two\"");
    assert_eq!(f.eval("window.__marker"), "42", "the page was reloaded");
}

/// `noriba-cli open README.md` then `noriba-cli open CLAUDE.md` in the same
/// terminal: the page shows the second file (the document version used to
/// restart per open, so the page thought it had it already), and the same
/// after closing the viewer and opening a file again.
#[test]
fn opening_another_file_in_the_same_terminal_replaces_the_page() {
    let mut f = Fixture::open("# First\n");
    f.ready_page();
    f.until_eval(
        "document.querySelector('#doc h1')?.textContent",
        "\"First\"",
    );
    let second = f.dir.path().join("doc").join("b.md");
    std::fs::write(&second, "# Second\n").unwrap();
    let tid = f.tid;
    f.app().open_viewer(tid, second);
    f.until_eval(
        "document.querySelector('#doc h1')?.textContent",
        "\"Second\"",
    );

    let third = f.dir.path().join("doc").join("c.md");
    std::fs::write(&third, "# Third\n").unwrap();
    f.app().close_viewer(tid);
    f.until("hidden", |f| f.window.test_viewer_visible() == Some(false));
    f.app().open_viewer(tid, third);
    f.until_eval(
        "document.querySelector('#doc h1')?.textContent",
        "\"Third\"",
    );
}

#[test]
fn images_load_from_the_document_folder_and_escapes_do_not() {
    // A 1x1 PNG.
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0,
        0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49, 0x44,
        0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0,
        0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let mut f = Fixture::open("![in](img/a.png)\n\n![out](../secret.png)\n");
    std::fs::create_dir_all(f.dir.path().join("doc").join("img")).unwrap();
    std::fs::write(f.dir.path().join("doc").join("img").join("a.png"), PNG).unwrap();
    std::fs::write(f.dir.path().join("secret.png"), PNG).unwrap();
    // Touch the document so it reloads after the images exist.
    std::fs::write(
        f.dir.path().join("doc").join("a.md"),
        "![in](img/a.png)\n\n![out](../secret.png)\n\n.\n",
    )
    .unwrap();
    f.ready_page();
    f.until_eval(
        "[...document.images].every(i => i.complete) && document.images.length",
        "2",
    );
    assert_eq!(f.eval("document.images[0].naturalWidth"), "1");
    assert_eq!(f.eval("document.images[1].naturalWidth"), "0");
}

#[test]
fn the_page_cannot_navigate_away_from_the_shell() {
    let mut f = Fixture::open("# Stay\n");
    f.ready_page();
    f.eval("location.href = 'https://example.com/'; 1");
    for _ in 0..50 {
        f.h.pump_all();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(f.eval("location.origin"), "\"https://noriba.viewer\"");
}

#[test]
fn a_page_copy_reaches_the_clipboard_as_a_quote() {
    let mut f = Fixture::open("# Title\n\nquoted text\n");
    f.ready_page();
    f.until_eval(
        "document.querySelector('#doc p')?.textContent",
        "\"quoted text\"",
    );
    f.eval(
        "const r = document.createRange(); r.selectNodeContents(document.querySelector('#doc p')); getSelection().removeAllRanges(); getSelection().addRange(r); window.noriba.requestCopy(); 1",
    );
    // The test window keeps an in-memory clipboard.
    f.until("clipboard", |f| {
        f.window
            .read_clipboard_text()
            .is_some_and(|t| t.ends_with("a.md:3 \"quoted text\""))
    });
}

#[test]
fn a_scroll_in_the_page_is_remembered_by_the_app() {
    let long: String = (0..400).map(|i| format!("line {i}\n\n")).collect();
    let mut f = Fixture::open(&long);
    f.ready_page();
    f.until_eval("document.querySelectorAll('#doc p').length", "400");
    f.eval("scrollTo(0, document.documentElement.scrollHeight); 1");
    let tid = f.tid;
    f.until("scroll saved", |f| {
        f.app()
            .state()
            .viewer
            .get(tid)
            .is_some_and(|s| s.scroll > 0.9)
    });
}

#[test]
fn the_webview_follows_the_body_rect_and_the_scale() {
    let mut f = Fixture::open("# Rect\n");
    // Wide enough that the viewer split survives a 150% scale (the test
    // window itself stays 800x600; only the App's surface grows).
    f.h.send(
        windows::Win32::UI::WindowsAndMessaging::WM_SIZE,
        windows::Win32::UI::WindowsAndMessaging::SIZE_RESTORED as usize,
        (1500 << 16) | 2400,
    );
    f.until("bounds", |f| f.window.test_viewer_bounds_px().is_some());
    let spec = f.window.test_viewer_surface().unwrap();
    assert_eq!(
        f.window.test_viewer_bounds_px(),
        Some(noriba_gui::viewer::surface::body_rect_px(
            spec.body_rect_dip,
            1.0
        ))
    );
    f.app().rescale(1.5);
    f.until("rescaled bounds", |f| {
        let s = f.window.test_viewer_surface().unwrap();
        s.scale == 1.5
            && f.window.test_viewer_bounds_px()
                == Some(noriba_gui::viewer::surface::body_rect_px(
                    s.body_rect_dip,
                    1.5,
                ))
    });
}

#[test]
fn minimizing_hides_the_webview_and_restoring_shows_it() {
    use windows::Win32::UI::WindowsAndMessaging::{SIZE_MINIMIZED, SIZE_RESTORED, WM_SIZE};
    let mut f = Fixture::open("# Min\n");
    f.until("visible", |f| f.window.test_viewer_visible() == Some(true));
    f.h.send(WM_SIZE, SIZE_MINIMIZED as usize, 0);
    f.until("hidden", |f| f.window.test_viewer_visible() == Some(false));
    f.h.send(WM_SIZE, SIZE_RESTORED as usize, (600 << 16) | 800);
    f.until("shown", |f| f.window.test_viewer_visible() == Some(true));
}

#[test]
fn an_inline_modal_hides_the_webview() {
    let mut f = Fixture::open("# Modal\n");
    f.until("visible", |f| f.window.test_viewer_visible() == Some(true));
    f.app().test_force_inline_modals();
    f.app()
        .dispatch(noriba_gui::dispatch::WidgetAction::NewProject);
    f.until("hidden", |f| f.window.test_viewer_visible() == Some(false));
    f.app().pop_modal();
    f.until("shown again", |f| {
        f.window.test_viewer_visible() == Some(true)
    });
}

#[test]
fn toasts_move_to_the_overlay_once_the_webview_exists_and_stay_clickable() {
    let mut f = Fixture::open("# Toast\n");
    f.until("overlay", |f| {
        f.app().test_overlay_present_count().is_some_and(|n| n > 0)
    });
    let tid = f.tid;
    let before = f.app().test_overlay_present_count().unwrap();
    f.app().test_push_completion_toast(tid);
    f.h.send(WM_PAINT, 0, 0);
    assert!(
        f.app().test_overlay_present_count().unwrap() > before,
        "the new toast was not presented on the overlay"
    );
    // An unchanged toast layer is not drawn again: the next paint skips it.
    let drawn = f.app().test_overlay_present_count().unwrap();
    f.h.send(WM_PAINT, 0, 0);
    assert_eq!(
        f.app().test_overlay_present_count().unwrap(),
        drawn,
        "an unchanged overlay was presented again"
    );
    // The toast is still the topmost hit, above the viewer body.
    let rect = f
        .app()
        .test_widget_rect(&noriba_gui::widget_id::WidgetId::ToastCard(
            tid,
            noriba_gui::widget_id::ToastKind::Completion,
        ))
        .expect("toast hit rect");
    let hit = f
        .app()
        .hit_test_at(rect.x + 20.0, rect.y + rect.height / 2.0);
    assert!(
        matches!(hit, Some(noriba_gui::widget_id::WidgetId::ToastCard(..))),
        "{hit:?}"
    );
}

#[test]
fn clicks_and_the_wheel_reach_the_page() {
    use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_LBUTTONUP};
    let long: String = (0..300).map(|i| format!("para {i}\n\n")).collect();
    let mut f = Fixture::open(&long);
    f.ready_page();
    f.until_eval("document.querySelectorAll('#doc p').length", "300");
    f.until_painted();
    f.eval("window.__downs = 0; addEventListener('mousedown', () => window.__downs++); 1");
    let (l, t, r, b) = f.window.test_viewer_bounds_px().unwrap();
    let (x, y) = ((l + r) / 2, (t + b) / 2);
    f.h.mouse(WM_LBUTTONDOWN, x, y, 0x0001);
    f.h.mouse(WM_LBUTTONUP, x, y, 0);
    f.until_eval("window.__downs", "1");
    f.h.wheel(-120 * 3, x, y, 0);
    f.until_eval("scrollY > 0", "true");
}

/// A drag selection in the page survives a WM_MOUSELEAVE between its press
/// and its moves. The router holding the page's Leave back is pinned by
/// `app::tests::viewer_mouse`; Chromium (as of this writing) also ignores a
/// Leave while a button is down, so this test pins the end-to-end result.
#[test]
fn a_drag_in_the_page_selects_text_without_a_leave() {
    use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE};
    const MK_LBUTTON: u32 = 0x0001;
    let words: String = (0..200).map(|i| format!("word{i} ")).collect();
    let mut f = Fixture::open(&format!("{words}\n"));
    f.ready_page();
    f.until_eval("document.querySelectorAll('#doc p').length", "1");
    f.until_painted();
    f.eval(
        "window.__dragMoves = 0; window.__leaves = 0; \
         addEventListener('mousemove', e => { if (e.buttons === 1) window.__dragMoves++; }); \
         document.addEventListener('mouseleave', () => window.__leaves++); \
         document.addEventListener('mouseout', e => { if (!e.relatedTarget) window.__leaves++; }); 1",
    );
    // The first line of the paragraph, in client physical pixels.
    let (l, t, _, _) = f.window.test_viewer_bounds_px().unwrap();
    let rect = f.eval(
        "(() => { const r = document.querySelector('#doc p').getBoundingClientRect(); \
         const d = devicePixelRatio; \
         return [Math.round((r.left + 4) * d), Math.round((r.top + 6) * d), \
                 Math.round(Math.min(r.width - 8, 300) * d)].join(','); })()",
    );
    let v: Vec<i32> = rect
        .trim_matches('"')
        .split(',')
        .map(|n| n.parse().unwrap())
        .collect();
    let (x0, y0, span) = (l + v[0], t + v[1], v[2]);
    // Sent messages do not update the thread's key state, which the page's
    // virtual keys are read from: hold VK_LBUTTON as a real press would.
    let set_left = |down: bool| {
        let mut keys = [0u8; 256];
        if down {
            keys[windows::Win32::UI::Input::KeyboardAndMouse::VK_LBUTTON.0 as usize] = 0x80;
        }
        unsafe {
            windows::Win32::UI::Input::KeyboardAndMouse::SetKeyboardState(&keys).unwrap();
        }
    };
    // The pointer hovers the page before it presses.
    f.h.mouse(WM_MOUSEMOVE, x0, y0, 0);
    set_left(true);
    f.h.mouse(WM_LBUTTONDOWN, x0, y0, MK_LBUTTON);
    // Win32 posts WM_MOUSELEAVE when SetCapture runs with TME_LEAVE armed:
    // a leave between the page's Down and its drag moves.
    const WM_MOUSELEAVE: u32 = 0x02A3;
    f.h.send(WM_MOUSELEAVE, 0, 0);
    f.h.pump_all();
    for i in 1..=5 {
        f.h.mouse(WM_MOUSEMOVE, x0 + span * i / 5, y0, MK_LBUTTON);
        // Spaced out so Chromium does not coalesce every move into one.
        for _ in 0..5 {
            f.h.pump_all();
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    set_left(false);
    f.h.mouse(WM_LBUTTONUP, x0 + span, y0, 0);
    f.until_eval("window.__dragMoves > 0", "true");
    assert_eq!(f.eval("window.__leaves"), "0", "the drag saw a leave");
    f.until_eval("getSelection().toString().length > 0", "true");
}

#[test]
fn the_page_text_follows_the_terminal_font_size_and_its_code_the_terminal_family() {
    let mut f = Fixture::open("# Title\n\nprose `inline`\n\n```\nblock\n```\n");
    f.ready_page();
    f.until_eval(
        "document.querySelector('#doc pre')?.textContent",
        "\"block\\n\"",
    );
    let style = |f: &mut Fixture, sel: &str, prop: &str| {
        f.eval(&format!(
            "getComputedStyle(document.querySelector('{sel}')).{prop}"
        ))
    };
    // The fixture's terminal font (settings default) comes through.
    let size = f.app().settings().terminal.font.size;
    f.until_eval(
        "getComputedStyle(document.body).fontSize",
        &format!("\"{size}px\""),
    );

    let mut t = f.app().settings().terminal.clone();
    t.font.size = 20.0;
    t.font.family = "Consolas".into();
    let wsl = f.app().settings().drag_drop.wsl_translate_paths;
    f.app().confirm_terminal_settings(t, wsl);
    f.until_eval("getComputedStyle(document.body).fontSize", "\"20px\"");
    for sel in ["#doc p", "#doc p code", "#doc pre"] {
        assert_eq!(style(&mut f, sel, "fontSize"), "\"20px\"", "{sel}");
    }
    let mono = style(&mut f, "#doc pre", "fontFamily");
    assert!(
        mono.starts_with("\"Consolas") || mono.starts_with("\"\\\"Consolas"),
        "{mono}"
    );
    let prose = style(&mut f, "#doc p", "fontFamily");
    assert!(
        !prose.contains("Consolas"),
        "prose stays proportional: {prose}"
    );
    // Raw mode is the Markdown source: the terminal family too.
    assert!(
        style(&mut f, "#raw", "fontFamily").contains("Consolas"),
        "Raw uses the terminal family"
    );
}

#[test]
fn a_scroll_right_after_a_document_arrives_is_kept() {
    // The document's scroll used to be restored on the next animation frame,
    // which undid any scroll that landed between the push and that frame.
    let long: String = (0..400).map(|i| format!("line {i}\n\n")).collect();
    let mut f = Fixture::open(&long);
    f.ready_page();
    f.until_eval("document.querySelectorAll('#doc p').length", "400");
    f.eval(
        "window.noriba.setDocument({ html: document.querySelector('#doc').innerHTML, \
         raw: '', mode: 'preview', scroll: 0 }); \
         scrollTo(0, document.documentElement.scrollHeight); \
         window.__frames = 0; \
         requestAnimationFrame(() => requestAnimationFrame(() => window.__frames = 2)); 1",
    );
    f.until_eval("window.__frames", "2");
    assert_eq!(f.eval("scrollY > 0"), "true", "the scroll was undone");
}

/// The App / router half of the page's events, starting from the queue the
/// WebView2 callbacks fill (the real `GotFocus` is
/// `a_real_page_focus_change_reaches_the_app`; the accelerator's decision is
/// `the_page_accelerator_takes_only_noriba_chords_and_tells_modifier_releases`).
#[test]
fn page_focus_and_key_events_reach_the_app_and_router() {
    use noriba_gui::window::ViewerEvent;
    let mut f = Fixture::open("# Keys\n");
    f.ready_page();
    f.window.test_push_viewer_event(ViewerEvent::Focus(true));
    f.until("focused", |f| f.app().viewer_focused());
    // Ctrl+Shift+E from the page toggles focus back to the terminal.
    f.window.test_push_viewer_event(ViewerEvent::KeyDown {
        vk: 0x45,
        mods: 0x1 | 0x4,
        sys: false,
    });
    f.until("unfocused", |f| !f.app().viewer_focused());
    // The App's own focus request (Focus(true) made it declare focus, so
    // the host moved real focus into the page) can be answered by a real
    // GotFocus around the key. That answer is never reported back
    // (`GotFocus::Absorb` / `HandBack`), so nothing focuses the page again:
    // the page ends without real focus and the App stays unfocused.
    f.until("the page lost real focus", |f| {
        f.eval("document.hasFocus()") == "false"
    });
    for _ in 0..20 {
        f.h.send(WM_PAINT, 0, 0);
        f.h.pump_all();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        !f.app().viewer_focused(),
        "a late GotFocus focused the page again"
    );
}

#[test]
fn declaring_focus_moves_real_focus_into_the_page_and_back() {
    let mut f = Fixture::open("# Focus\n");
    f.ready_page();
    f.app().set_viewer_focused(true);
    f.until("page has focus", |f| {
        f.eval("document.hasFocus()") == "true"
    });
    // Moving focus into the page must not activate the tool window.
    let fg = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    assert_ne!(fg, f.window.hwnd(), "the test window took the foreground");
    f.app().set_viewer_focused(false);
    f.until("page lost focus", |f| {
        f.eval("document.hasFocus()") == "false"
    });
}

#[test]
fn a_missing_runtime_is_reported_in_the_body_and_nothing_is_created() {
    let mut f = Fixture::open_without_waiting(
        "# x
",
    );
    f.expect_failure = true;
    f.window
        .test_fail_next_viewer(noriba_gui::window::ViewerFailure::RuntimeMissing);
    f.until("platform error", |f| {
        f.app().test_viewer_platform_error().as_deref() == Some("WebView2 Runtime is required")
    });
    assert_eq!(f.window.test_viewer_phase(), "failed");
    f.until("header shows it", |f| {
        f.app().test_viewer_header_status().as_deref() == Some("WebView2 Runtime is required")
    });
}

#[test]
fn a_failed_creation_is_reported_with_the_create_failed_text() {
    let mut f = Fixture::open_without_waiting(
        "# x
",
    );
    f.expect_failure = true;
    f.window
        .test_fail_next_viewer(noriba_gui::window::ViewerFailure::CreateFailed);
    f.until("platform error", |f| {
        f.app().test_viewer_platform_error().as_deref()
            == Some("Viewer unavailable (could not create WebView2)")
    });
    assert_eq!(f.window.test_viewer_phase(), "failed");
}

#[test]
fn a_page_that_crashes_again_after_its_reload_is_reported() {
    let mut f = Fixture::open(
        "# Crash
",
    );
    f.ready_page();
    f.window.test_viewer_process_failed();
    // The reloaded page posts `ready` before its document is pushed again:
    // wait for both, so the second crash comes from the document itself.
    f.until("reloaded", |f| f.window.test_viewer_page_ready());
    f.until_eval(
        "document.querySelector('#doc h1')?.textContent",
        "\"Crash\"",
    );
    f.expect_failure = true;
    f.window.test_viewer_process_failed();
    f.until("reported", |f| {
        f.app().test_viewer_platform_error().as_deref() == Some("Could not display")
    });
    assert_eq!(f.window.test_viewer_phase(), "failed");
    // A late page failure after giving up changes nothing.
    f.window.test_viewer_process_failed();
    f.until("late event handled", |f| {
        f.window.test_viewer_internal_pending() == 0
    });
    assert_eq!(f.window.test_viewer_phase(), "failed");
    assert_eq!(
        f.app().test_viewer_platform_error().as_deref(),
        Some("Could not display")
    );
}

#[test]
fn a_dead_browser_process_is_reported_without_a_reload_and_shuts_down_cleanly() {
    let mut f = Fixture::open(
        "# B
",
    );
    f.ready_page();
    f.expect_failure = true;
    f.window.test_viewer_browser_failed();
    f.until("reported", |f| {
        f.app().test_viewer_platform_error().as_deref() == Some("Could not display")
    });
    assert_eq!(f.window.test_viewer_phase(), "failed");
    // A late page failure after giving up changes nothing.
    f.window.test_viewer_process_failed();
    f.until("late event handled", |f| {
        f.window.test_viewer_internal_pending() == 0
    });
    assert_eq!(f.window.test_viewer_phase(), "failed");
    assert_eq!(
        f.app().test_viewer_platform_error().as_deref(),
        Some("Could not display")
    );
    noriba_gui::window::shutdown_viewers();
    assert_eq!(f.window.test_viewer_phase(), "idle", "the host is gone");
}

#[test]
fn a_given_up_page_shuts_down_cleanly() {
    let mut f = Fixture::open(
        "# C
",
    );
    f.ready_page();
    f.window.test_viewer_process_failed();
    f.until("reloaded", |f| f.window.test_viewer_page_ready());
    f.until_eval("document.querySelector('#doc h1')?.textContent", "\"C\"");
    f.expect_failure = true;
    f.window.test_viewer_process_failed();
    f.until("reported", |f| {
        f.app().test_viewer_platform_error().as_deref() == Some("Could not display")
    });
    noriba_gui::window::shutdown_viewers();
    assert_eq!(f.window.test_viewer_phase(), "idle", "the host is gone");
}

#[test]
fn giving_up_on_a_focused_page_hands_focus_back_to_the_window() {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
    let mut f = Fixture::open(
        "# Focus lost
",
    );
    f.ready_page();
    f.app().set_viewer_focused(true);
    f.until("page has focus", |f| {
        f.eval("document.hasFocus()") == "true"
    });
    f.until("app follows", |f| f.app().viewer_focused());
    f.expect_failure = true;
    f.window.test_viewer_browser_failed();
    f.until("reported", |f| {
        f.app().test_viewer_platform_error().as_deref() == Some("Could not display")
    });
    assert!(!f.app().viewer_focused(), "the viewer kept its focus");
    let focus = unsafe { GetFocus() };
    assert_eq!(focus, f.window.hwnd(), "keyboard focus was not handed back");
}

/// The real `GotFocus` / `LostFocus` path: real focus moves into the page
/// with no declaration from the App (as a click does), the controller's
/// `GotFocus` reaches the App, and handing focus back to the window reaches
/// it as `LostFocus`. Nothing is injected on the event queue.
#[test]
fn a_real_page_focus_change_reaches_the_app() {
    use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    let mut f = Fixture::open(
        "# Real focus
",
    );
    f.ready_page();
    assert!(!f.app().viewer_focused());
    f.window.test_viewer_move_focus_unannounced();
    f.until("the App follows the page's GotFocus", |f| {
        f.app().viewer_focused()
    });
    assert_eq!(f.eval("document.hasFocus()"), "true");
    let fg = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    assert_ne!(fg, f.window.hwnd(), "the test window took the foreground");
    unsafe {
        let _ = SetFocus(Some(f.window.hwnd()));
    }
    f.until("the App follows the page's LostFocus", |f| {
        !f.app().viewer_focused()
    });
}

fn kill_process(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, false, pid).expect("open the WebView2 process");
        TerminateProcess(h, 1).expect("terminate the WebView2 process");
        let _ = CloseHandle(h);
    }
}

/// A real browser-process exit (the process is killed): WebView2 reports
/// `BROWSER_PROCESS_EXITED`, which is given up on at once, without a reload,
/// and the dead WebView still shuts down.
#[test]
fn a_killed_browser_process_is_reported_without_a_reload() {
    let mut f = Fixture::open(
        "# Kill the browser
",
    );
    f.ready_page();
    let (_, pid) = f.window.test_viewer_runtime().expect("a ready WebView");
    f.expect_failure = true;
    kill_process(pid);
    f.until("reported", |f| {
        f.app().test_viewer_platform_error().as_deref() == Some("Could not display")
    });
    assert_eq!(f.window.test_viewer_phase(), "failed");
    assert_eq!(
        f.window.test_viewer_failure().as_deref(),
        Some("browser process exited"),
        "reported as a browser exit, not a page crash"
    );
    noriba_gui::window::shutdown_viewers();
    assert_eq!(f.window.test_viewer_phase(), "idle", "the host is gone");
}

/// A real render-process exit (the renderer is killed): WebView2 reports
/// `RENDER_PROCESS_EXITED`, the page is reloaded once (a new renderer shows
/// the document again), and killing that renderer within 30 s is reported.
#[test]
fn a_killed_render_process_is_reloaded_once_then_reported() {
    let mut f = Fixture::open(
        "# Kill the renderer
",
    );
    f.ready_page();
    f.until_eval(
        "document.querySelector('#doc h1')?.textContent",
        "\"Kill the renderer\"",
    );
    let first = f.window.test_viewer_renderer_pids();
    assert_eq!(first.len(), 1, "one page, one renderer: {first:?}");
    kill_process(first[0]);
    f.until("a new renderer with the page ready", |f| {
        let now = f.window.test_viewer_renderer_pids();
        !now.is_empty() && !now.contains(&first[0]) && f.window.test_viewer_page_ready()
    });
    f.until_eval(
        "document.querySelector('#doc h1')?.textContent",
        "\"Kill the renderer\"",
    );
    assert_eq!(
        f.app().test_viewer_platform_error(),
        None,
        "the first crash reloads"
    );
    let second = f.window.test_viewer_renderer_pids();
    f.expect_failure = true;
    for pid in second {
        kill_process(pid);
    }
    f.until("reported", |f| {
        f.app().test_viewer_platform_error().as_deref() == Some("Could not display")
    });
    assert_eq!(
        f.window.test_viewer_failure().as_deref(),
        Some("page process failed again")
    );
}

/// An attach that fails after the WebView's visual was added to the window
/// is reported like any failed creation (its cleanup closing the controller
/// and removing the visual is what the exit test's `attach-fails` role
/// proves: nothing is left to outlive `main`).
#[test]
fn an_attach_that_fails_after_adding_its_visual_is_reported() {
    let mut f = Fixture::open_without_waiting(
        "# x
",
    );
    f.expect_failure = true;
    f.window.test_fail_next_viewer_attach();
    f.until("platform error", |f| {
        f.app().test_viewer_platform_error().as_deref()
            == Some("Viewer unavailable (could not create WebView2)")
    });
    assert_eq!(f.window.test_viewer_phase(), "failed");
    assert!(
        f.window
            .test_viewer_failure()
            .is_some_and(|m| m.contains("after AddVisual")),
        "{:?}",
        f.window.test_viewer_failure()
    );
}

/// The App declares and the window minimizes while the host is taken out
/// (a COM call made from inside the host pumps messages, and a WM_PAINT /
/// WM_SIZE runs then): both are kept and applied by the next flush, with no
/// new frame needed.
#[test]
fn a_declaration_or_minimize_made_while_the_host_is_out_is_applied() {
    use windows::Win32::UI::WindowsAndMessaging::{SIZE_MINIMIZED, SIZE_RESTORED, WM_SIZE};
    let mut f = Fixture::open(
        "# Out
",
    );
    f.until("visible", |f| f.window.test_viewer_visible() == Some(true));
    let w = f.window;
    w.test_viewer_with_host_out(|| {
        f.h.send(WM_SIZE, SIZE_MINIMIZED as usize, 0);
    });
    w.test_viewer_flush();
    assert_eq!(
        w.test_viewer_visible(),
        Some(false),
        "the minimize was lost"
    );
    w.test_viewer_with_host_out(|| {
        f.h.send(WM_SIZE, SIZE_RESTORED as usize, (600 << 16) | 800);
    });
    w.test_viewer_flush();
    assert_eq!(w.test_viewer_visible(), Some(true), "the restore was lost");
    let tid = f.tid;
    w.test_viewer_with_host_out(|| {
        f.h.handler_mut().app_mut().close_viewer(tid);
        f.h.send(WM_PAINT, 0, 0);
    });
    assert!(
        w.test_viewer_surface().is_some_and(|s| !s.visible) || w.test_viewer_surface().is_none(),
        "the App declared the closed viewer"
    );
    w.test_viewer_flush();
    assert_eq!(
        w.test_viewer_visible(),
        Some(false),
        "the declaration was lost"
    );
}

#[test]
fn a_source_file_renders_numbered_highlighted_lines() {
    let mut f = Fixture::open_file("m.rs", b"fn main() {\n    let x = 1;\n}\n");
    f.ready_page();
    f.until_eval("document.querySelectorAll('#code span.l').length", "3");
    assert_eq!(
        f.eval("document.querySelector('#code span.l').dataset.line"),
        "\"1\""
    );
    assert_eq!(
        f.eval("document.querySelectorAll('#code span.l')[2].dataset.line"),
        "\"3\""
    );
    assert_eq!(
        f.eval("document.querySelector('#code .hljs-keyword')?.textContent"),
        "\"fn\""
    );
    assert_eq!(f.eval("document.getElementById('raw').hidden"), "true");
    assert_eq!(
        f.eval("document.getElementById('code').style.getPropertyValue('--gutter')"),
        "\"1ch\""
    );
}

#[test]
fn toml_is_highlighted_and_an_unknown_extension_is_plain() {
    {
        let mut f = Fixture::open_file("Cargo.toml", b"[package]\nname = \"x\"\n");
        f.ready_page();
        f.until_eval("document.querySelectorAll('#code span.l').length", "2");
        assert_ne!(
            f.eval("document.querySelectorAll('#code [class^=hljs-]').length"),
            "0"
        );
    }
    // One WebView at a time: the first fixture is dropped above.
    let mut f2 = Fixture::open_file("notes.xyz", b"a\nb\n");
    f2.ready_page();
    f2.until_eval("document.querySelectorAll('#code span.l').length", "2");
    assert_eq!(
        f2.eval("document.querySelectorAll('#code [class^=hljs-]').length"),
        "0"
    );
}

#[test]
fn an_empty_file_has_one_line_and_a_trailing_newline_adds_none() {
    let mut f = Fixture::open_file("e.txt", b"");
    f.ready_page();
    f.until_eval("document.querySelectorAll('#code span.l').length", "1");
    let path = f.dir.path().join("doc").join("e.txt");
    std::fs::write(&path, b"a\nb").unwrap();
    f.until_eval("document.querySelectorAll('#code span.l').length", "2");
    std::fs::write(&path, b"a\nc\n").unwrap();
    // "ac" differs from the old render ("ab"), so the wait sees the new one.
    f.until_eval("document.getElementById('code').textContent", "\"ac\"");
    f.until_eval("document.querySelectorAll('#code span.l').length", "2");
}

#[test]
fn a_block_comment_keeps_its_colour_on_every_line() {
    let mut f = Fixture::open_file("c.rs", b"/* one\ntwo\nthree */\nfn x() {}\n");
    f.ready_page();
    f.until_eval("document.querySelectorAll('#code span.l').length", "4");
    for i in 0..3 {
        assert_eq!(
            f.eval(&format!(
                "document.querySelectorAll('#code span.l')[{i}].querySelector('.hljs-comment') !== null"
            )),
            "true",
            "line {}",
            i + 1
        );
    }
    assert_eq!(
        f.eval("document.querySelectorAll('#code span.l')[3].querySelector('.hljs-comment')"),
        "null"
    );
}
