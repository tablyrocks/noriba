//! #169: the guards of the browser page (spec §4): where it may navigate,
//! that it has no channel to noriba, what it is refused, its dialogs, its
//! context menu, its data store and its user agent.

use super::browser::{HttpFixture, Route, SlowServer, Web, page};
use super::browser_focus::click_page;
use noriba_gui::browser::event::{BrowserCommand, DialogAnswer};
use noriba_gui::browser::{BROWSER_STORE_DEBUG, BROWSER_STORE_RELEASE};
use noriba_gui::platform::macos::browser as host;
use noriba_gui::platform::macos::side_effects::{self, SideEffect};
use noriba_gui::state::modal::ModalForm;

use std::cell::Cell;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, msg_send};
use objc2_foundation::{
    NSString, NSURLAuthenticationChallenge, NSURLProtectionSpace,
    NSURLSessionAuthChallengeDisposition as Disposition,
};
use objc2_web_kit::{WKMediaCaptureType, WKPermissionDecision};

const NOT_A_PAGE: &str = "Blocked a link that is not a web page";
const ANOTHER_APP: &str = "Blocked a request to open another app";

fn clear_notice(w: &Web) {
    let tid = w.tid;
    w.h.with_app(|a| a.test_clear_browser_notice(tid));
}

pub fn target_blank_and_window_open_open_in_the_same_webview() {
    let w = Web::open(
        &[
            ("/a", page("A", "<a id=t target=_blank href='/b'>b</a>")),
            ("/b", page("B", "b")),
            ("/c", page("C", "c")),
        ],
        "/a",
    );
    w.until_url("/a");
    w.eval("document.getElementById('t').click(); 1");
    w.until_url("/b");
    assert_eq!(w.services().test_browser_page_count(), 1);
    assert_eq!(w.h.main.container.subviews().count(), 2, "no second view");
    assert!(w.page().can_go_back, "it opened in this view's history");

    w.eval("window.open('/c'); 1");
    w.until_url("/c");
    assert_eq!(w.h.main.container.subviews().count(), 2, "no second view");

    // A blank popup does not wipe the page; a refused one is reported.
    w.eval("window.open('about:blank'); 1");
    w.settle(300);
    assert_eq!(w.eval("document.title"), "\"C\"");
    w.eval("window.open('file:///etc/passwd'); 1");
    w.until_notice(NOT_A_PAGE);
    assert_eq!(w.eval("document.title"), "\"C\"");
}

/// A frame that fills the page, so a press in the page lands in it.
fn full_frame(src: &str) -> String {
    format!(
        "<iframe style='position:fixed;inset:0;width:100%;height:100%;border:0' \
         src='{src}'></iframe>\
         <script>addEventListener('message', e => {{ window.__said = e.data; }});</script>"
    )
}

/// A page that asks for a window showing `target` when it is pressed, and
/// tells its parent that it did.
fn opens_on_press(target: &str) -> Route {
    page(
        "F",
        &format!(
            "<div style='position:fixed;inset:0' onclick=\"window.open('{target}'); \
             parent.postMessage('pressed', '*')\"></div>"
        ),
    )
}

