//! v0.5.0 plan 2 (spec §11 step 0, §9.4): a WebView2 created and then shut
//! down leaves no crash report when the process returns from `main`.
//! WebView2 COM objects alive at process teardown raised an exception
//! (0x87A, spike 2026-10-06) that noriba's SEH filter records as a crash,
//! until #397; since the DirectComposition device is created without a
//! rendering device (#397, ADR 0043) a leaked WebView exits without it, and
//! the leak roles are pinned report-free. The synthetic `teardown-exception`
//! role is the canary that the no-report tests can fail (it proves the
//! detector, not that `shutdown_webviews()` ran).
//! The child returns from a real `main` exactly like `main_windows.rs`.
//! `harness = false`: the child role runs on the main thread of this binary.

#[cfg(target_os = "windows")]
#[path = "support/http_fixture.rs"]
mod http_fixture;

#[cfg(target_os = "windows")]
mod exit {
    use super::http_fixture;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    pub const ROLE_ENV: &str = "NORIBA_VIEWER_EXIT_ROLE";
    pub const DIR_ENV: &str = "NORIBA_VIEWER_EXIT_DIR";

    fn reports_in(dir: &Path) -> usize {
        std::fs::read_dir(dir)
            .map(|d| {
                d.filter_map(Result::ok)
                    .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                    .count()
            })
            .unwrap_or(0)
    }

