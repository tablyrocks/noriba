//! #169: the browser WKWebViews in the real window stack. Pages come from
//! a local HTTP server (`127.0.0.1`, never the network) and live in a data
//! store of the test's own (the harness names a fresh UUID and removes it).
//! A page is checked through its DOM and through what the App was told.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use noriba_gui::app::BrowserPageView;
use noriba_gui::browser::event::{BrowserCommand, BrowserEvent};
use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::test_synth::MacHarness;
use noriba_gui::platform::macos::window::Window;
use noriba_gui::state::ids::TerminalId;
use noriba_viewer::web::WebUrl;
use objc2::ClassType;
use objc2_app_kit::NSView;

#[path = "../support/http_fixture.rs"]
pub mod http_fixture;
pub use http_fixture::{HttpFixture, Route};

/// A second origin on `127.0.0.1` whose paths under `/slow` never answer
/// (the load stays on its way for as long as the test lives) and whose
/// paths under `/late` answer after 700 ms with a file to save
/// (`late.txt`); every other path gets `body` as a page. Tests never reach
/// the network.
pub struct SlowServer {
    pub origin: String,
    hits: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl SlowServer {
    pub fn start(body: &str) -> SlowServer {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let hits: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let (seen, body) = (hits.clone(), body.to_owned());
        // The thread ends with the process, like the fixture's.
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for mut stream in listener.incoming().flatten() {
                let mut head = Vec::new();
                let mut buf = [0u8; 2048];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let text = String::from_utf8_lossy(&head);
                let path = text.split_whitespace().nth(1).unwrap_or("/").to_owned();
                seen.lock().unwrap().push(path.clone());
                if path.starts_with("/slow") {
                    held.push(stream);
                } else if path.starts_with("/late") {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(700));
                        let _ = stream.write_all(
                            b"HTTP/1.1 200 X\r\nContent-Type: application/octet-stream\r\n\
                              Content-Disposition: attachment; filename=\"late.txt\"\r\n\
                              Content-Length: 10\r\nConnection: close\r\n\r\nthe user's",
                        );
                    });
                } else {
                    let page = format!("<!doctype html><title>S</title><body>{body}</body>");
                    let _ = stream.write_all(
                        format!(
                            "HTTP/1.1 200 X\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                             Connection: close\r\n\r\n{page}",
                            page.len()
                        )
                        .as_bytes(),
                    );
                }
            }
        });
        SlowServer { origin, hits }
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    /// How many requests for `path` arrived.
    pub fn hits(&self, path: &str) -> usize {
        self.hits
            .lock()
            .unwrap()
            .iter()
            .filter(|h| *h == path)
            .count()
    }
}

/// How long a page may take to load or answer.
const WAIT: Duration = Duration::from_secs(20);

/// A harness with a browser page open in the active terminal.
pub struct Web {
    pub h: MacHarness,
    pub tid: TerminalId,
    /// A second terminal, not active (a page here is in the background).
    pub other: TerminalId,
    pub http: HttpFixture,
    /// Where this test's downloads go.
    pub downloads: PathBuf,
}

pub fn page(title: &str, body: &str) -> Route {
    Route::html(&format!(
        "<!doctype html><title>{title}</title><body>{body}</body>"
    ))
}

impl Web {
    /// A browser on `http://127.0.0.1:<port>` + `path`, once its WKWebView
    /// exists. `routes` are added before the page opens.
    pub fn open(routes: &[(&str, Route)], path: &str) -> Web {
        let w = Web::open_without_waiting(routes, path, |_| {});
        w.until("the browser page", |w| {
            w.services().test_browser_page(w.tid).is_some()
        });
        w
    }

    /// The same, but nothing is pumped yet; `before_open` may arm a seam
    /// before the first frame creates the WKWebView.
    pub fn open_without_waiting(
        routes: &[(&str, Route)],
        path: &str,
        before_open: impl FnOnce(&MacHarness),
    ) -> Web {
        let http = HttpFixture::start();
        for (p, r) in routes {
            http.route(p, r.clone());
        }
        let h = MacHarness::new();
        let downloads = h.own_dir_path().expect("a harness dir").join("downloads");
        h.main_window_services()
            .test_set_browser_download_dir(&downloads);
        before_open(&h);
        let tid = h.with_app(|a| a.test_seed_active_terminal());
        let (other, _) = h.with_app(|a| a.test_seed_fake_session_inactive());
        let url = WebUrl::parse(&http.url(path)).unwrap();
        h.with_app(|a| a.open_url_in_browser(tid, url));
        h.render();
        Web {
            h,
            tid,
            other,
            http,
            downloads,
        }
    }

    pub fn services(&self) -> Window {
        self.h.main_window_services()
    }

    /// Render and pump until `cond`, or panic with `what` after [`WAIT`].
    pub fn until(&self, what: &str, mut cond: impl FnMut(&Web) -> bool) {
        let deadline = Instant::now() + WAIT;
        loop {
            self.h.render();
            self.h.pump();
            if cond(self) {
                return;
            }
            assert!(Instant::now() < deadline, "timed out waiting for: {what}");
        }
    }

