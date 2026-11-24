//! #169 Task 13: the real browser WebView2 (visual hosting) in a real-proc
//! test window. Pages come from a `127.0.0.1` server and the profile lives in
//! a temp folder; the page is checked through its DOM (ExecuteScript), never
//! through pixels. One WebView host at a time per binary.
#![cfg(target_os = "windows")]

#[path = "support/browser_fixture.rs"]
mod fixture;
// Task 14: downloads and clear-data tests, then dialogs and guards.
#[path = "browser_windows/downloads.rs"]
mod downloads;
#[path = "browser_windows/guards.rs"]
mod guards;

use fixture::{Fixture, Route};
use noriba_gui::browser::event::BrowserCommand;
use noriba_gui::widget_id::WidgetId;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_LBUTTONUP};

const MK_LBUTTON: u32 = 1;

fn page(title: &str, body: &str) -> Route {
    Route::html(&format!(
        "<!doctype html><title>{title}</title><body>{body}</body>"
    ))
}

#[test]
fn a_page_opens_navigates_and_reports_url_title_and_history() {
    let mut f = Fixture::open(
        &[
            ("/a", page("Alpha", "<a id=l href='/b'>b</a>")),
            ("/b", page("Beta", "b")),
        ],
        "/a",
    );
    f.until("title Alpha", |f| f.page().title == "Alpha");
    assert!(!f.page().can_go_back);
    f.eval("document.getElementById('l').click(); 1");
    f.until_url("/b");
    f.until("title Beta", |f| f.page().title == "Beta");
    f.until("can go back", |f| f.page().can_go_back);
    let tid = f.tid;
    f.window.browser_command(tid, BrowserCommand::Back);
    f.until_url("/a");
    f.until("can go forward", |f| f.page().can_go_forward);
    f.window.browser_command(tid, BrowserCommand::Forward);
    f.until_url("/b");
    // The first load is not "loading" any more.
    f.until("loaded", |f| !f.page().loading);
}

#[test]
fn a_page_without_a_background_sits_on_white_not_the_theme() {
    let mut f = Fixture::open(&[("/n", page("N", "no background"))], "/n");
    f.until("title N", |f| f.page().title == "N");
    let bg = f.app().test_palette().terminal_bg;
    assert_ne!(
        (bg.r, bg.g, bg.b),
        (255, 255, 255),
        "the test theme must differ from white for this test to mean anything"
    );
    let tid = f.tid;
    // WebView2 paints its default background under a page that sets none.
    assert_eq!(
        f.window.test_browser_default_background(tid),
        Some((255, 255, 255)),
        "the base under the page follows the theme"
    );
    // A transparent body really shows that base: nothing paints over it.
    assert_eq!(
        f.eval("getComputedStyle(document.body).backgroundColor"),
        "\"rgba(0, 0, 0, 0)\""
    );
}

#[test]
fn target_blank_and_window_open_open_in_the_same_webview() {
    let mut f = Fixture::open(
        &[
            ("/a", page("A", "<a id=l target=_blank href='/b'>b</a>")),
            ("/b", page("B", "b")),
            ("/c", page("C", "c")),
        ],
        "/a",
    );
    f.until("title A", |f| f.page().title == "A");
    f.eval("document.getElementById('l').click(); 1");
    f.until_url("/b");
    f.eval("window.open('/c'); 1");
    f.until_url("/c");
    assert_eq!(
        f.window.test_browser_view_count(),
        1,
        "one WebView, no popup"
    );
}

const SCHEME_TEXT: &str = "Blocked a link that is not a web page";

