//! #169 Task 14: script dialogs, the context menu, permissions and the other
//! guards in the real browser WebView2 (see `browser_windows.rs`).
use super::fixture::{Fixture, Route};
use noriba_gui::browser::event::{BrowserCommand, DialogAnswer};
use noriba_gui::state::modal::ModalForm;

fn page(title: &str, body: &str) -> Route {
    Route::html(&format!(
        "<!doctype html><title>{title}</title><body>{body}</body>"
    ))
}

#[test]
fn hidden_page_dialogs_are_answered_automatically_and_visible_ones_wait_for_the_app() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    let (tid, other, window) = (f.tid, f.other, f.window);
    // The page goes to the background (another terminal is in front).
    f.app().set_active_terminal(other);
    f.settle(400);
    // A confirm() of a page nobody sees returns false at once.
    assert_eq!(f.eval("confirm('hidden?')"), "false");
    assert!(window.test_browser_pending_dialogs().is_empty());
    assert_eq!(f.eval("alert('hidden'); 'done'"), "\"done\"");

    // Back in front: the dialog is held for the App.
    f.app().set_active_terminal(tid);
    f.settle(400);
    f.eval(
        "window.__done = 0; window.__t0 = performance.now();          setTimeout(() => { alert('hello'); window.__t1 = performance.now(); window.__done = 1; }, 0); 1",
    );
    f.until("the dialog is held", |f| {
        !f.window.test_browser_pending_dialogs().is_empty()
    });
    f.settle(200);
    match f.app().state().modal_stack.last().map(|m| &m.form) {
        Some(ModalForm::BrowserDialog {
            domain, message, ..
        }) => {
            assert_eq!(domain, "127.0.0.1");
            assert_eq!(message, "hello");
        }
        other => panic!("no dialog modal: {:?}", other.map(ModalForm::kind_name)),
    }
    // The page is blocked in alert(): nothing can be asked of it until the
    // App answers (below), and the time it waited shows it really waited.
    f.settle(300);
    let request = window.test_browser_pending_dialogs()[0];
    window.browser_command(
        tid,
        BrowserCommand::AnswerDialog {
            request,
            answer: DialogAnswer::Ok,
        },
    );
    f.until_eval("window.__done", "1");
    let waited: f64 = f.eval("window.__t1 - window.__t0").parse().unwrap();
    assert!(
        waited >= 250.0,
        "the alert returned before the App answered ({waited} ms)"
    );
    f.app().test_pop_modal();

    // A prompt hands the typed text back.
    f.eval("window.__p = 'none'; setTimeout(() => { window.__p = prompt('q', 'd'); }, 0); 1");
    f.until("the prompt is held", |f| {
        !f.window.test_browser_pending_dialogs().is_empty()
    });
    let request = window.test_browser_pending_dialogs()[0];
    window.browser_command(
        tid,
        BrowserCommand::AnswerDialog {
            request,
            answer: DialogAnswer::Text("typed".into()),
        },
    );
    f.until_eval("window.__p", "\"typed\"");
    f.app().test_pop_modal();

    // Closing the page completes a held dialog: no script stays blocked.
    f.eval("window.__c = 'waiting'; setTimeout(() => { window.__c = confirm('again?'); }, 0); 1");
    f.until("the confirm is held", |f| {
        !f.window.test_browser_pending_dialogs().is_empty()
    });
    f.app()
        .close_pane(tid, Some(noriba_viewer::protocol::Slot::Web));
    f.until("the view was closed", |f| {
        f.window.test_browser_view_count() == 0
    });
    assert!(
        window.test_browser_pending_dialogs().is_empty(),
        "a held dialog outlived its view"
    );
}

#[test]
fn the_context_menu_has_only_the_allowed_items() {
    let mut f = Fixture::open(
        &[(
            "/p",
            page(
                "P",
                "<style>a{display:block;height:60px}</style><a id=l href='/p'>link</a>",
            ),
        )],
        "/p",
    );
    f.until("title P", |f| f.page().title == "P");
    f.window.test_browser_record_menus();
    f.right_click_element("l");
    f.until("a menu was requested", |f| {
        !f.window.test_browser_recorded_menus().is_empty()
    });
    let (before, kept) = f.window.test_browser_recorded_menus().remove(0);
    let allowed = [
        "cut",
        "copy",
        "paste",
        "selectAll",
        "copyLinkLocation",
        "copyImage",
        "back",
        "forward",
        "reload",
    ];
    assert!(
        before.iter().any(|n| !allowed.contains(&n.as_str())),
        "the page's menu had nothing to remove: {before:?}"
    );
    assert!(
        kept.iter().all(|n| allowed.contains(&n.as_str())),
        "a menu item survived: {kept:?}"
    );
    assert!(kept.contains(&"copyLinkLocation".to_string()), "{kept:?}");
}

#[test]
fn permission_requests_are_denied() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.eval(
        "window.__r = {}; \
         Notification.requestPermission().then(r => { window.__r.n = r; }); \
         navigator.geolocation.getCurrentPosition(() => { window.__r.g = 'granted'; }, e => { window.__r.g = e.code; }); \
         navigator.mediaDevices.getUserMedia({ video: true }).then(() => { window.__r.m = 'granted'; }, e => { window.__r.m = e.name; }); 1",
    );
    f.until_eval(
        "JSON.stringify([window.__r.n, window.__r.g, window.__r.m])",
        "\"[\\\"denied\\\",1,\\\"NotAllowedError\\\"]\"",
    );
    // The host's own handler refused (and said so): without it WebView2
    // would have asked.
    f.until("a blocked notice", |f| f.page().notice.is_some());
    assert_eq!(
        f.page().notice.as_deref(),
        Some("Blocked a permission request")
    );
}