pub fn a_window_opens_only_for_a_press_and_never_for_a_frame_of_another_origin() {
    let w = Web::open(&[("/a", page("A", "a")), ("/c", page("C", "c"))], "/a");
    w.until_url("/a");
    let c = w.http.url("/c");
    // Another origin: the same address on another port.
    let other = HttpFixture::start();

    // A timer of the page itself: no press, no window.
    w.http.route(
        "/timer",
        page(
            "T",
            &format!(
                "<script>setTimeout(() => {{ window.__opened = String(window.open('{c}')); }}, 200);\
                 </script>"
            ),
        ),
    );
    w.eval("location.href = '/timer'; 1");
    w.until_url("/timer");
    w.until_eval("window.__opened", "\"null\"");
    w.settle(300);
    assert_eq!(w.page().url, w.http.url("/timer"));

    // A timer in a frame of another origin: the page stays as well.
    other.route(
        "/timer-frame",
        page(
            "F",
            &format!(
                "<script>setTimeout(() => {{ window.open('{c}'); \
                 parent.postMessage('asked', '*'); }}, 200);</script>"
            ),
        ),
    );
    w.http
        .route("/host", page("H", &full_frame(&other.url("/timer-frame"))));
    w.eval("location.href = '/host'; 1");
    w.until_url("/host");
    w.until_eval("window.__said", "\"asked\"");
    w.settle(300);
    assert_eq!(w.page().url, w.http.url("/host"));
    assert_eq!(w.eval("document.title"), "\"H\"");

    // Even a press inside a frame of another origin opens nothing.
    other.route("/press-frame", opens_on_press(&c));
    w.http.route(
        "/host2",
        page("H2", &full_frame(&other.url("/press-frame"))),
    );
    w.eval("location.href = '/host2'; 1");
    w.until_url("/host2");
    click_page(&w);
    w.until_eval("window.__said", "\"pressed\"");
    w.settle(300);
    assert_eq!(w.page().url, w.http.url("/host2"));
    assert_eq!(w.eval("document.title"), "\"H2\"");
    assert_eq!(w.h.main.container.subviews().count(), 2, "no second view");

    // A link and a form that ask for a new window, used by a script
    // without any press: in the page itself and in a frame of its own
    // origin (where the origin rule has nothing against it) the page
    // stays, because nothing opens a window without a press.
    let scripted = |said: &str| {
        format!(
            "<a id=l target=_blank href='{c}'>c</a>\
             <form id=f target=_blank action='{c}'></form>\
             <script>setTimeout(() => {{ document.getElementById('l').click(); \
             document.getElementById('f').submit(); {said} }}, 200);</script>"
        )
    };
    w.http.route(
        "/scripted",
        page("S", &scripted("window.__said = 'scripted';")),
    );
    w.eval("location.href = '/scripted'; 1");
    w.until_url("/scripted");
    w.until_eval("window.__said", "\"scripted\"");
    w.settle(500);
    assert_eq!(w.page().url, w.http.url("/scripted"));
    assert_eq!(w.eval("document.title"), "\"S\"");
    w.http.route(
        "/script-frame",
        page("F", &scripted("parent.postMessage('scripted', '*');")),
    );
    w.http.route(
        "/host4",
        page("H4", &full_frame(&w.http.url("/script-frame"))),
    );
    w.eval("location.href = '/host4'; 1");
    w.until_url("/host4");
    w.until_eval("window.__said", "\"scripted\"");
    w.settle(500);
    assert_eq!(w.page().url, w.http.url("/host4"));
    assert_eq!(w.eval("document.title"), "\"H4\"");
    assert_eq!(w.h.main.container.subviews().count(), 2, "no second view");
    assert!(
        !w.http.hits().iter().any(|h| h == "/c"),
        "a window opened without a press: {:?}",
        w.http.hits()
    );

    // The origin a frame is compared with is the one of the document
    // shown, not of a load on its way: while the page is going to the
    // frame's own origin (and never arrives), a press in that frame still
    // opens nothing.
    let slow = SlowServer::start(&format!(
        "<div style='position:fixed;inset:0' onclick=\"window.open('{c}'); \
         parent.postMessage('pressed', '*')\"></div>"
    ));
    w.http
        .route("/host5", page("H5", &full_frame(&slow.url("/frame"))));
    w.eval("location.href = '/host5'; 1");
    w.until_url("/host5");
    w.until("the frame is there", |_| slow.hits("/frame") == 1);
    w.eval(&format!("location.href = '{}'; 1", slow.url("/slow")));
    w.until("the page is on its way", |_| slow.hits("/slow") == 1);
    w.settle(300);
    click_page(&w);
    w.settle(700);
    assert_eq!(w.eval("document.title"), "\"H5\"", "the page was replaced");
    assert!(
        !w.http.hits().iter().any(|h| h == "/c"),
        "no frame of another origin got its window: {:?}",
        w.http.hits()
    );
    w.eval("window.stop(); 1");

    // A press in a frame of the page's own origin opens in this view.
    w.http.route("/own-frame", opens_on_press(&c));
    w.http
        .route("/host3", page("H3", &full_frame(&w.http.url("/own-frame"))));
    w.eval("location.href = '/host3'; 1");
    w.until_url("/host3");
    click_page(&w);
    w.until_url("/c");
    assert_eq!(w.h.main.container.subviews().count(), 2, "no second view");
}

