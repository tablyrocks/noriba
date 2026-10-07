//! v0.5.0 plan 3 (spec §9.4): quitting with a viewer WKWebView leaves no
//! crash report and no WebContent process behind. The macOS twin of
//! `viewer_exit_windows.rs`: the parent re-executes this binary as a child
//! in a role (temp `HOME`, crash reports in a temp folder), and the child
//! quits for real through `Window::post_quit` -> `NSApplication terminate:`
//! -> `applicationShouldTerminate:` (confirmed) -> `applicationWillTerminate:`
//! -> `exit(0)`. Only the child terminates.
//!
//! The WebContent pid comes from WebKit's private `_webProcessIdentifier`
//! (the same seam MEV-033 uses). WebContent is an XPC service, a child of
//! launchd rather than of the test process, so `pgrep -P` cannot find it;
//! when WebKit stops answering that selector the child prints `pid=none`
//! and the clean tests fail (the record-only `leak` role just prints it).
//!
//! `harness = false`: the child runs AppKit on the process main thread.

#[cfg(target_os = "macos")]
mod exit {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    pub const ROLE_ENV: &str = "NORIBA_VIEWER_EXIT_ROLE";
    pub const DIR_ENV: &str = "NORIBA_VIEWER_EXIT_DIR";

    /// How long the page may take to be ready (the first WKWebView of a
    /// process loads WebKit's frameworks).
    const PAGE_WAIT: Duration = Duration::from_secs(60);