    /// Render and pump for `ms` (time for a page to do what it must NOT
    /// make happen).
    pub fn settle(&self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.h.render();
            self.h.pump();
        }
    }

    pub fn page(&self) -> BrowserPageView {
        let tid = self.tid;
        self.h
            .with_app(|a| a.test_browser_page(tid))
            .expect("a browser page")
    }

    /// Run `js` in the page and return its JSON result.
    pub fn eval(&self, js: &str) -> String {
        let services = self.services();
        let id = services.test_browser_eval(self.tid, js);
        assert_ne!(id, 0, "no browser host");
        let mut out = None;
        self.until("a script result", |_| {
            out = services.test_browser_eval_result(id);
            out.is_some()
        });
        out.unwrap()
    }

    /// Wait until `js` (an expression) evaluates to `want` (JSON).
    pub fn until_eval(&self, js: &str, want: &str) {
        let deadline = Instant::now() + WAIT;
        loop {
            let got = self.eval(js);
            if got == want {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "{js} never became {want} (last: {got})"
            );
            self.settle(20);
        }
    }

    /// Wait until the App knows the page is at `path` of the fixture server
    /// and has finished loading it.
    pub fn until_url(&self, path: &str) {
        let want = self.http.url(path);
        self.until(&format!("the page at {path}"), |w| {
            let p = w.page();
            p.url == want && !p.loading
        });
    }

    /// Show `path` of the fixture server in this terminal's browser (the
    /// App's own entry point, as the CLI and a clicked link use).
    pub fn open_url(&self, path: &str) {
        self.open_absolute(&self.http.url(path));
    }

    /// The same for any URL (another local server's).
    pub fn open_absolute(&self, url: &str) {
        let tid = self.tid;
        let url = WebUrl::parse(url).unwrap();
        self.h.with_app(|a| a.open_url_in_browser(tid, url));
    }

    pub fn command(&self, cmd: BrowserCommand) {
        self.services().browser_command(self.tid, cmd);
    }

    /// The notice the strip shows, once there is one.
    pub fn until_notice(&self, want: &str) {
        self.until(&format!("the notice {want:?}"), |w| {
            w.page().notice.as_deref() == Some(want)
        });
    }

    /// The `BrowserEvent`s dispatched since the last take.
    pub fn take_events(&self) -> Vec<BrowserEvent> {
        self.h
            .take_dispatched()
            .into_iter()
            .filter_map(|i| match i {
                PendingInput::Browser { event, .. } => Some(event),
                _ => None,
            })
            .collect()
    }
}

pub fn a_page_opens_navigates_and_reports_url_title_and_history() {
    let w = Web::open(
        &[
            ("/a", page("Page A", "<a id=l href='/b'>b</a>")),
            ("/b", page("Page B", "b")),
        ],
        "/a",
    );
    w.until_url("/a");
    w.until("title A", |w| w.page().title == "Page A");
    let first = w.page();
    assert!(!first.can_go_back && !first.can_go_forward);

    // The page is a subview of the container, above the terminal, placed
    // on the declared body, shown, and never previews links.
    let services = w.services();
    let web = services.test_browser_page(w.tid).unwrap();
    let subviews = w.h.main.container.subviews();
    assert_eq!(subviews.count(), 2, "the terminal and the page");
    let terminal: &NSView = w.h.main.view.as_super();
    assert!(std::ptr::eq(&*subviews.objectAtIndex(0), terminal));
    let spec = services.test_browser_surface().unwrap();
    let f = web.frame();
    assert_eq!(
        (f.origin.x, f.origin.y, f.size.width, f.size.height),
        (
            f64::from(spec.body_rect_dip.x),
            f64::from(spec.body_rect_dip.y),
            f64::from(spec.body_rect_dip.width),
            f64::from(spec.body_rect_dip.height)
        )
    );
    assert!(!web.isHidden());
    // SAFETY: main thread; a plain BOOL getter.
    assert!(!unsafe { web.allowsLinkPreview() }, "link preview is off");

    // A link navigates in place: URL, title and history follow, and the
    // new document is counted once.
    w.eval("document.getElementById('l').click(); 1");
    w.until_url("/b");
    w.until("title B", |w| w.page().title == "Page B");
    let second = w.page();
    assert!(second.can_go_back && !second.can_go_forward);
    assert_eq!(second.document_seq, first.document_seq + 1);

    // A same-document change moves the URL but starts no document.
    w.eval("history.pushState({}, '', '/b?x=1'); 1");
    w.until("the pushed URL", |w| w.page().url.ends_with("/b?x=1"));
    assert_eq!(w.page().document_seq, second.document_seq);

    // Back and forward are the App's commands.
    w.command(BrowserCommand::Back);
    w.until("back in history", |w| w.page().url.ends_with("/b"));
    w.command(BrowserCommand::Back);
    w.until_url("/a");
    assert!(w.page().can_go_forward);
    w.command(BrowserCommand::Forward);
    w.until("forward again", |w| w.page().url.ends_with("/b"));
}