/// Chromium refuses `file:`, `edge:` and `view-source:` from a web page on
/// its own; `ftp:` and `data:` reach the host's own checks, so those are the
/// ones that prove the guards. Every path is told apart by its notice: the
/// scheme text comes from the navigation handlers, the app text from the
/// external-app handler, so a removed cancel changes the text.
#[test]
fn file_and_custom_schemes_are_cancelled_at_top_level_redirect_and_iframe() {
    let mut f = Fixture::open(
        &[
            (
                "/s",
                page(
                    "S",
                    "<a id=f href='file:///C:/'>f</a><a id=t href='ftp://127.0.0.1/'>t</a>\
                     <a id=r href='/r'>r</a>",
                ),
            ),
            ("/r", Route::redirect("ftp://127.0.0.1/")),
        ],
        "/s",
    );
    f.until("title S", |f| f.page().title == "S");
    f.until("loaded", |f| !f.page().loading);
    let here = f.http.url("/s");
    let tid = f.tid;
    // Top level: file: never moves the page; ftp: is cancelled and says so.
    f.eval("document.getElementById('f').click(); 1");
    f.settle(400);
    assert_eq!(f.page().url, here);
    f.eval("document.getElementById('t').click(); 1");
    f.until("a blocked notice", |f| f.page().notice.is_some());
    assert_eq!(f.page().notice.as_deref(), Some(SCHEME_TEXT));
    assert_eq!(f.page().url, here);
    // Redirect: the server answers with a scheme the page may not go to.
    f.app().test_clear_browser_notice(tid);
    f.eval("document.getElementById('r').click(); 1");
    f.until("the redirect was asked for", |f| {
        f.http.hits().iter().any(|p| p == "/r")
    });
    f.until("the redirect was refused", |f| f.page().notice.is_some());
    assert_eq!(f.page().notice.as_deref(), Some(SCHEME_TEXT));
    assert_eq!(f.page().url, here, "a redirect moved the page");
    // Frames, one at a time so each notice belongs to its frame.
    for (what, html, probe) in [
        (
            "an iframe",
            "<iframe id=i1 src='ftp://127.0.0.1/'></iframe>",
            "document.getElementById('i1').contentWindow.location.href",
        ),
        (
            "a nested iframe",
            "<iframe id=i2 srcdoc=\"<iframe id=n src='ftp://127.0.0.1/'></iframe>\"></iframe>",
            "document.getElementById('i2').contentDocument.getElementById('n').contentWindow.location.href",
        ),
    ] {
        f.app().test_clear_browser_notice(tid);
        f.eval(&format!(
            "document.body.insertAdjacentHTML('beforeend', {html:?}); 1"
        ));
        f.until(&format!("a notice for {what}"), |f| {
            f.page().notice.is_some()
        });
        assert_eq!(f.page().notice.as_deref(), Some(SCHEME_TEXT), "{what}");
        f.until_eval(probe, "\"about:blank\"");
    }
    // A frame that Chromium refuses itself stays blank without a notice.
    f.eval(
        "document.body.insertAdjacentHTML('beforeend', \"<iframe id=i3 src='file:///C:/'></iframe>\"); 1",
    );
    f.until_eval(
        "document.getElementById('i3').contentWindow.location.href",
        "\"about:blank\"",
    );
}

/// `mailto:`, `ms-settings:` and `search-ms:` never launch anything: measured
/// in a real WebView, a link and an iframe reach the navigation handlers
/// first, which cancel them with the scheme text. `LaunchingExternalUriScheme`
/// (its own cancel, app text) is the second layer behind them: its cancel is
/// proven by the unit tests over fake args (`events_tests.rs`), and with the
/// navigation cancels removed (mutation) these same assertions see the app
/// text instead.
#[test]
fn external_app_schemes_never_launch() {
    let mut f = Fixture::open(
        &[(
            "/x",
            page(
                "X",
                "<a id=m href='mailto:a@example.com'>m</a>\
                 <a id=s href='ms-settings:'>s</a>\
                 <a id=q href='search-ms:query=x'>q</a>",
            ),
        )],
        "/x",
    );
    f.until("title X", |f| f.page().title == "X");
    f.until("loaded", |f| !f.page().loading);
    let here = f.http.url("/x");
    let tid = f.tid;
    for id in ["m", "s", "q"] {
        f.app().test_clear_browser_notice(tid);
        f.eval(&format!("document.getElementById('{id}').click(); 1"));
        f.until(&format!("a blocked notice for {id}"), |f| {
            f.page().notice.is_some()
        });
        assert_eq!(f.page().notice.as_deref(), Some(SCHEME_TEXT), "{id}");
        assert_eq!(f.page().url, here);
    }
    // Task 1 measured the launch from an iframe too.
    f.app().test_clear_browser_notice(tid);
    f.eval(
        "document.body.insertAdjacentHTML('beforeend', \"<iframe id=fr src='ms-settings:'></iframe>\"); 1",
    );
    f.until("a blocked notice for the iframe", |f| {
        f.page().notice.is_some()
    });
    assert_eq!(f.page().notice.as_deref(), Some(SCHEME_TEXT), "iframe");
    assert_eq!(f.page().url, here);
    assert!(
        f.window.test_opened_urls().is_empty(),
        "an external URL was handed to noriba's own opener"
    );
}