    /// Run this binary as a child in `role`; returns (stdout, crash reports).
    fn run_child(role: &str) -> (String, usize) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let out = Command::new(std::env::current_exe().expect("exe"))
            .env(ROLE_ENV, role)
            .env(DIR_ENV, tmp.path())
            .stdin(Stdio::null())
            .stderr(Stdio::inherit())
            .output()
            .expect("child");
        let reports = tmp.path().join("crash-reports");
        // The SEH filter writes within ~10 ms of the exception; the child
        // has exited, so the files are complete.
        (
            String::from_utf8_lossy(&out.stdout).into_owned(),
            reports_in(&reports),
        )
    }

    /// The production exit path: window alive, `shutdown_webviews()`, then
    /// the Runner / App dropped and `main` returns.
    pub fn exit_after_viewer_shutdown_leaves_no_crash_report() {
        let (stdout, reports) = run_child("clean");
        assert!(
            stdout.contains("VIEWER_READY"),
            "the child never had a WebView: {stdout}"
        );
        assert!(stdout.contains("CHILD_RETURNING"), "{stdout}");
        assert_eq!(reports, 0, "exit left a crash report");
    }

    /// #169: a browser WebView made and used, then the production exit path
    /// (`shutdown_webviews()`: browsers, viewers, COM once) and `main` returns.
    pub fn exit_after_browser_shutdown_leaves_no_crash_report() {
        let (stdout, reports) = run_child("browser-clean");
        assert!(
            stdout.contains("BROWSER_READY"),
            "the child never had a browser WebView: {stdout}"
        );
        assert!(stdout.contains("CHILD_RETURNING"), "{stdout}");
        assert_eq!(reports, 0, "exit left a crash report");
    }

    /// VIEW-022 with a PDF shown: pdf.js (its worker, the canvases, the
    /// `pdf/<version>` and bundled-file requests) is released by the same
    /// exit path, so no report either.
    pub fn exit_while_a_pdf_is_shown_leaves_no_crash_report() {
        let (stdout, reports) = run_child("clean-pdf");
        assert!(
            stdout.contains("VIEWER_READY"),
            "the child never had a WebView: {stdout}"
        );
        assert!(stdout.contains("PDF_RENDERED"), "{stdout}");
        assert!(stdout.contains("CHILD_RETURNING"), "{stdout}");
        assert_eq!(reports, 0, "exit with a PDF shown left a crash report");
    }

    /// The production shape without `shutdown_webviews()`: keep the window
    /// alive, drop the Runner / App and return, so the WebView stays in the
    /// host thread-local until thread teardown. Until #397 this leak raised
    /// the teardown exception (0x87A) every time (2026-10-07: 6 of 6 debug
    /// runs, 2 of 2 release runs) and was the canary that the no-crash-report
    /// tests can fail. Since the DirectComposition device is created without a
    /// rendering device (#397, ADR 0043) the leaked WebView is released
    /// without the exception, so this now pins that: no report. It is no
    /// longer ignored: with no crash there is no ~35 MB minidump to write.
    pub fn exit_with_the_window_alive_and_no_viewer_shutdown_leaves_no_crash_report() {
        let (stdout, reports) = run_child("leak-window-alive");
        assert!(stdout.contains("VIEWER_READY"), "{stdout}");
        assert!(stdout.contains("CHILD_RETURNING"), "{stdout}");
        assert_eq!(reports, 0, "the leaked WebView left a crash report");
    }

    /// The spike's shape (2026-10-06): the window is destroyed while the
    /// WebView outlives it in a thread-local until teardown. Until #397 this
    /// left a report (0x87A) every time; since the DirectComposition device
    /// is created without a rendering device (#397, ADR 0043) the leaked
    /// WebView is released without the exception, so this pins: no report.
    /// Not ignored, for the reason given above.
    pub fn exit_with_the_webview_outliving_its_window_leaves_no_crash_report() {
        let (stdout, reports) = run_child("leak-window-destroyed");
        assert!(stdout.contains("VIEWER_READY"), "{stdout}");
        assert!(stdout.contains("CHILD_RETURNING"), "{stdout}");
        assert_eq!(reports, 0, "the destroyed-window leak left a crash report");
    }

    /// Synthetic canary, replacing the leak canaries above as the proof that
    /// the no-crash-report tests can fail: no WebView, a thread-local whose
    /// `Drop` raises 0x87A during teardown after `main` returns. The SEH
    /// filter must record it, every time.
    pub fn a_teardown_exception_after_main_leaves_a_crash_report() {
        let (stdout, reports) = run_child("teardown-exception");
        assert!(stdout.contains("CHILD_RETURNING"), "{stdout}");
        assert!(
            reports >= 1,
            "a teardown exception left no report; the no-crash-report tests prove nothing"
        );
    }

    /// The `teardown-exception` child: the same crash settings and SEH
    /// handler as the other roles, then a thread-local that raises at teardown.
    fn teardown_exception_child(dir: PathBuf) {
        use windows::Win32::System::Diagnostics::Debug::RaiseException;
        struct Raiser;
        impl Drop for Raiser {
            fn drop(&mut self) {
                // SAFETY: raises a plain exception with no arguments; the
                // installed SEH filter records it.
                unsafe { RaiseException(0x87A, 0, None) };
            }
        }
        thread_local! {
            static RAISER: std::cell::RefCell<Option<Raiser>> =
                const { std::cell::RefCell::new(None) };
        }
        noriba_gui::crash::apply_settings(noriba_gui::crash::CrashConfig {
            reports_dir: dir.join("crash-reports"),
            generate_minidump: true,
            ..noriba_gui::crash::CrashConfig::early_default()
        });
        noriba_gui::crash::install_seh_handler();
        RAISER.with(|r| *r.borrow_mut() = Some(Raiser));
        println!("CHILD_RETURNING");
    }

    /// The roles that end before the WebView is ready. `None`: not one of them.
    fn early_exit(
        role: &str,
        window: noriba_gui::window::Window,
        h: &mut noriba_gui::window::test_synth::HandlerHarness<noriba_gui::window::Runner>,
        deadline: Instant,
    ) -> Option<()> {
        use windows::Win32::UI::WindowsAndMessaging::WM_PAINT;
        match role {
            "exit-while-creating" => {
                // One frame declares the viewer and starts the environment.
                h.send(WM_PAINT, 0, 0);
                assert_eq!(window.test_viewer_phase(), "creating");
                println!("VIEWER_CREATING");
            }
            // The controller's result is held queued by a test seam: when
            // the browser process answers fast, it is queued inside the
            // `CreateCoreWebView2Controller` call and the same flush would
            // apply it, so the state this role exits in would never be seen.
            "exit-with-controller-queued" => {
                window.test_viewer_hold_controller();
                h.send(WM_PAINT, 0, 0);
                loop {
                    assert!(Instant::now() < deadline, "the controller never arrived");
                    pump_except_viewer_messages();
                    if window.test_viewer_internal_pending() > 0 {
                        if window.test_viewer_awaiting_controller() {
                            break; // the controller's result is queued
                        }
                        // The environment: apply it so the controller is asked for.
                        window.test_viewer_flush();
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                assert_eq!(window.test_viewer_phase(), "creating");
                println!("VIEWER_CONTROLLER_QUEUED");
            }
            "attach-fails" => {
                window.test_fail_next_viewer_attach();
                while window.test_viewer_phase() != "failed" {
                    assert!(Instant::now() < deadline, "the attach never failed");
                    h.send(WM_PAINT, 0, 0);
                    h.pump_all();
                    std::thread::sleep(Duration::from_millis(10));
                }
                println!("VIEWER_ATTACH_FAILED");
            }
            _ => return None,
        }
        noriba_gui::window::shutdown_webviews();
        assert_eq!(window.test_viewer_phase(), "idle", "a host survived");
        Some(())
    }

    /// Exit right after the first frame started creating the WebView (the
    /// environment has not arrived): `shutdown_webviews()` lets the creation
    /// finish (bounded) and closes it, so nothing outlives `main`.
    pub fn exit_while_the_webview_is_being_created_leaves_no_crash_report() {
        let (stdout, reports) = run_child("exit-while-creating");
        assert!(stdout.contains("VIEWER_CREATING"), "{stdout}");
        assert!(stdout.contains("CHILD_RETURNING"), "{stdout}");
        assert_eq!(reports, 0, "exit during creation left a crash report");
    }

    /// Exit with the controller's creation result queued and not applied
    /// yet (the window's `WM_NORIBA_VIEWER` never ran for it).
    pub fn exit_with_the_controller_queued_leaves_no_crash_report() {
        let (stdout, reports) = run_child("exit-with-controller-queued");
        assert!(stdout.contains("VIEWER_CONTROLLER_QUEUED"), "{stdout}");
        assert!(stdout.contains("CHILD_RETURNING"), "{stdout}");
        assert_eq!(
            reports, 0,
            "exit with a queued controller left a crash report"
        );
    }

    /// Exit after an attach failed once the WebView's visual was added: the
    /// half-made WebView was closed, so nothing outlives `main`.
    pub fn exit_after_a_failed_attach_leaves_no_crash_report() {
        let (stdout, reports) = run_child("attach-fails");
        assert!(stdout.contains("VIEWER_ATTACH_FAILED"), "{stdout}");
        assert!(stdout.contains("CHILD_RETURNING"), "{stdout}");
        assert_eq!(reports, 0, "a failed attach left a crash report");
    }

    /// Pump every message except `WM_NORIBA_VIEWER` (WM_APP + 4), so the
    /// viewer's queued callback results stay unapplied.
    fn pump_except_viewer_messages() {
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WM_APP,
        };
        const WM_NORIBA_VIEWER: u32 = WM_APP + 4;
        for (lo, hi) in [(0, WM_NORIBA_VIEWER - 1), (WM_NORIBA_VIEWER + 1, u32::MAX)] {
            let mut msg = MSG::default();
            while unsafe { PeekMessageW(&mut msg, None, lo, hi, PM_REMOVE) }.as_bool() {
                unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }

    /// The `browser-clean` child: a browser WebView on a `127.0.0.1` page,
    /// used once (navigation, script), then the production exit.
    fn browser_child(dir: PathBuf) {
        use noriba_gui::app::App;
        use noriba_gui::window::test_synth::install_handler_for_test;
        use noriba_gui::window::{Runner, Window};
        use windows::Win32::UI::WindowsAndMessaging::WM_PAINT;

        noriba_gui::crash::apply_settings(noriba_gui::crash::CrashConfig {
            reports_dir: dir.join("crash-reports"),
            generate_minidump: true,
            ..noriba_gui::crash::CrashConfig::early_default()
        });
        noriba_gui::crash::install_seh_handler();
        let http = http_fixture::HttpFixture::start();
        http.route(
            "/p",
            http_fixture::Route::html("<!doctype html><title>Exit</title><body>x</body>"),
        );
        // Opened through a redirect, so the redirect path is released too.
        http.route("/r", http_fixture::Route::redirect("/p"));
        let window = Window::create_test_with_real_proc_shown().expect("window");
        let settings = noriba_config::settings::SettingsState::default();
        let mut app = App::new_test_app_on(window, settings, Vec::new()).expect("app");
        app.test_enable_browser_webview(&dir.join("browser"));
        let tid = app.test_seed_active_terminal();
        app.open_url_in_browser(
            tid,
            noriba_viewer::web::WebUrl::parse(&http.url("/r")).unwrap(),
        );
        let mut h = install_handler_for_test(window, Runner::new(app));
        let deadline = Instant::now() + Duration::from_secs(60);
        let pump = |h: &mut noriba_gui::window::test_synth::HandlerHarness<Runner>| {
            assert!(Instant::now() < deadline, "the browser timed out");
            h.send(WM_PAINT, 0, 0);
            h.pump_all();
            std::thread::sleep(Duration::from_millis(10));
        };
        while window.test_browser_phase(tid) != "ready" {
            pump(&mut h);
        }
        let id = window.test_browser_eval(tid, "document.title");
        assert_ne!(id, 0);
        while window.test_browser_eval_result(id).is_none() {
            pump(&mut h);
        }
        assert!(
            http.hits().iter().any(|p| p == "/p"),
            "the page was not served"
        );
        println!("BROWSER_READY");
        noriba_gui::window::shutdown_webviews();
        assert_eq!(window.test_browser_view_count(), 0, "a view survived");
        drop(h.into_handler());
        println!("CHILD_RETURNING");
    }

    /// The child: a real-proc window, an App with the WebView enabled on a
    /// temp data folder, a viewer opened on a Markdown file (`clean-pdf`: a
    /// one-page PDF, waited for until a page canvas exists), wait until the
    /// page is ready, drive the mouse / key / script paths once, then end as `role` says and return from `main`.
    pub fn child(role: &str, dir: PathBuf) {
        if role == "browser-clean" {
            return browser_child(dir);
        }
        if role == "teardown-exception" {
            return teardown_exception_child(dir);
        }
        use noriba_gui::app::App;
        use noriba_gui::window::test_synth::install_handler_for_test;
        use noriba_gui::window::{Runner, Window};

        noriba_gui::crash::apply_settings(noriba_gui::crash::CrashConfig {
            reports_dir: dir.join("crash-reports"),
            generate_minidump: true,
            ..noriba_gui::crash::CrashConfig::early_default()
        });
        noriba_gui::crash::install_seh_handler();

        let doc = if role == "clean-pdf" {
            let doc = dir.join("r.pdf");
            std::fs::write(&doc, noriba_viewer::test_pdf::simple_text(1)).unwrap();
            doc
        } else {
            let doc = dir.join("a.md");
            std::fs::write(&doc, "# Exit\n\nbody\n").unwrap();
            doc
        };
        let window = Window::create_test_with_real_proc_shown().expect("window");
        let settings = noriba_config::settings::SettingsState::default();
        let mut app = App::new_test_app_on(window, settings, Vec::new()).expect("app");
        app.test_enable_viewer_webview(&dir.join("webview2"));
        let tid = app.test_seed_active_terminal();
        app.open_viewer(tid, doc);
        let mut h = install_handler_for_test(window, Runner::new(app));
        let deadline = Instant::now() + Duration::from_secs(60);
        if let Some(()) = early_exit(role, window, &mut h, deadline) {
            // As in production: the window stays alive, the App is dropped.
            drop(h.into_handler());
            println!("CHILD_RETURNING");
            return;
        }
        while window.test_viewer_phase() != "ready" {
            if let Some(msg) = window.test_viewer_failure() {
                panic!("WebView2 failed: {msg}");
            }
            assert!(
                Instant::now() < deadline,
                "WebView2 was not created in 60 s"
            );
            h.send(windows::Win32::UI::WindowsAndMessaging::WM_PAINT, 0, 0);
            h.pump_all();
            std::thread::sleep(Duration::from_millis(10));
        }
        // Use every WebView2 callback / call family before ending, so the
        // exit proves they are all released: ExecuteScript, WebMessageReceived
        // (page ready), WebResourceRequested (shell + document), the mouse
        // path (SendMouseInput, CursorChanged) and AcceleratorKeyPressed's
        // router path (a KeyDown event of a noriba chord).
        while !window.test_viewer_page_ready() {
            assert!(Instant::now() < deadline, "the page was never ready");
            h.send(windows::Win32::UI::WindowsAndMessaging::WM_PAINT, 0, 0);
            h.pump_all();
            std::thread::sleep(Duration::from_millis(10));
        }
        {
            use windows::Win32::UI::WindowsAndMessaging::{
                WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
            };
            let (l, t, r, b) = window.test_viewer_bounds_px().expect("viewer bounds");
            let (x, y) = ((l + r) / 2, (t + b) / 2);
            h.mouse(WM_MOUSEMOVE, x, y, 0);
            h.mouse(WM_LBUTTONDOWN, x, y, 0x0001);
            h.mouse(WM_LBUTTONUP, x, y, 0);
            h.wheel(-120, x, y, 0);
        }
        window.test_push_viewer_event(noriba_gui::window::ViewerEvent::KeyDown {
            vk: 0x45,
            mods: 0x1 | 0x4,
            sys: false,
        });
        let id = window.test_viewer_eval_start("1").expect("a ready WebView");
        while window.test_viewer_eval_result(id).is_none() {
            assert!(Instant::now() < deadline, "the script never answered");
            h.send(windows::Win32::UI::WindowsAndMessaging::WM_PAINT, 0, 0);
            h.pump_all();
            std::thread::sleep(Duration::from_millis(10));
        }
        if role == "clean-pdf" {
            // pdf.js is imported lazily: wait until it rendered a page.
            loop {
                let id = window
                    .test_viewer_eval_start(
                        "document.querySelectorAll('#pdf-root .page canvas').length",
                    )
                    .expect("a ready WebView");
                let result = loop {
                    if let Some(r) = window.test_viewer_eval_result(id) {
                        break r;
                    }
                    assert!(Instant::now() < deadline, "the script never answered");
                    h.send(windows::Win32::UI::WindowsAndMessaging::WM_PAINT, 0, 0);
                    h.pump_all();
                    std::thread::sleep(Duration::from_millis(10));
                };
                if result != "0" {
                    break;
                }
                assert!(Instant::now() < deadline, "the PDF never rendered");
            }
            println!("PDF_RENDERED");
        }
        let (version, _) = window.test_viewer_runtime().expect("a ready WebView");
        println!("VIEWER_READY runtime={version}");
        match role {
            // Production (`main_windows.rs`): `post_quit` only posts WM_QUIT,
            // the event loop returns with the main window still alive, then
            // `shutdown_webviews()` and `drop(runner)`. The window is never
            // destroyed, so no WM_NCDESTROY can close the WebView for us.
            "clean" | "clean-pdf" => {
                noriba_gui::window::shutdown_webviews();
                assert_eq!(window.test_viewer_phase(), "idle", "a host survived");
                assert!(window.test_viewer_runtime().is_none(), "a WebView survived");
                drop(h.into_handler());
            }
            // Production shape without the fix: window alive, no
            // `shutdown_webviews()`, Runner / App dropped; the WebView stays
            // in the host thread-local until thread teardown.
            "leak-window-alive" => drop(h.into_handler()),
            // The spike's shape: the window is destroyed while the WebView
            // stays in a thread-local (moved out of the host map so the
            // window's WM_NCDESTROY cannot close it), released at teardown.
            "leak-window-destroyed" => {
                window.test_viewer_leak_past_destroy();
                drop(h);
            }
            other => panic!("unknown role {other}"),
        }
        println!("CHILD_RETURNING");
    }
}

#[cfg(target_os = "windows")]
const TESTS: &[noriba_gui::test_runner::MainThreadTest] = &[
    noriba_gui::test_runner::MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..noriba_gui::test_runner::test(
            "exit_after_viewer_shutdown_leaves_no_crash_report",
            exit::exit_after_viewer_shutdown_leaves_no_crash_report,
        )
    },
    noriba_gui::test_runner::MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..noriba_gui::test_runner::test(
            "exit_after_browser_shutdown_leaves_no_crash_report",
            exit::exit_after_browser_shutdown_leaves_no_crash_report,
        )
    },
    noriba_gui::test_runner::MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..noriba_gui::test_runner::test(
            "exit_while_a_pdf_is_shown_leaves_no_crash_report",
            exit::exit_while_a_pdf_is_shown_leaves_no_crash_report,
        )
    },
    noriba_gui::test_runner::MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..noriba_gui::test_runner::test(
            "exit_while_the_webview_is_being_created_leaves_no_crash_report",
            exit::exit_while_the_webview_is_being_created_leaves_no_crash_report,
        )
    },
    noriba_gui::test_runner::MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..noriba_gui::test_runner::test(
            "exit_with_the_controller_queued_leaves_no_crash_report",
            exit::exit_with_the_controller_queued_leaves_no_crash_report,
        )
    },
    noriba_gui::test_runner::MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..noriba_gui::test_runner::test(
            "exit_after_a_failed_attach_leaves_no_crash_report",
            exit::exit_after_a_failed_attach_leaves_no_crash_report,
        )
    },
    noriba_gui::test_runner::MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..noriba_gui::test_runner::test(
            "exit_with_the_window_alive_and_no_viewer_shutdown_leaves_no_crash_report",
            exit::exit_with_the_window_alive_and_no_viewer_shutdown_leaves_no_crash_report,
        )
    },
    noriba_gui::test_runner::MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..noriba_gui::test_runner::test(
            "exit_with_the_webview_outliving_its_window_leaves_no_crash_report",
            exit::exit_with_the_webview_outliving_its_window_leaves_no_crash_report,
        )
    },
    noriba_gui::test_runner::MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..noriba_gui::test_runner::test(
            "a_teardown_exception_after_main_leaves_a_crash_report",
            exit::a_teardown_exception_after_main_leaves_a_crash_report,
        )
    },
];

#[cfg(target_os = "windows")]
fn main() {
    if let Ok(role) = std::env::var(exit::ROLE_ENV) {
        let dir = std::path::PathBuf::from(std::env::var(exit::DIR_ENV).expect("dir"));
        exit::child(&role, dir);
        return;
    }
    noriba_gui::test_runner::run(TESTS);
}

#[cfg(not(target_os = "windows"))]
fn main() {
    noriba_gui::test_runner::run(&[]);
}