pub fn file_and_custom_schemes_are_cancelled_at_top_level_redirect_and_iframe() {
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            ("/to-file", Route::redirect("file:///etc/passwd")),
            ("/to-app", Route::redirect("noriba-test-app://x")),
        ],
        "/a",
    );
    w.until_url("/a");
    let seq = w.page().document_seq;
    // `None`: WebKit itself refuses a web page's link to a local file before
    // any policy is asked (nothing to report); every other refusal is
    // noriba's own and is told to the user.
    for (js, notice) in [
        ("location.href = 'file:///etc/passwd'; 1", None),
        (
            "location.href = 'data:text/html,<p>x</p>'; 1",
            Some(NOT_A_PAGE),
        ),
        (
            "location.href = 'noriba-test-app://x'; 1",
            Some(ANOTHER_APP),
        ),
        ("location.href = '/to-app'; 1", Some(ANOTHER_APP)),
        (
            "{ const f = document.createElement('iframe'); f.src = 'file:///etc/passwd'; \
             document.body.appendChild(f); } 1",
            None,
        ),
        (
            "{ const f = document.createElement('iframe'); f.src = 'noriba-test-app://x'; \
             document.body.appendChild(f); } 1",
            Some(ANOTHER_APP),
        ),
    ] {
        clear_notice(&w);
        w.eval(js);
        match notice {
            Some(notice) => w.until_notice(notice),
            None => {
                w.settle(500);
                assert_eq!(w.page().notice, None, "{js}");
            }
        }
        assert_eq!(w.eval("document.title"), "\"A\"", "{js}");
        assert_eq!(w.page().url, w.http.url("/a"), "{js}");
    }
    // A redirect to a local file never shows it (WebKit's loader refuses
    // it before any policy is asked).
    w.eval("location.href = '/to-file'; 1");
    w.settle(500);
    assert_eq!(w.eval("document.title"), "\"A\"");
    assert_eq!(w.page().url, w.http.url("/a"));
    assert_eq!(w.page().document_seq, seq, "no document was started");

    // A frame may hold content the page made itself: no notice.
    clear_notice(&w);
    w.eval(
        "{ const f = document.createElement('iframe'); f.id = 'ok'; \
         f.src = 'data:text/html,<p id=p>framed</p>'; document.body.appendChild(f); } 1",
    );
    w.settle(500);
    assert_eq!(w.page().notice, None);
}

pub fn external_app_schemes_never_launch() {
    let w = Web::open(
        &[(
            "/a",
            page(
                "A",
                "<a id=m href='mailto:someone@example.com'>mail</a>\
                 <a id=t href='tel:+15550100'>tel</a>",
            ),
        )],
        "/a",
    );
    w.until_url("/a");
    side_effects::take_for_test();
    for js in [
        "document.getElementById('m').click(); 1",
        "document.getElementById('t').click(); 1",
        "location.href = 'x-apple.systempreferences:com.apple.preference.security'; 1",
        "{ const f = document.createElement('iframe'); f.src = 'mailto:a@example.com'; \
         document.body.appendChild(f); } 1",
        "window.open('facetime:someone@example.com'); 1",
    ] {
        clear_notice(&w);
        w.eval(js);
        w.until_notice(ANOTHER_APP);
    }
    w.settle(300);
    let opened: Vec<SideEffect> = side_effects::take_for_test()
        .into_iter()
        .filter(|e| {
            matches!(
                e,
                SideEffect::OpenUrl(_) | SideEffect::OpenPath(_) | SideEffect::OpenFolder(_)
            )
        })
        .collect();
    assert!(opened.is_empty(), "the OS was asked to open {opened:?}");
    assert_eq!(w.page().url, w.http.url("/a"));
}