#[test]
fn the_page_has_no_channel_to_noriba() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.until("loaded", |f| !f.page().loading);
    let before = f.page();
    // WebView2 injects `chrome.webview` into every page; what matters is that
    // nothing on the host side listens or serves a host object.
    f.eval(
        "(() => { try { window.chrome.webview.postMessage('x');          window.chrome.webview.postMessage({a: 1}); } catch (e) {} })(); 1",
    );
    f.eval(
        "window.__h = null;          Promise.resolve().then(() => window.chrome.webview.hostObjects.noriba.anything())          .then(() => { window.__h = 'answered'; }, () => { window.__h = 'rejected'; }); 1",
    );
    f.until_eval("window.__h", "\"rejected\"");
    f.settle(300);
    assert_eq!(f.page(), before, "a page message reached the App");
    // The host never listens for a page's messages, serves its resources or
    // adds an object to its script (checked on the source: a handler cannot
    // be told from silence at run time).
    // And the guard that must be there is: the external-app cancel is
    // registered and answers through `on_external_uri`.
    let events = include_str!("../src/platform/windows/browser/events.rs");
    assert!(events.contains("add_LaunchingExternalUriScheme"));
    assert!(events.contains("on_external_uri(&args)"));
    // Every source file of the browser host and of what it shares (a future
    // handler in `guards.rs` or `downloads.rs` must not slip past the scan).
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/platform/windows");
    let mut scanned = Vec::new();
    for dir in ["browser", "webview_common"] {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                let file = std::fs::read_to_string(&path).unwrap();
                for forbidden in [
                    "add_WebMessageReceived",
                    "add_WebResourceRequested",
                    "AddWebResourceRequestedFilter",
                    "AddHostObjectToScript",
                    "PostWebMessage",
                ] {
                    assert!(
                        !file.contains(forbidden),
                        "{forbidden} is used in {}",
                        path.display()
                    );
                }
                scanned.push(path.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
    }
    // Positive control: the scan really saw the files it is about.
    for must in [
        "guards.rs",
        "downloads.rs",
        "dialogs.rs",
        "profile.rs",
        "host.rs",
        "visual.rs",
    ] {
        assert!(
            scanned.iter().any(|n| n == must),
            "{must} was not scanned: {scanned:?}"
        );
    }
    assert!(
        include_str!("../src/platform/windows/browser/view.rs")
            .contains("SetAreHostObjectsAllowed(false)")
    );
}

#[test]
fn viewer_resources_are_not_reachable_from_the_browser() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    let url = format!("{}index.html", noriba_viewer::shell::WINDOWS_ORIGIN);
    f.eval(&format!(
        "window.__r = null; fetch('{url}', {{mode: 'no-cors'}}).then(() => {{ window.__r = 'served'; }}, () => {{ window.__r = 'rejected'; }}); 1"
    ));
    f.until_eval("window.__r", "\"rejected\"");
}

