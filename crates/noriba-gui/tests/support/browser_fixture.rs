//! The real-WebView2 browser fixture (#169): a real-proc test window, an App
//! with the browser WebViews enabled on a temp profile folder, and a local
//! HTTP server. One WebView host at a time per binary.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use noriba_gui::app::App;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::window::test_synth::{HandlerHarness, install_handler_for_test};
use noriba_gui::window::{Runner, Window};
use windows::Win32::UI::WindowsAndMessaging::WM_PAINT;

#[path = "http_fixture.rs"]
pub mod http_fixture;
pub use http_fixture::{HttpFixture, Route};

pub static BROWSER_LOCK: Mutex<()> = Mutex::new(());

pub struct Fixture {
    pub h: HandlerHarness<Runner>,
    pub window: Window,
    pub dir: tempfile::TempDir,
    pub tid: TerminalId,
    /// A second terminal, not active (a page here is in the background).
    pub other: TerminalId,
    pub http: HttpFixture,
    /// A test that provokes an unavailable browser on purpose.
    pub expect_failure: bool,
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl Fixture {
    /// A browser on `http://127.0.0.1:<port>/` + `path`, painted until its
    /// WebView exists. `routes` are added before the page opens.
    pub fn open(routes: &[(&str, Route)], path: &str) -> Fixture {
        let mut f = Fixture::open_without_waiting(routes, path);
        let tid = f.tid;
        f.until("WebView2 created", |f| {
            f.window.test_browser_phase(tid) == "ready"
        });
        f
    }

    /// The same, but nothing is pumped yet: the caller may arm a test seam
    /// before the first frame creates the WebView.
    pub fn open_without_waiting(routes: &[(&str, Route)], path: &str) -> Fixture {
        let guard = BROWSER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let http = HttpFixture::start();
        for (p, r) in routes {
            http.route(p, r.clone());
        }
        let dir = tempfile::tempdir().unwrap();
        let window = Window::create_test_with_real_proc_shown().unwrap();
        let mut app = App::new_test_app_on(
            window,
            noriba_config::settings::SettingsState::default(),
            Vec::new(),
        )
        .unwrap();
        app.test_enable_browser_webview(&dir.path().join("browser"));
        let tid = app.test_seed_active_terminal();
        // A project with one terminal shows no carousel; a second, inactive
        // terminal keeps the layout the other WebView tests use.
        let (other, _) = app.test_seed_fake_session_inactive();
        app.open_url_in_browser(
            tid,
            noriba_viewer::web::WebUrl::parse(&http.url(path)).unwrap(),
        );
        let h = install_handler_for_test(window, Runner::new(app));
        Fixture {
            h,
            window,
            dir,
            tid,
            other,
            http,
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
            if let Some(msg) = self.app().test_browser_platform_error()
                && !self.expect_failure
            {
                panic!("the browser is unavailable while waiting for {what}: {msg}");
            }
            assert!(Instant::now() < deadline, "timed out waiting for: {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Pump for `ms` (used to give a page time to do something it must NOT
    /// make happen).
    pub fn settle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.h.send(WM_PAINT, 0, 0);
            self.h.pump_all();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn app(&mut self) -> &mut App {
        self.h.handler_mut().app_mut()
    }

    pub fn page(&mut self) -> noriba_gui::app::BrowserPageView {
        let tid = self.tid;
        self.app().test_browser_page(tid).expect("a browser page")
    }

    /// Run `js` in the page and return its JSON result.
    pub fn eval(&mut self, js: &str) -> String {
        let tid = self.tid;
        let id = self.window.test_browser_eval(tid, js);
        assert_ne!(id, 0, "no ready browser WebView");
        let mut out = None;
        self.until("script result", |f| {
            out = f.window.test_browser_eval_result(id);
            out.is_some()
        });
        out.unwrap()
    }

    /// Wait until `js` (an expression) evaluates to `want` (JSON).
    pub fn until_eval(&mut self, js: &str, want: &str) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if self.eval(js) == want {
                return;
            }
            assert!(Instant::now() < deadline, "{js} never became {want}");
            self.settle(20);
        }
    }

    /// Show `path` of the fixture server in this terminal's browser (the
    /// App's own entry point, as the CLI and a clicked link use).
    pub fn open_url(&mut self, path: &str) {
        let tid = self.tid;
        let url = noriba_viewer::web::WebUrl::parse(&self.http.url(path)).unwrap();
        self.app().open_url_in_browser(tid, url);
    }

    /// The centre of the page element `id`, in window client pixels. The
    /// point reaches the page one to one as CSS pixels only because the test
    /// process is DPI-unaware (it never runs `main`, which makes the app
    /// per-monitor aware), so Windows virtualizes its client coordinates to
    /// 96-DPI units; in the real app a raw-pixel point is divided by the
    /// rasterization scale. Not a property of the forwarding.
    pub fn element_center_px(&mut self, id: &str) -> (i32, i32) {
        let tid = self.tid;
        // Let a frame declare the body rect first.
        self.settle(200);
        let js = format!(
            "(() => {{ const r = document.getElementById('{id}').getBoundingClientRect();              return Math.round(r.left + r.width / 2) + ',' + Math.round(r.top + r.height / 2); }})()"
        );
        let out = self.eval(&js);
        let (x, y) = out
            .trim_matches('"')
            .split_once(',')
            .unwrap_or_else(|| panic!("no point for #{id}: {out}"));
        let (l, t, _, _) = self
            .app()
            .test_widget_rect_px(&noriba_gui::widget_id::WidgetId::BrowserBody(tid))
            .expect("the browser body was drawn");
        (l + x.parse::<i32>().unwrap(), t + y.parse::<i32>().unwrap())
    }

    /// A real (forwarded) left click on the page element `id`: a user gesture.
    pub fn click_element(&mut self, id: &str) {
        use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_LBUTTONUP};
        // Clear of the system double-click time: a second press close after
        // the last would be forwarded as a double click.
        self.settle(600);
        let (x, y) = self.element_center_px(id);
        self.h.mouse(WM_LBUTTONDOWN, x, y, 1);
        self.h.mouse(WM_LBUTTONUP, x, y, 0);
    }

    /// A real (forwarded) right click on the page element `id`.
    pub fn right_click_element(&mut self, id: &str) {
        use windows::Win32::UI::WindowsAndMessaging::{WM_RBUTTONDOWN, WM_RBUTTONUP};
        self.settle(600);
        let (x, y) = self.element_center_px(id);
        self.h.mouse(WM_RBUTTONDOWN, x, y, 2);
        self.h.mouse(WM_RBUTTONUP, x, y, 0);
    }

    /// Wait until the page's URL is `path` on the fixture server.
    pub fn until_url(&mut self, path: &str) {
        let want = self.http.url(path);
        self.until(&format!("the page at {path}"), |f| f.page().url == want);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        noriba_gui::window::shutdown_webviews();
    }
}