pub fn the_page_has_no_message_handlers() {
    let w = Web::open(&[("/a", page("A", "a"))], "/a");
    w.until_url("/a");
    assert_eq!(
        w.eval("typeof window.webkit?.messageHandlers?.noriba"),
        "\"undefined\""
    );
    // Posting to the viewer's handler name reaches nothing.
    assert_eq!(
        w.eval(
            "(() => { try { window.webkit.messageHandlers.noriba.postMessage('x'); return 'sent'; } \
             catch (e) { return 'no handler'; } })()"
        ),
        "\"no handler\""
    );
    // SAFETY: main thread; plain getters of a live web view.
    let web = w.services().test_browser_page(w.tid).unwrap();
    let scripts = unsafe { web.configuration().userContentController().userScripts() };
    assert_eq!(scripts.count(), 0, "noriba injects no script into pages");
}

pub fn viewer_scheme_is_not_reachable() {
    let w = Web::open(&[("/a", page("A", "a"))], "/a");
    w.until_url("/a");
    w.eval(
        "window.__f = 'pending'; fetch('noriba-viewer://app/index.html')\
         .then(() => { window.__f = 'reached'; }, () => { window.__f = 'rejected'; }); 1",
    );
    w.until_eval("window.__f", "\"rejected\"");
    w.eval(
        "window.__i = 'pending'; { const i = new Image(); \
         i.onload = () => { window.__i = 'loaded'; }; i.onerror = () => { window.__i = 'error'; }; \
         i.src = 'noriba-viewer://app/viewer.css'; } 1",
    );
    w.until_eval("window.__i", "\"error\"");
    // Navigating there is refused like any other non-web scheme.
    w.eval("location.href = 'noriba-viewer://app/index.html'; 1");
    w.until_notice(ANOTHER_APP);
    assert_eq!(w.eval("document.title"), "\"A\"");
    // SAFETY: main thread; a plain getter of a live web view.
    let web = w.services().test_browser_page(w.tid).unwrap();
    let handler = unsafe {
        web.configuration()
            .urlSchemeHandlerForURLScheme(&objc2_foundation::NSString::from_str("noriba-viewer"))
    };
    assert!(handler.is_none(), "the browser registers no scheme handler");
}

