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
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl Fixture {
    /// A viewer on `markdown` (written to `<tmp>/doc/a.md`), rendered until
    /// the WebView exists.
    pub fn open(markdown: &str) -> Fixture {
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
        let mut f = Fixture {
            h,
            window,
            dir,
            tid,
            _guard: guard,
        };
        f.until("WebView2 created", |f| {
            f.window.test_viewer_phase() == "ready"
        });
        f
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
            if let Some(msg) = self.window.test_viewer_failure() {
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