pub fn the_app_hears_created_first_and_events_carry_the_generation() {
    let w = Web::open_without_waiting(&[("/a", page("A", "a"))], "/a", |_| {});
    w.h.take_dispatched();
    w.until_url("/a");
    let tid = w.tid;
    let generation = w.services().test_browser_surface().unwrap().generation;
    let seen: Vec<(TerminalId, u64, BrowserEvent)> =
        w.h.take_dispatched()
            .into_iter()
            .filter_map(|i| match i {
                PendingInput::Browser {
                    tid,
                    generation,
                    event,
                } => Some((tid, generation, event)),
                _ => None,
            })
            .collect();
    assert_eq!(
        seen.first().map(|(_, _, e)| e),
        Some(&BrowserEvent::Created)
    );
    assert!(seen.iter().all(|(t, g, _)| *t == tid && *g == generation));
    assert!(seen.contains(&(tid, generation, BrowserEvent::NavigationStarting)));
}

pub fn a_load_on_its_way_is_not_reported_as_the_page() {
    let w = Web::open(&[("/a", page("A", "a"))], "/a");
    w.until_url("/a");
    let a = w.http.url("/a");
    let slow = SlowServer::start("s");
    // The page itself goes somewhere that never answers: whatever is told
    // meanwhile names the document shown.
    w.take_events();
    let c = slow.url("/slow-c");
    w.eval(&format!("location.href = '{c}'; 1"));
    w.until("the request for C", |_| slow.hits("/slow-c") == 1);
    w.settle(500);
    for e in w.take_events() {
        if let BrowserEvent::Navigated { url, .. } = e {
            assert_eq!(url, a, "a load on its way was named as the page");
        }
    }
    assert_eq!(w.page().url, a);
    w.eval("window.stop(); 1");
    w.until("the load was stopped", |w| !w.page().loading);
    w.take_events();
    // noriba opens B, which never answers either. Nothing at all is told
    // about the page: the first report of the new generation would end the
    // App's wait for B, and there is only the old document to name.
    let b = slow.url("/slow-b");
    w.open_absolute(&b);
    w.until("the request for B", |_| slow.hits("/slow-b") == 1);
    w.settle(500);
    let navigated: Vec<BrowserEvent> = w
        .take_events()
        .into_iter()
        .filter(|e| matches!(e, BrowserEvent::Navigated { .. }))
        .collect();
    assert_eq!(
        navigated,
        Vec::new(),
        "nothing is told while B is on its way"
    );
    assert!(w.page().loading, "the load is still on its way");
    assert_eq!(w.eval("document.title"), "\"A\"");
    // A change inside the document shown is not told as B's either.
    w.eval("history.pushState({}, '', '/pushed'); 1");
    w.settle(300);
    assert!(
        !w.take_events()
            .iter()
            .any(|e| matches!(e, BrowserEvent::Navigated { .. })),
        "still on its way"
    );
}

pub fn opening_a_fragment_of_the_page_shown_does_not_leave_it_on_its_way() {
    let w = Web::open(
        &[("/a", page("A", "<p id=x style='margin-top:3000px'>x</p>"))],
        "/a",
    );
    w.until_url("/a");
    let seq = w.page().document_seq;
    // The same page, another place in it: WebKit only scrolls (no
    // navigation starts or commits), and the header names the new address.
    w.open_url("/a#x");
    w.until("the header names the fragment", |w| {
        w.page().url == w.http.url("/a#x")
    });
    assert_eq!(w.page().document_seq, seq, "no document was started");
    assert_eq!(w.http.hits().iter().filter(|h| *h == "/a").count(), 1);
    // The page is not held "on its way": what it does to its address
    // afterwards is still told.
    w.eval("history.pushState({}, '', '/pushed'); location.hash = 'y'; 1");
    w.until("the header follows the page", |w| {
        w.page().url == w.http.url("/pushed#y")
    });
    w.eval("history.go(-2); 1");
    w.until("back at the fragment", |w| {
        w.page().url == w.http.url("/a#x")
    });
    // And a data clear really reloads it (a load of the same fragment
    // would start nothing).
    w.services().request_clear_browser_data();
    w.until("the clear ran", |w| {
        let s = w.services();
        s.test_browser_clear_data_requests() == 0 && s.test_browser_clears_running() == 0
    });
    w.until("the page is reloaded", |w| {
        let p = w.page();
        p.document_seq > seq && !p.loading
    });
    assert_eq!(w.http.hits().iter().filter(|h| *h == "/a").count(), 2);
}

pub fn a_failed_creation_reports_unavailable_and_makes_no_page() {
    let w = Web::open_without_waiting(&[("/a", page("A", "a"))], "/a", |h| {
        h.main_window_services().test_fail_next_browser();
    });
    w.until("the platform error", |w| {
        w.h.with_app(|a| a.test_browser_platform_error()).is_some()
    });
    assert_eq!(
        w.h.with_app(|a| a.test_browser_platform_error()).as_deref(),
        Some("Browser unavailable (could not create the WebView)")
    );
    assert_eq!(w.services().test_browser_page_count(), 0);
    assert_eq!(w.h.main.container.subviews().count(), 1);
}
