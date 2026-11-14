//! The real-WebView2 test fixture shared by `viewer_webview_windows.rs` and
//! `viewer_pdf_windows.rs` (v0.5.8: moved out of the former so both stay
//! under the file-size guideline). One WebView at a time per binary, each
//! with its own data folder.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use noriba_gui::app::App;
use noriba_gui::window::test_synth::{HandlerHarness, install_handler_for_test};
use noriba_gui::window::{Runner, Window};
use windows::Win32::UI::WindowsAndMessaging::WM_PAINT;

pub static WEBVIEW_LOCK: Mutex<()> = Mutex::new(());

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
    /// A viewer on `<tmp>/doc/<name>` holding `bytes`, rendered until the
    /// WebView exists.
    pub fn open_file(name: &str, bytes: &[u8]) -> Fixture {
        let mut f = Fixture::open_file_without_waiting(name, bytes);
        f.until("WebView2 created", |f| {
            f.window.test_viewer_phase() == "ready"
        });
        f
    }

    /// The same setup as `open_file`, but nothing is pumped yet: the caller
    /// may arm a test seam before the first frame creates the WebView.
    pub fn open_file_without_waiting(name: &str, bytes: &[u8]) -> Fixture {
        let guard = WEBVIEW_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("doc")).unwrap();
        let doc = dir.path().join("doc").join(name);
        std::fs::write(&doc, bytes).unwrap();
        let window = Window::create_test_with_real_proc_shown().unwrap();
        let mut app = App::new_test_app_on(
            window,
            noriba_config::settings::SettingsState::default(),
            Vec::new(),
        )
        .unwrap();
        app.test_enable_viewer_webview(&dir.path().join("webview2"));
        let tid = app.test_seed_active_terminal();
        // #139: a project with one terminal shows no carousel; a second, inactive
        // terminal keeps the 140 px carousel (and so the viewer's size) these
        // tests were written against.
        app.test_seed_fake_session_inactive();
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
        noriba_gui::window::shutdown_webviews();
    }
}