pub fn media_permission_and_basic_auth_are_refused() {
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            (
                "/auth",
                Route {
                    status: 401,
                    headers: vec![
                        ("WWW-Authenticate".into(), "Basic realm=\"noriba\"".into()),
                        ("Content-Type".into(), "text/html".into()),
                    ],
                    body: b"<title>Denied</title>denied".to_vec(),
                },
            ),
        ],
        "/a",
    );
    w.until_url("/a");
    // Camera / microphone: refused without asking, and the user is told.
    // (This WebKit exposes no `navigator.mediaDevices` to a page of an
    // unbundled test binary, so the delegate is asked the way WebKit asks.)
    let web = w.services().test_browser_page(w.tid).unwrap();
    // SAFETY: main thread; a plain getter of a live web view.
    let delegate = unsafe { web.UIDelegate() }.expect("a UI delegate");
    for kind in [
        WKMediaCaptureType::Camera,
        WKMediaCaptureType::Microphone,
        WKMediaCaptureType::CameraAndMicrophone,
    ] {
        clear_notice(&w);
        let decided: Rc<Cell<Option<WKPermissionDecision>>> = Rc::default();
        let sink = decided.clone();
        let block = RcBlock::new(move |d: WKPermissionDecision| sink.set(Some(d)));
        // The origin and the frame are not read by the delegate.
        let unused: &AnyObject = web.as_ref();
        // SAFETY: the selector's signature (object, object, object, enum,
        // block); the delegate calls the block once and keeps nothing.
        let () = unsafe {
            msg_send![
                &*delegate,
                webView: &*web,
                requestMediaCapturePermissionForOrigin: unused,
                initiatedByFrame: unused,
                type: kind,
                decisionHandler: &*block
            ]
        };
        assert_eq!(decided.get(), Some(WKPermissionDecision::Deny), "{kind:?}");
        w.until_notice("Blocked a permission request");
    }
    // What the page itself can ask for is refused too.
    w.eval(
        "window.__m = 'pending'; (navigator.mediaDevices \
         ? navigator.mediaDevices.getUserMedia({ audio: true }) \
         : Promise.reject({ name: 'NoMediaDevices' }))\
         .then(() => { window.__m = 'granted'; }, e => { window.__m = e.name; }); 1",
    );
    w.until("the media answer", |w| {
        w.eval("window.__m") != "\"pending\""
    });
    assert_ne!(w.eval("window.__m"), "\"granted\"");

    // Credential challenges, asked of the navigation delegate the way
    // WebKit asks: every one is cancelled; only the server's own trust is
    // left to the system.
    // SAFETY: main thread; a plain getter of a live web view.
    let navigation = unsafe { web.navigationDelegate() }.expect("a navigation delegate");
    // SAFETY: immutable Foundation constants.
    let (basic, digest, client, trust) = unsafe {
        (
            objc2_foundation::NSURLAuthenticationMethodHTTPBasic,
            objc2_foundation::NSURLAuthenticationMethodHTTPDigest,
            objc2_foundation::NSURLAuthenticationMethodClientCertificate,
            objc2_foundation::NSURLAuthenticationMethodServerTrust,
        )
    };
    for (method, want) in [
        (basic, Disposition::CancelAuthenticationChallenge),
        (digest, Disposition::CancelAuthenticationChallenge),
        (client, Disposition::CancelAuthenticationChallenge),
        (trust, Disposition::PerformDefaultHandling),
    ] {
        let space = NSURLProtectionSpace::initWithHost_port_protocol_realm_authenticationMethod(
            NSURLProtectionSpace::alloc(),
            &NSString::from_str("127.0.0.1"),
            80,
            None,
            Some(&NSString::from_str("noriba")),
            Some(method),
        );
        // The sender is not used by the delegate.
        let sender = objc2_foundation::NSObject::new();
        // SAFETY: the designated initializer's signature; every optional
        // argument is nil.
        let challenge: Retained<NSURLAuthenticationChallenge> = unsafe {
            msg_send![
                NSURLAuthenticationChallenge::alloc(),
                initWithProtectionSpace: &*space,
                proposedCredential: std::ptr::null::<AnyObject>(),
                previousFailureCount: 0isize,
                failureResponse: std::ptr::null::<AnyObject>(),
                error: std::ptr::null::<AnyObject>(),
                sender: &*sender
            ]
        };
        let answered: Rc<Cell<Option<(Disposition, bool)>>> = Rc::default();
        let sink = answered.clone();
        let block = RcBlock::new(move |d: Disposition, credential: *mut AnyObject| {
            sink.set(Some((d, credential.is_null())));
        });
        // SAFETY: the selector's signature (object, object, block); the
        // delegate calls the block once and keeps nothing.
        let () = unsafe {
            msg_send![
                &*navigation,
                webView: &*web,
                didReceiveAuthenticationChallenge: &*challenge,
                completionHandler: &*block
            ]
        };
        assert_eq!(
            answered.get(),
            Some((want, true)),
            "{method}: no credential, {want:?}"
        );
    }

    // Basic authentication end to end: the 401 page itself shows and no
    // credential sheet is attached to the window.
    w.eval("location.href = '/auth'; 1");
    w.until("the 401 page", |w| w.page().title == "Denied");
    assert_eq!(w.h.main.window.sheets().count(), 0, "no credential sheet");
    let hits = w.http.hits();
    assert_eq!(
        hits.iter().filter(|h| h.as_str() == "/auth").count(),
        1,
        "the request was not retried with credentials: {hits:?}"
    );
}