#[test]
fn open_url_and_page_focus_calls_do_not_move_focus() {
    let mut f = Fixture::open(
        &[(
            "/p",
            page(
                "P",
                "<input id=i autofocus><script>\
                 setTimeout(() => { document.getElementById('i').focus(); document.body.focus(); window.focus(); }, 100);\
                 </script>",
            ),
        )],
        "/p",
    );
    let before = unsafe { GetFocus() };
    f.until("title P", |f| f.page().title == "P");
    f.settle(800);
    assert!(
        !f.app().test_browser_focused(),
        "the page took the keyboard"
    );
    assert_eq!(unsafe { GetFocus() }, before, "Win32 focus moved");
    // Opening another URL while the terminal has focus moves nothing either.
    f.http.route("/q", page("Q", "q"));
    f.open_url("/q");
    f.until_url("/q");
    f.settle(300);
    assert!(!f.app().test_browser_focused());
    assert_eq!(unsafe { GetFocus() }, before);
}

#[test]
fn an_unmarked_got_focus_is_handed_back_and_never_reaches_the_app() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.until("shown", |f| {
        f.window.test_browser_visible(f.tid) == Some(true)
    });
    let tid = f.tid;
    let before = unsafe { GetFocus() };
    let seen = f.window.test_browser_got_focus_count(tid);
    f.window.test_browser_move_focus_unannounced(tid);
    f.until("the page got focus", |f| {
        f.window.test_browser_got_focus_count(tid) > seen
    });
    f.settle(600);
    assert!(
        !f.app().test_browser_focused(),
        "an unmarked GotFocus was reported"
    );
    assert!(
        !f.window.test_browser_page_has_focus(tid),
        "the page was not handed back"
    );
    let now = unsafe { GetFocus() };
    assert!(
        now == before || now == f.window.hwnd(),
        "the page kept the keyboard ({now:?}, window {:?})",
        f.window.hwnd()
    );
}

#[test]
fn a_click_into_the_page_gives_it_focus_once() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.until("shown", |f| {
        f.window.test_browser_visible(f.tid) == Some(true)
    });
    // Let a frame declare the body rect, then press inside it.
    f.settle(200);
    let tid = f.tid;
    let (l, t, r, b) = f
        .app()
        .test_widget_rect_px(&WidgetId::BrowserBody(tid))
        .expect("the browser body was drawn");
    let (x, y) = ((l + r) / 2, (t + b) / 2);
    f.h.mouse(WM_LBUTTONDOWN, x, y, MK_LBUTTON);
    f.h.mouse(WM_LBUTTONUP, x, y, 0);
    f.until("the click focused the page", |f| {
        f.app().test_browser_focused()
    });
    // The press's mark went with the focus it was for (once, not forever).
    assert!(
        !f.window.test_browser_user_action_pending(tid),
        "the mark outlived the focus it was for"
    );
}

#[test]
fn debug_and_release_use_different_data_folders() {
    let real = noriba_gui::browser::browser_data_dir().expect("a local data folder");
    let viewer = noriba_gui::viewer::webview_data_dir().expect("a viewer data folder");
    assert_ne!(real, viewer);
    let existed = real.exists();
    let f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    // The test's profile is the temp folder it was given, nothing else.
    assert_eq!(
        f.window.test_browser_data_dir(),
        Some(f.dir.path().join("browser"))
    );
    assert!(f.dir.path().join("browser").exists());
    assert_eq!(real.exists(), existed, "a test touched the real profile");
}

#[test]
fn a_missing_required_interface_creates_no_browser_and_shows_the_update_text() {
    // Fail-closed for every entry of `REQUIRED`.
    for name in noriba_gui::window::BROWSER_REQUIRED_INTERFACES {
        let mut f = Fixture::open_without_waiting(&[("/p", page("P", "p"))], "/p");
        f.expect_failure = true;
        f.window.test_browser_fail_interface(name);
        let tid = f.tid;
        f.until(&format!("failure for {name}"), |f| {
            f.window.test_browser_phase(tid) == "failed"
        });
        assert_eq!(
            f.app().test_browser_platform_error().as_deref(),
            Some(noriba_gui::window::BROWSER_UPDATE_RUNTIME),
            "{name}"
        );
        assert_eq!(
            f.window.test_browser_view_count(),
            0,
            "{name}: a controller is left"
        );
    }
}