    fn reports_in(dir: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .map(|d| {
                d.filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "json"))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// What one child run left behind.
    struct Outcome {
        code: Option<i32>,
        stdout: String,
        reports: Vec<PathBuf>,
        /// The page's WebContent pid, if WebKit reported one.
        web_pid: Option<libc::pid_t>,
        /// Whether that process was gone within 10 s of the child's exit.
        web_gone: Option<bool>,
    }

    fn process_gone(pid: libc::pid_t) -> bool {
        // SAFETY: kill(2) with signal 0 only checks for existence.
        let r = unsafe { libc::kill(pid, 0) };
        r == -1 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    }

    /// Run this binary as a child in `role` with a temp `HOME`.
    fn run_child(role: &str) -> Outcome {
        let tmp = tempfile::tempdir().expect("tempdir");
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let out = Command::new(std::env::current_exe().expect("exe"))
            .env(ROLE_ENV, role)
            .env(DIR_ENV, tmp.path())
            .env("HOME", &home)
            .stdin(Stdio::null())
            .stderr(Stdio::inherit())
            .output()
            .expect("child");
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let web_pid = stdout
            .lines()
            .find_map(|l| l.strip_prefix("VIEWER_READY pid="))
            .and_then(|p| p.trim().parse::<libc::pid_t>().ok())
            .filter(|p| *p > 0);
        let web_gone = web_pid.map(|pid| {
            // XPC tears the service down once its client is gone; give it
            // a moment.
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                if process_gone(pid) {
                    return true;
                }
                if Instant::now() >= deadline {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        // The signal handler writes before it re-raises, so the files are
        // complete once the child has exited.
        let reports = reports_in(&tmp.path().join("crash-reports"));
        Outcome {
            code: out.status.code(),
            stdout,
            reports,
            web_pid,
            web_gone,
        }
    }

    fn assert_clean_exit(role: &str) {
        let o = run_child(role);
        assert!(
            o.stdout.contains("VIEWER_READY"),
            "the child never had a ready page: {}",
            o.stdout
        );
        assert!(
            o.stdout.contains("WILL_TERMINATE page_released=true"),
            "applicationWillTerminate: did not release the page: {}",
            o.stdout
        );
        assert!(
            !o.stdout.contains("TERMINATE_RETURNED"),
            "terminate: did not exit: {}",
            o.stdout
        );
        assert_eq!(o.code, Some(0), "exit status; stdout: {}", o.stdout);
        assert!(o.reports.is_empty(), "crash reports: {:?}", o.reports);
        // VIEW-022 claims the WebContent process is gone, so a missing pid
        // (WebKit no longer answering `_webProcessIdentifier`) fails rather
        // than skipping the check; MEV-033 pins the same seam.
        let pid = o.web_pid.unwrap_or_else(|| {
            panic!(
                "no WebContent pid from WebKit (_webProcessIdentifier): {}",
                o.stdout
            )
        });
        assert_eq!(
            o.web_gone,
            Some(true),
            "WebContent process {pid} outlived the child"
        );
    }

    /// VIEW-022 (macOS): quitting with the page focused.
    pub fn quitting_with_the_page_focused_leaves_no_crash_report_or_web_process() {
        assert_clean_exit("clean");
    }

    /// VIEW-022 (macOS): quitting from the ExitApp sheet (the ✕ with a live
    /// terminal) attached over a focused page, by clicking its Quit button.
    pub fn quitting_from_the_exit_app_sheet_over_a_focused_page_leaves_no_crash_report_or_web_process()
     {
        assert_clean_exit("sheet");
    }

    /// Record-only self-check: the same quit with `applicationWillTerminate:`
    /// skipping the release (`viewer::test_skip_shutdown_on_terminate`).
    /// spike M6 found exiting without the release harmless, so this asserts
    /// only that the child really skipped the release and prints the exit
    /// status, report count and WebContent state; it is not a proof that
    /// the clean test can fail.
    /// 2026-10-07 (M1 Pro, debug): exit 0, 0 reports, WebContent gone.
    pub fn quitting_without_releasing_the_page_is_recorded() {
        let o = run_child("leak");
        assert!(o.stdout.contains("VIEWER_READY"), "{}", o.stdout);
        assert!(
            o.stdout.contains("WILL_TERMINATE page_released=false"),
            "the leak role must keep the page: {}",
            o.stdout
        );
        println!(
            "leak: exit={:?} reports={} web_pid={:?} web_gone={:?}",
            o.code,
            o.reports.len(),
            o.web_pid,
            o.web_gone
        );
    }

    /// The child: the real window stack (`MacHarness`) with the viewer on a
    /// Markdown file, the page ready and focused (and in `sheet` the ExitApp
    /// sheet attached over it), then a real quit. Never returns.
    pub fn child(role: &str, dir: PathBuf) -> ! {
        use noriba_gui::platform::macos::side_effects;
        use noriba_gui::platform::macos::test_synth::events;
        use noriba_gui::platform::macos::test_synth::{HarnessDir, MacHarness};
        use noriba_gui::platform::macos::viewer;
        use noriba_gui::widget_id::WidgetId;
        use objc2_app_kit::{
            NSApplicationWillTerminateNotification, NSEventModifierFlags, NSEventType,
        };
        use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol, NSPoint};

        noriba_gui::crash::apply_settings(noriba_gui::crash::CrashConfig {
            reports_dir: dir.join("crash-reports"),
            ..noriba_gui::crash::CrashConfig::early_default()
        });
        noriba_gui::crash::install_signal_handler();

        let harness_dir = HarnessDir::new();
        let doc = harness_dir.path().join("a.md");
        std::fs::write(&doc, "# Exit\n\nbody\n").unwrap();
        let h = MacHarness::boot_with_viewer(harness_dir);
        let tid = h.with_app(|a| a.test_seed_active_terminal());
        h.with_app(|a| a.open_viewer(tid, doc));
        h.render();
        let services = h.main_window_services();
        let deadline = Instant::now() + PAGE_WAIT;
        while !services.test_viewer_page_ready() {
            assert!(Instant::now() < deadline, "the page was never ready");
            h.pump();
        }
        assert_eq!(h.page_eval("1"), "1", "the page runs scripts");
        h.with_app(|a| a.set_viewer_focused(true));
        h.render();
        h.pump_until("page focused", |h| h.main.container.page_has_focus());
        let page = services.test_viewer_page().expect("a page");
        let sel = objc2::sel!(_webProcessIdentifier);
        let pid: libc::pid_t = if page.respondsToSelector(sel) {
            // SAFETY: a WKWebView getter taking no arguments, returning pid_t.
            unsafe { objc2::msg_send![&*page, _webProcessIdentifier] }
        } else {
            0
        };
        drop(page);
        if role == "sheet" {
            // The ✕ with a live terminal: ExitApp as a sheet over the page.
            let window: &objc2_app_kit::NSWindow = &h.main.window;
            // SAFETY: TerminalView implements `windowShouldClose:`.
            let close: bool =
                unsafe { objc2::msg_send![h.view_object(), windowShouldClose: window] };
            assert!(!close, "the ✕ asks first");
            h.wait_for_sheets(1);
            assert!(
                h.with_app(|a| a.modal_stack().last().map(|m| m.form.kind_name()))
                    == Some("ExitApp")
            );
        }
        if role == "leak" {
            viewer::test_skip_shutdown_on_terminate();
        }
        if pid > 0 {
            println!("VIEWER_READY pid={pid}");
        } else {
            println!("VIEWER_READY pid=none");
        }

        // Registered after the app delegate, so in practice it runs after
        // `applicationWillTerminate:` and sees what that left.
        let probe = services.clone();
        let block = block2::RcBlock::new(move |_note: std::ptr::NonNull<NSNotification>| {
            println!(
                "WILL_TERMINATE page_released={}",
                probe.test_viewer_page().is_none()
            );
        });
        // SAFETY: a valid name; no queue, so the block runs synchronously
        // on the posting (main) thread.
        let token = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(NSApplicationWillTerminateNotification),
                None,
                None,
                &block,
            )
        };
        std::mem::forget(token);

        // The real quit: record mode off, so `post_quit` sets
        // QUIT_CONFIRMED and queues `NSApp terminate:`, which exits. With
        // the sheet, through ExitApp's Quit button clicked on the sheet
        // (the production path: ExitApp is popped and its sheet ended
        // before the queued `terminate:` runs; a `terminate:` sent while a
        // sheet is still attached was seen to be ignored by AppKit, without
        // even asking `applicationShouldTerminate:`, 2026-10-07).
        side_effects::record_for_test(false);
        if role == "sheet" {
            let id = WidgetId::ModalDestructiveButton;
            h.pump_until("the sheet painted Quit", |h| {
                h.with_app(|a| a.test_modal_widget_center_px(&id).is_some())
            });
            let (x, y) = h
                .with_app(|a| a.test_modal_widget_center_px(&id))
                .expect("painted");
            let sheet = h.sheet(0).expect("sheet");
            let scale = sheet.backingScaleFactor();
            let view = sheet.contentView().expect("ModalView");
            let p = view.convertPoint_toView(
                NSPoint::new(f64::from(x) / scale, f64::from(y) / scale),
                None,
            );
            for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
                sheet.sendEvent(&events::mouse(
                    kind,
                    sheet.windowNumber(),
                    p,
                    NSEventModifierFlags::empty(),
                    1,
                ));
            }
        } else {
            services.post_quit();
        }
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            h.pump();
        }
        println!("TERMINATE_RETURNED");
        std::process::exit(3);
    }
}