pub fn hidden_page_dialogs_are_answered_and_visible_ones_become_sheets() {
    let w = Web::open(&[("/p", page("P", "p"))], "/p");
    w.until_url("/p");
    let (tid, other) = (w.tid, w.other);
    let services = w.services();
    // The page goes to the background (another terminal is in front).
    w.h.with_app(|a| a.set_active_terminal(other));
    w.settle(300);
    // A confirm() of a page nobody sees returns false at once.
    assert_eq!(w.eval("confirm('hidden?')"), "false");
    assert_eq!(w.eval("alert('hidden'); 'done'"), "\"done\"");
    assert_eq!(w.eval("prompt('hidden', 'd')"), "null");
    assert!(services.test_browser_held_dialogs().is_empty());
    assert!(w.h.with_app(|a| a.modal_stack().is_empty()));

    // Back in front: the dialog is held for the App, which shows a sheet
    // titled with the page's host.
    w.h.with_app(|a| a.set_active_terminal(tid));
    w.settle(300);
    w.eval(
        "window.__done = 0; window.__t0 = performance.now(); \
         setTimeout(() => { alert('hello'); window.__t1 = performance.now(); window.__done = 1; }, 0); 1",
    );
    w.until("the dialog is held", |w| {
        !w.services().test_browser_held_dialogs().is_empty()
    });
    w.h.wait_for_sheets(1);
    w.h.with_app(|a| match a.modal_stack().last().map(|m| &m.form) {
        Some(ModalForm::BrowserDialog {
            domain, message, ..
        }) => {
            assert_eq!(domain, "127.0.0.1");
            assert_eq!(message, "hello");
        }
        other => panic!("no dialog modal: {:?}", other.map(ModalForm::kind_name)),
    });
    // The page is blocked in alert() until the App answers.
    w.settle(300);
    assert_eq!(services.test_browser_held_dialogs().len(), 1);
    let request = services.test_browser_held_dialogs()[0];
    w.command(BrowserCommand::AnswerDialog {
        request,
        answer: DialogAnswer::Ok,
    });
    w.until_eval("window.__done", "1");
    let waited: f64 = w.eval("window.__t1 - window.__t0").parse().unwrap();
    assert!(
        waited >= 250.0,
        "the alert returned before the App answered ({waited} ms)"
    );
    // An answer for a dialog that is gone changes nothing.
    w.command(BrowserCommand::AnswerDialog {
        request,
        answer: DialogAnswer::Ok,
    });
    w.h.with_app(|a| a.test_pop_modal());

    // A prompt hands the typed text back; a confirm its yes / no.
    for (js, answer, want) in [
        (
            "prompt('q', 'd')",
            DialogAnswer::Text("typed".into()),
            "\"typed\"",
        ),
        ("prompt('q', 'd')", DialogAnswer::Cancel, "null"),
        ("confirm('q')", DialogAnswer::Ok, "true"),
        ("confirm('q')", DialogAnswer::Cancel, "false"),
    ] {
        w.eval(&format!(
            "window.__p = 'none'; setTimeout(() => {{ window.__p = {js}; }}, 0); 1"
        ));
        w.until("the dialog is held", |w| {
            !w.services().test_browser_held_dialogs().is_empty()
        });
        let request = services.test_browser_held_dialogs()[0];
        w.command(BrowserCommand::AnswerDialog { request, answer });
        w.until_eval("window.__p", want);
        w.h.with_app(|a| a.test_pop_modal());
    }
}

pub fn a_held_dialog_is_answered_once_when_its_page_crashes_closes_or_the_app_quits() {
    // "host close": the host's own `Close`, without the App having
    // answered its modal first (the App does, as a first layer).
    for how in ["crash", "replace", "close", "host close", "quit"] {
        let w = Web::open(&[("/p", page("P", "p")), ("/q", page("Q", "q"))], "/p");
        w.until_url("/p");
        let services = w.services();
        w.eval("window.__r = 'none'; setTimeout(() => { window.__r = confirm('held'); }, 0); 1");
        w.until("the dialog is held", |w| {
            !w.services().test_browser_held_dialogs().is_empty()
        });
        match how {
            "crash" => {
                services.test_browser_process_terminated(w.tid);
                // The handler was called with "no": the script went on.
                w.until_eval("window.__r", "false");
            }
            "replace" => {
                w.open_url("/q");
                w.until_url("/q");
            }
            "close" => {
                let tid = w.tid;
                w.h.with_app(|a| a.close_pane(tid, Some(noriba_viewer::protocol::Slot::Web)));
                w.until("the page is gone", |w| {
                    w.services().test_browser_page_count() == 0
                });
            }
            "host close" => {
                w.command(BrowserCommand::Close);
                w.until("the page is gone", |w| {
                    w.services().test_browser_page_count() == 0
                });
            }
            _ => services.test_shutdown_browser(),
        }
        assert!(
            services.test_browser_held_dialogs().is_empty(),
            "{how}: a dialog is still held"
        );
    }
}