#[test]
fn a_failed_attach_leaves_no_browser_and_the_cleanup_is_the_browsers_own() {
    let mut f = Fixture::open_without_waiting(&[("/p", page("P", "p"))], "/p");
    f.expect_failure = true;
    f.window.test_fail_next_browser_attach();
    let tid = f.tid;
    f.until("failure", |f| f.window.test_browser_phase(tid) == "failed");
    assert_eq!(f.window.test_browser_view_count(), 0);
}

#[test]
fn closing_the_web_pane_closes_its_webview_and_shutdown_leaves_none() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    let tid = f.tid;
    assert_eq!(f.window.test_browser_view_count(), 1);
    f.app()
        .close_pane(tid, Some(noriba_viewer::protocol::Slot::Web));
    f.until("the view was closed", |f| {
        f.window.test_browser_view_count() == 0
    });
    // Opening again makes a fresh one.
    f.open_url("/p");
    f.until("a new view", |f| {
        f.window.test_browser_phase(tid) == "ready"
    });
    noriba_gui::window::shutdown_browsers();
    assert_eq!(f.window.test_browser_view_count(), 0);
}

#[test]
fn closing_the_terminal_closes_its_webview_and_shutdown_leaves_none() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    let tid = f.tid;
    assert_eq!(f.window.test_browser_view_count(), 1);
    f.app().close_terminal(tid);
    f.until("the view was closed", |f| {
        f.window.test_browser_view_count() == 0
    });
    assert!(f.app().test_browser_page(tid).is_none());
    noriba_gui::window::shutdown_browsers();
    assert_eq!(f.window.test_browser_view_count(), 0);
}

#[test]
fn closing_one_terminal_leaves_another_terminals_webview_intact() {
    let mut f = Fixture::open(&[("/a", page("A", "a")), ("/b", page("B", "b"))], "/a");
    f.until("title A", |f| f.page().title == "A");
    let tid = f.tid;
    let other = f.other;
    let url_b = noriba_viewer::web::WebUrl::parse(&f.http.url("/b")).unwrap();
    f.app().set_active_terminal(other);
    f.app().open_url_in_browser(other, url_b);
    f.until("title B", |f| {
        f.app()
            .test_browser_page(other)
            .is_some_and(|p| p.title == "B")
    });
    assert_eq!(f.window.test_browser_view_count(), 2);

    f.app().close_terminal(tid);
    f.until("one view remains", |f| {
        f.window.test_browser_view_count() == 1
    });
    assert!(f.app().test_browser_page(tid).is_none());
    let eval_id = f.window.test_browser_eval(other, "document.title");
    assert_ne!(eval_id, 0, "other terminal's WebView must remain ready");
    let mut title = None;
    f.until("other WebView script result", |f| {
        title = f.window.test_browser_eval_result(eval_id);
        title.is_some()
    });
    assert_eq!(title.as_deref(), Some("\"B\""));

    noriba_gui::window::shutdown_browsers();
    assert_eq!(f.window.test_browser_view_count(), 0);
}

