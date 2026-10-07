//! v0.5.0 plan 2: the real WebView2 in a real-proc test window. The page is
//! checked through its DOM (ExecuteScript), never through pixels (spec §9.4).
//! One WebView at a time per binary, each with its own data folder.
#![cfg(target_os = "windows")]

use std::sync::Mutex;
use std::time::{Duration, Instant};

use noriba_gui::app::App;
use noriba_gui::window::test_synth::{HandlerHarness, install_handler_for_test};
use noriba_gui::window::{Runner, Window};
use windows::Win32::UI::WindowsAndMessaging::WM_PAINT;

static WEBVIEW_LOCK: Mutex<()> = Mutex::new(());

pub struct Fixture {
    pub h: HandlerHarness<Runner>,
    pub window: Window,
    pub dir: tempfile::TempDir,
    pub tid: noriba_gui::state::ids::TerminalId,
    /// A test that provokes a creation failure on purpose.
    pub expect_failure: bool,
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl Fixture {
    /// A viewer on `markdown` (written to `<tmp>/doc/a.md`), rendered until
    /// the WebView exists.
    pub fn open(markdown: &str) -> Fixture {
        let mut f = Fixture::open_without_waiting(markdown);
        f.until("WebView2 created", |f| {
            f.window.test_viewer_phase() == "ready"
        });
        f
    }

    /// The same setup as `open`, but nothing is pumped yet: the caller may
    /// arm a test seam before the first frame creates the WebView.
    pub fn open_without_waiting(markdown: &str) -> Fixture {
        let guard = WEBVIEW_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("doc")).unwrap();
        let doc = dir.path().join("doc").join("a.md");
        std::fs::write(&doc, markdown).unwrap();
        let window = Window::create_test_with_real_proc_shown().unwrap();
        let mut app = App::new_test_app_on(
            window,
            noriba_config::settings::SettingsState::default(),
            Vec::new(),
        )
        .unwrap();
        app.test_enable_viewer_webview(&dir.path().join("webview2"));
        let tid = app.test_seed_active_terminal();
        app.open_viewer(tid, doc);
        let h = install_handler_for_test(window, Runner::new(app));
        Fixture {
            h,
            window,
            dir,
            tid,
            expect_failure: false,
            _guard: guard,
        }
    }

    /// Paint, pump every message of this thread (WebView2 delivers its
    /// callbacks through its own windows), until `cond` or 30 s.
    pub fn until(&mut self, what: &str, mut cond: impl FnMut(&mut Fixture) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            self.h.send(WM_PAINT, 0, 0);
            self.h.pump_all();
            if cond(self) {
                return;
            }
            // No WebView2 Runtime (or a broken one) fails loudly, never skips.
            if let Some(msg) = self.window.test_viewer_failure()
                && !self.expect_failure
            {
                panic!("WebView2 failed while waiting for {what}: {msg}");
            }
            assert!(Instant::now() < deadline, "timed out waiting for: {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn app(&mut self) -> &mut App {
        self.h.handler_mut().app_mut()
    }
}

impl Fixture {
    /// Run `js` in the page and return its JSON result.
    pub fn eval(&mut self, js: &str) -> String {
        let id = self
            .window
            .test_viewer_eval_start(js)
            .expect("WebView ready");
        let mut out = None;
        self.until("script result", |f| {
            out = f.window.test_viewer_eval_result(id);
            out.is_some()
        });
        out.unwrap()
    }

    pub fn ready_page(&mut self) {
        self.until("page ready", |f| f.window.test_viewer_page_ready());
    }

    /// Wait until `js` (an expression) evaluates to `want` (JSON).
    pub fn until_eval(&mut self, js: &str, want: &str) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if self.eval(js) == want {
                return;
            }
            assert!(Instant::now() < deadline, "{js} never became {want}");
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        noriba_gui::window::shutdown_viewers();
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
    f.app().test_push_completion_toast(tid);
    f.h.send(WM_PAINT, 0, 0);
    let before = f.app().test_overlay_present_count().unwrap();
    f.h.send(WM_PAINT, 0, 0);
    assert!(f.app().test_overlay_present_count().unwrap() > before);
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
        f.app().test_viewer_platform_error().as_deref() == Some("WebView2 Runtime が必要です")
    });
    assert_eq!(f.window.test_viewer_phase(), "failed");
    f.until("header shows it", |f| {
        f.app().test_viewer_header_status().as_deref() == Some("WebView2 Runtime が必要です")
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
            == Some("ビューアを表示できません (WebView2 を作れませんでした)")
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
        f.app().test_viewer_platform_error().as_deref() == Some("表示できませんでした")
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
        Some("表示できませんでした")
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
        f.app().test_viewer_platform_error().as_deref() == Some("表示できませんでした")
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
        Some("表示できませんでした")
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
        f.app().test_viewer_platform_error().as_deref() == Some("表示できませんでした")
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
        f.app().test_viewer_platform_error().as_deref() == Some("表示できませんでした")
    });
    assert!(!f.app().viewer_focused(), "the viewer kept its focus");
    let focus = unsafe { GetFocus() };
    assert_eq!(focus, f.window.hwnd(), "keyboard focus was not handed back");
}