pub fn the_context_menu_has_only_the_allowed_items() {
    let w = Web::open(&[("/p", page("P", "p"))], "/p");
    w.until_url("/p");
    // The trim, on a real NSMenu holding what WebKit puts in its menus.
    let kept = host::test_trim_menu(
        w.h.mtm,
        &[
            Some("WKMenuItemIdentifierOpenLinkInNewWindow"),
            Some("WKMenuItemIdentifierDownloadLinkedFile"),
            Some("WKMenuItemIdentifierCopyLink"),
            None,
            Some("WKMenuItemIdentifierOpenImageInNewWindow"),
            Some("WKMenuItemIdentifierDownloadImage"),
            Some("WKMenuItemIdentifierCopyImage"),
            None,
            Some("WKMenuItemIdentifierGoBack"),
            Some("WKMenuItemIdentifierGoForward"),
            Some("WKMenuItemIdentifierReload"),
            None,
            Some("forwardContextMenuAction:"),
            Some("WKMenuItemIdentifierCopy"),
            Some("WKMenuItemIdentifierPaste"),
            None,
            Some("WKMenuItemIdentifierShareMenu"),
            Some("WKMenuItemIdentifierSpeechMenu"),
            None,
            Some("WKMenuItemIdentifierInspectElement"),
            Some(""),
        ],
    );
    let names: Vec<Option<&str>> = kept
        .iter()
        .map(|i| {
            i.as_deref()
                .map(|s| s.trim_start_matches("WKMenuItemIdentifier"))
        })
        .collect();
    assert_eq!(
        names,
        vec![
            Some("CopyLink"),
            None,
            Some("CopyImage"),
            None,
            Some("GoBack"),
            Some("GoForward"),
            Some("Reload"),
            None,
            Some("Copy"),
            Some("Paste"),
        ]
    );
}

pub fn release_and_debug_store_ids_differ_and_tests_use_their_own() {
    assert_ne!(BROWSER_STORE_RELEASE, BROWSER_STORE_DEBUG);
    let w = Web::open(&[("/p", page("P", "p"))], "/p");
    w.until_url("/p");
    let mine = host::test_data_store()
        .expect("the harness named a store")
        .to_string();
    let used = w
        .services()
        .test_browser_data_store_id(w.tid)
        .expect("a persistent store");
    assert_eq!(used, mine, "the page uses the test's own store");
    for real in [BROWSER_STORE_RELEASE, BROWSER_STORE_DEBUG] {
        assert_ne!(used, real, "a test opened a real store");
    }
    // SAFETY: main thread; plain getters of a live web view.
    let web = w.services().test_browser_page(w.tid).unwrap();
    assert!(
        unsafe { web.configuration().websiteDataStore().isPersistent() },
        "logins survive a restart"
    );
}

pub fn the_user_agent_carries_the_safari_suffix() {
    let w = Web::open(&[("/p", page("P", "p"))], "/p");
    w.until_url("/p");
    let ua = w.eval("navigator.userAgent");
    let ua = ua.trim_matches('"');
    assert!(ua.contains("AppleWebKit/"), "{ua}");
    // Safari is part of macOS; where its version is readable the tail is
    // `Version/<major>.<minor> Safari/605.1.15`.
    if std::path::Path::new("/Applications/Safari.app").exists() {
        let tail = ua.rsplit("(KHTML, like Gecko) ").next().unwrap_or_default();
        let version = tail
            .strip_prefix("Version/")
            .and_then(|t| t.strip_suffix(" Safari/605.1.15"))
            .unwrap_or_else(|| panic!("no Safari tail in {ua}"));
        let mut parts = version.split('.');
        assert!(
            parts.next().is_some_and(|p| p.parse::<u32>().is_ok()),
            "{ua}"
        );
        assert!(
            parts.next().is_some_and(|p| p.parse::<u32>().is_ok()),
            "{ua}"
        );
        assert_eq!(parts.next(), None, "major and minor only: {ua}");
    }
}