#[test]
fn a_same_document_navigation_keeps_the_document() {
    let mut f = Fixture::open(&[("/p", page("P", "p")), ("/n", page("N", "n"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.until("loaded", |f| !f.page().loading);
    let seq = f.page().document_seq;
    f.eval("history.pushState({}, '', '/pushed'); location.hash = 'frag'; 1");
    f.until("the URL followed", |f| {
        f.page().url.ends_with("/pushed#frag")
    });
    assert_eq!(
        f.page().document_seq,
        seq,
        "a page reset the dialog mute and the download count by itself"
    );
    // A real navigation does start a document.
    f.eval("location.href = '/n'; 1");
    f.until_url("/n");
    assert!(f.page().document_seq > seq);
}

#[test]
fn a_browser_process_exit_drops_the_views_and_a_new_page_makes_them_again() {
    let mut f = Fixture::open(&[("/p", page("P", "p")), ("/q", page("Q", "q"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    let tid = f.tid;
    f.window.test_browser_process_failed(tid, true);
    f.until("no view left", |f| f.window.test_browser_view_count() == 0);
    f.settle(300);
    assert_eq!(
        f.window.test_browser_view_count(),
        0,
        "the dead page was made again by itself"
    );
    f.open_url("/q");
    f.until("a new view", |f| {
        f.window.test_browser_phase(tid) == "ready"
    });
    f.until_url("/q");
}

#[test]
fn a_marked_got_focus_is_reported_and_uses_up_its_mark() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.until("shown", |f| {
        f.window.test_browser_visible(f.tid) == Some(true)
    });
    f.settle(200);
    let tid = f.tid;
    // A forwarded press marks the focus that follows as the user's.
    f.window.test_browser_note_user_action(tid);
    let seen = f.window.test_browser_got_focus_count(tid);
    f.window.test_browser_move_focus_unannounced(tid);
    // The App may take the report and move on in the same pump, so the
    // report is noted whenever it is seen.
    let mut reported = false;
    f.until("the marked focus reached the App", |f| {
        reported |= f.app().test_browser_focused();
        f.window.test_browser_got_focus_count(tid) > seen && reported
    });
    // The mark is used up by the focus it was for.
    assert!(
        !f.window.test_browser_user_action_pending(tid),
        "the mark outlived the focus it was for"
    );
}

/// A click's `GotFocus` reaches the host before the App has drawn the frame
/// that declares `focus: true`: the declaration still in hand is the old
/// `false` one, and it must not take the keyboard back from the page.
#[test]
fn a_marked_got_focus_keeps_the_keyboard_until_the_app_declares_again() {
    let mut f = Fixture::open(&[("/p", page("P", "<input id=i>p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.until("shown", |f| {
        f.window.test_browser_visible(f.tid) == Some(true)
    });
    f.settle(200);
    let tid = f.tid;
    f.window.test_browser_note_user_action(tid);
    let seen = f.window.test_browser_got_focus_count(tid);
    f.window.test_browser_move_focus_unannounced(tid);
    f.until("the page got focus", |f| {
        f.window.test_browser_got_focus_count(tid) > seen
    });
    f.settle(600);
    assert!(
        f.app().test_browser_focused(),
        "the App lost the page's focus"
    );
    assert!(
        f.window.test_browser_page_has_focus(tid),
        "the page lost real focus"
    );
    assert_ne!(
        unsafe { GetFocus() },
        f.window.hwnd(),
        "the window took the keyboard back"
    );
    // A later `focus: false` (a click on the terminal) still takes it back.
    f.app().set_browser_focused(false);
    f.until("the window took the keyboard back", |f| {
        !f.window.test_browser_page_has_focus(tid) && unsafe { GetFocus() } == f.window.hwnd()
    });
}

/// A top-level `blob:` page is something Chromium lets a page navigate to,
/// so only the host's own check keeps it out.
#[test]
fn a_blob_page_never_replaces_the_page() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.until("loaded", |f| !f.page().loading);
    let here = f.http.url("/p");
    f.eval(
        "location.href = URL.createObjectURL(new Blob(['<title>B</title>b'], {type: 'text/html'})); 1",
    );
    f.until("a blocked notice", |f| f.page().notice.is_some());
    f.settle(300);
    assert_eq!(f.page().url, here);
    assert_eq!(f.eval("document.title"), "\"P\"");
}

#[test]
fn closing_a_page_that_has_focus_hands_focus_back_to_the_window() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.until("shown", |f| {
        f.window.test_browser_visible(f.tid) == Some(true)
    });
    f.settle(200);
    let tid = f.tid;
    // Click into the page, so it holds real focus.
    let (l, t, r, b) = f
        .app()
        .test_widget_rect_px(&WidgetId::BrowserBody(tid))
        .expect("the browser body was drawn");
    let (x, y) = ((l + r) / 2, (t + b) / 2);
    f.h.mouse(WM_LBUTTONDOWN, x, y, MK_LBUTTON);
    f.h.mouse(WM_LBUTTONUP, x, y, 0);
    f.until("the page holds focus", |f| {
        f.app().test_browser_focused() && f.window.test_browser_page_has_focus(tid)
    });
    let handbacks = f.window.test_browser_focus_handbacks();
    f.app()
        .close_pane(tid, Some(noriba_viewer::protocol::Slot::Web));
    f.until("the view was closed", |f| {
        f.window.test_browser_view_count() == 0
    });
    f.settle(200);
    assert!(
        f.window.test_browser_focus_handbacks() > handbacks,
        "focus was not handed back before the page closed"
    );
    assert_eq!(
        unsafe { GetFocus() },
        f.window.hwnd(),
        "focus was left on the closed page"
    );
}

#[test]
fn closing_a_page_while_its_view_is_being_made_leaves_no_view() {
    let mut f = Fixture::open_without_waiting(&[("/p", page("P", "p"))], "/p");
    let tid = f.tid;
    f.until("the view is being made", |f| {
        f.window.test_browser_phase(tid) == "creating"
    });
    f.window.browser_command(tid, BrowserCommand::Close);
    // Long enough for the environment and the controller to arrive.
    f.settle(4000);
    assert_eq!(f.window.test_browser_view_count(), 0, "a hidden live page");
    assert_ne!(f.window.test_browser_phase(tid), "ready");
    assert!(f.http.hits().is_empty(), "the closed page was loaded");
}

#[test]
fn a_navigation_that_does_not_commit_restores_the_real_address() {
    use noriba_gui::browser::state::Security;
    let none = Route {
        status: 204,
        headers: Vec::new(),
        body: Vec::new(),
    };
    let mut f = Fixture::open(&[("/a", page("A", "a")), ("/none", none)], "/a");
    f.until("title A", |f| f.page().title == "A");
    f.until("loaded", |f| !f.page().loading);
    let here = f.http.url("/a");
    let tid = f.tid;
    f.open_url("/none");
    // Right after the open the target is only pending: the page that shows
    // is still the old one, with no lock.
    {
        let s = f.app().state().browser.get(tid).unwrap();
        assert!(s.pending.is_some());
        assert_eq!(s.security, Security::Other);
        assert_eq!(s.url.as_str(), here);
    }
    f.until("the request was made", |f| {
        f.http.hits().iter().any(|p| p == "/none")
    });
    // A 204 never commits: NavigationCompleted reports the real Source.
    f.until("the real address came back", |f| {
        f.app()
            .state()
            .browser
            .get(tid)
            .is_some_and(|s| s.pending.is_none())
    });
    let s = f.app().state().browser.get(tid).unwrap();
    assert_eq!(s.url.as_str(), here);
    assert_eq!(s.security, Security::Http, "the old page's own lock state");
}

#[test]
fn a_close_and_a_reopen_that_reach_one_apply_leave_the_new_page_alive() {
    let mut f = Fixture::open(&[("/p", page("P", "p")), ("/q", page("Q", "q"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    let tid = f.tid;
    // A running handler defers the host's `apply`: the Close and the re-open
    // that follows it reach the same one.
    f.window.test_browser_hold_flushes();
    f.app()
        .close_pane(tid, Some(noriba_viewer::protocol::Slot::Web));
    f.open_url("/q");
    // A frame declares the re-open (a newer generation) before the apply.
    f.settle(300);
    f.window.test_browser_release_flushes();
    f.until("the re-opened page loads", |f| {
        f.http.hits().iter().any(|p| p == "/q")
    });
    assert_eq!(
        f.window.test_browser_view_count(),
        1,
        "no view for the re-open"
    );
}

#[test]
fn opening_twice_and_closing_while_the_view_is_being_made_leaves_no_view() {
    let mut f =
        Fixture::open_without_waiting(&[("/p", page("P", "p")), ("/q", page("Q", "q"))], "/p");
    let tid = f.tid;
    f.until("the view is being made", |f| {
        f.window.test_browser_phase(tid) == "creating"
    });
    // A second open is declared before the first controller arrives, then
    // the pane is closed in the same breath.
    f.open_url("/q");
    f.settle(100);
    f.app()
        .close_pane(tid, Some(noriba_viewer::protocol::Slot::Web));
    f.settle(4000);
    assert_eq!(f.window.test_browser_view_count(), 0, "a hidden live page");
    assert!(f.http.hits().is_empty(), "a closed page was loaded");
}