#[cfg(target_os = "macos")]
const TESTS: &[noriba_gui::test_runner::MainThreadTest] = &[
    noriba_gui::test_runner::MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..noriba_gui::test_runner::test(
            "quitting_with_the_page_focused_leaves_no_crash_report_or_web_process",
            exit::quitting_with_the_page_focused_leaves_no_crash_report_or_web_process,
        )
    },
    noriba_gui::test_runner::MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..noriba_gui::test_runner::test(
            "quitting_from_the_exit_app_sheet_over_a_focused_page_leaves_no_crash_report_or_web_process",
            exit::quitting_from_the_exit_app_sheet_over_a_focused_page_leaves_no_crash_report_or_web_process,
        )
    },
    noriba_gui::test_runner::MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..noriba_gui::test_runner::ignored_test(
            "quitting_without_releasing_the_page_is_recorded",
            exit::quitting_without_releasing_the_page_is_recorded,
        )
    },
];

#[cfg(target_os = "macos")]
fn main() {
    if let Ok(role) = std::env::var(exit::ROLE_ENV) {
        let dir = std::path::PathBuf::from(std::env::var(exit::DIR_ENV).expect("dir"));
        exit::child(&role, dir);
    }
    noriba_gui::test_runner::run(TESTS);
}

#[cfg(not(target_os = "macos"))]
fn main() {
    noriba_gui::test_runner::run(&[]);
}