pub fn a_file_dropped_on_the_page_is_not_delivered() {
    let w = Web::open(&[("/p", page("P", "p"))], "/p");
    w.until_url("/p");
    let web = w.services().test_browser_page(w.tid).unwrap();
    assert_eq!(
        web.registeredDraggedTypes().count(),
        0,
        "the page accepts no drag"
    );
}

/// A 1x1 PNG.
const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

/// A right click at `(dx, dy)` from the page's top-left corner, delivered
/// to the page as AppKit delivers it to the view under the pointer.
fn right_click(w: &Web, dx: f64, dy: f64) {
    use noriba_gui::platform::macos::test_synth::events;
    use objc2_app_kit::{NSEventModifierFlags as F, NSEventType as T, NSView};
    let r = w.services().test_browser_surface().unwrap().body_rect_dip;
    let at = objc2_foundation::NSPoint::new(f64::from(r.x) + dx, f64::from(r.y) + dy);
    let hit = w.h.container_hit_test(at).expect("a view under the click");
    let container: &NSView = objc2::ClassType::as_super(&*w.h.main.container);
    let in_window = container.convertPoint_toView(at, None);
    let win = w.h.window_number();
    hit.rightMouseDown(&events::mouse(
        T::RightMouseDown,
        win,
        in_window,
        F::empty(),
        1,
    ));
    hit.rightMouseUp(&events::mouse(
        T::RightMouseUp,
        win,
        in_window,
        F::empty(),
        1,
    ));
}

pub fn a_real_context_menu_keeps_only_the_allowed_items() {
    let body = format!(
        "<a id=l href='/b' style='position:fixed;left:10px;top:10px'>a link</a>\
         <img id=i width=40 height=40 style='position:fixed;left:10px;top:60px' src='{PIXEL}'>\
         <p id=t style='position:fixed;left:10px;top:130px;margin:0'>plain text</p>\
         <input id=f value='field' style='position:fixed;left:10px;top:180px'>"
    );
    let w = Web::open(&[("/a", page("A", &body)), ("/b", page("B", "b"))], "/a");
    w.until_url("/a");
    w.settle(300);
    // Every menu WebKit opens is recorded (before and after the trim) and
    // cancelled at once.
    host::test_probe_menus(true);
    let menu_at = |what: &str, dx: f64, dy: f64| {
        right_click(&w, dx, dy);
        let mut menus = Vec::new();
        w.until(&format!("the context menu of the {what}"), |_| {
            menus.extend(host::test_take_probed_menus());
            !menus.is_empty()
        });
        assert_eq!(menus.len(), 1, "{what}: one menu");
        menus.remove(0)
    };
    let ids = |items: &[Option<String>]| -> Vec<String> {
        items
            .iter()
            .map(|i| match i {
                Some(id) => id.trim_start_matches("WKMenuItemIdentifier").to_owned(),
                None => "-".to_owned(),
            })
            .collect()
    };
    for (what, dx, dy, refused, kept) in [
        (
            "link",
            20.0,
            18.0,
            &["OpenLinkInNewWindow", "DownloadLinkedFile"][..],
            &["CopyLink"][..],
        ),
        (
            "image",
            30.0,
            80.0,
            &["OpenImageInNewWindow", "DownloadImage"],
            &["CopyImage"],
        ),
        ("text", 20.0, 138.0, &["SearchWeb", "ShareMenu"], &["Copy"]),
        (
            "field",
            30.0,
            190.0,
            &["forwardContextMenuAction:", "ShareMenu"],
            &["Copy", "Paste"],
        ),
        ("blank area", 300.0, 300.0, &[], &["Reload"]),
    ] {
        let menu = menu_at(what, dx, dy);
        let before = ids(&menu.before);
        for id in refused {
            assert!(
                before.iter().any(|b| b == id),
                "{what}: WebKit offered {id}: {before:?}"
            );
        }
        assert_eq!(ids(&menu.after), kept, "{what}");
    }
    // With history, the blank area's menu also goes back.
    w.eval("document.getElementById('l').click(); 1");
    w.until_url("/b");
    w.settle(300);
    let menu = menu_at("blank area of the second page", 300.0, 300.0);
    assert_eq!(ids(&menu.after), ["GoBack", "Reload"]);
    host::test_probe_menus(false);
}