#[test]
fn basic_auth_is_cancelled() {
    let mut f = Fixture::open(
        &[
            ("/p", page("P", "p")),
            (
                "/auth",
                Route {
                    status: 401,
                    headers: vec![
                        ("WWW-Authenticate".into(), "Basic realm=\"x\"".into()),
                        ("Content-Type".into(), "text/html".into()),
                    ],
                    body: b"<title>401</title>unauthorized".to_vec(),
                },
            ),
        ],
        "/p",
    );
    f.until("title P", |f| f.page().title == "P");
    f.open_url("/auth");
    // No credential prompt: the page settles on the 401 body.
    f.until("the 401 page", |f| f.page().title == "401");
    f.until("loaded", |f| !f.page().loading);
    assert!(f.eval("document.body.innerText").contains("unauthorized"));
}

#[test]
fn a_file_dropped_on_the_page_is_not_delivered() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    let tid = f.tid;
    assert_eq!(f.window.test_browser_allow_external_drop(tid), Some(false));
}

/// Every way a view goes away (the pane closes, the browser process dies, the
/// app shuts down) completes the dialog it still holds.
#[test]
fn a_held_dialog_is_completed_when_the_browser_process_exits_or_the_app_shuts_down() {
    for how in ["process exit", "shutdown"] {
        let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
        f.until("title P", |f| f.page().title == "P");
        let (tid, window) = (f.tid, f.window);
        f.eval("setTimeout(() => { confirm('held?'); }, 0); 1");
        f.until("the confirm is held", |f| {
            !f.window.test_browser_pending_dialogs().is_empty()
        });
        // A held download too (the App is not asked to answer it here).
        let dl = f.dir.path().join("dl");
        f.window.test_set_download_dir(&dl);
        f.http.route(
            "/dl",
            Route {
                status: 200,
                headers: vec![
                    ("Content-Type".into(), "application/octet-stream".into()),
                    (
                        "Content-Disposition".into(),
                        "attachment; filename=\"x.exe\"".into(),
                    ),
                ],
                body: b"MZ".to_vec(),
            },
        );
        window.browser_command(
            tid,
            BrowserCommand::AnswerDialog {
                request: window.test_browser_pending_dialogs()[0],
                answer: DialogAnswer::Cancel,
            },
        );
        f.until("the confirm is answered", |f| {
            f.window.test_browser_pending_dialogs().is_empty()
        });
        f.eval("location.href = '/dl'; 1");
        f.until("the download is held", |f| {
            !f.window.test_browser_pending_downloads().is_empty()
        });
        f.eval("setTimeout(() => { confirm('held?'); }, 0); 1");
        f.until("the confirm is held again", |f| {
            !f.window.test_browser_pending_dialogs().is_empty()
        });
        if how == "process exit" {
            window.test_browser_process_failed(tid, true);
            f.until("no view left", |f| f.window.test_browser_view_count() == 0);
        } else {
            noriba_gui::window::shutdown_browsers();
        }
        assert!(
            window.test_browser_pending_dialogs().is_empty(),
            "{how}: a held dialog outlived its view"
        );
        assert!(
            window.test_browser_pending_downloads().is_empty(),
            "{how}: a held download outlived its view"
        );
        assert!(!dl.exists() || std::fs::read_dir(&dl).unwrap().next().is_none());
    }
}

/// A frame with one link that wants a new window, on the origin of the page.
fn open_same_origin_frame(f: &mut Fixture) {
    f.eval(
        "const fr = document.createElement('iframe'); fr.id = 'fr';          fr.src = location.origin + '/frame'; document.body.appendChild(fr); 1",
    );
    f.until("the frame loaded", |f| {
        f.http.hits().iter().any(|p| p == "/frame")
    });
    f.settle(500);
}

/// The policy itself (user gesture and the page's own origin) is unit-tested
/// in `events_tests.rs`; this proves the handler reads the asking frame's
/// source correctly in the real runtime: a same-origin frame is accepted. A
/// cross-origin frame cannot be driven here (a script cannot reach into it
/// and a forwarded click did not reach an iframe in this harness).
#[test]
fn a_popup_asked_by_a_same_origin_frame_still_opens_in_the_page() {
    let mut f = Fixture::open(
        &[
            ("/top", page("Top", "top")),
            (
                "/frame",
                Route::html("<!doctype html><a id=l target=_blank href='/dest'>go</a>"),
            ),
            ("/dest", page("Dest", "dest")),
        ],
        "/top",
    );
    f.until("title Top", |f| f.page().title == "Top");
    f.until("loaded", |f| !f.page().loading);
    open_same_origin_frame(&mut f);
    f.eval("document.getElementById('fr').contentDocument.getElementById('l').click(); 1");
    f.until_url("/dest");
}

/// Probe (spec §4 [downloads]): the File System Access pickers would let a
/// page write a file wherever the user points a Save dialog, outside the
/// download rules. They must not exist (the environment switches the API
/// off), while the Origin Private File System that web apps use
/// (`navigator.storage.getDirectory`, no picker, no user-visible path) stays.
/// The other route, a drag-out of `DownloadURL` data, needs the OS drag loop:
/// it is UNVERIFIED (turning external drops off does not cover a drag that
/// starts in the page).
#[test]
fn the_file_system_access_pickers_do_not_exist() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    assert_eq!(
        f.eval(
            "[typeof window.showSaveFilePicker, typeof window.showOpenFilePicker,              typeof window.showDirectoryPicker, window.isSecureContext].join()"
        ),
        "\"undefined,undefined,undefined,true\"",
        "a secure context, yet no picker"
    );
    assert_eq!(
        f.eval("typeof navigator.storage.getDirectory"),
        "\"function\"",
        "the flags took the Origin Private File System away too"
    );
}
