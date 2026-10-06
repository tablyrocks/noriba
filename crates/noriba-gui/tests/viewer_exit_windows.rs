//! v0.5.0 plan 2 (spec §11 step 0, §9.4): a WebView2 created and then shut
//! down leaves no crash report when the process returns from `main`.
//! WebView2 COM objects alive at process teardown raise an exception
//! (0x87A, spike 2026-10-06) that noriba's SEH filter records as a crash,
//! so the child returns from a real `main` exactly like `main_windows.rs`.
//! `harness = false`: the child role runs on the main thread of this binary.

#[cfg(target_os = "windows")]
mod exit {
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

    pub fn exit_after_viewer_shutdown_leaves_no_crash_report() {
        let (stdout, reports) = run_child("clean");
        assert!(
            stdout.contains("VIEWER_READY"),
            "the child never had a WebView: {stdout}"
        );
        assert!(stdout.contains("CHILD_RETURNING"), "{stdout}");
        assert_eq!(reports, 0, "exit left a crash report");
    }

    /// Self-check that the test above can fail: skipping the shutdown must
    /// leave a report (spike 2: 3 of 3 runs; the child exits with 0x87A).
    /// Ignored because it writes a ~35 MB minidump into a temp folder.
    pub fn exit_without_viewer_shutdown_leaves_a_crash_report() {
        let (stdout, reports) = run_child("leak");
        assert!(stdout.contains("VIEWER_READY"), "{stdout}");
        assert!(
            reports >= 1,
            "the leak control left no report; the clean test proves nothing"
        );
    }

    /// The child: a real-proc window, an App with the WebView enabled on a
    /// temp data folder, a viewer opened on a Markdown file, wait until the
    /// page is ready, then shut down (or not) and return from `main`.
    pub fn child(role: &str, dir: PathBuf) {
        use noriba_gui::app::App;
        use noriba_gui::window::test_synth::install_handler_for_test;
        use noriba_gui::window::{Runner, Window};

        noriba_gui::crash::apply_settings(noriba_gui::crash::CrashConfig {
            reports_dir: dir.join("crash-reports"),
            generate_minidump: true,
            ..noriba_gui::crash::CrashConfig::early_default()
        });
        noriba_gui::crash::install_seh_handler();

        let doc = dir.join("a.md");
        std::fs::write(&doc, "# Exit\n\nbody\n").unwrap();
        let window = Window::create_test_with_real_proc_shown().expect("window");
        let settings = noriba_config::settings::SettingsState::default();
        let mut app = App::new_test_app_on(window, settings, Vec::new()).expect("app");
        app.test_enable_viewer_webview(&dir.join("webview2"));
        let tid = app.test_seed_active_terminal();
        app.open_viewer(tid, doc);
        let mut h = install_handler_for_test(window, Runner::new(app));
        let deadline = Instant::now() + Duration::from_secs(60);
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
        let (version, _) = window.test_viewer_runtime().expect("a ready WebView");
        println!("VIEWER_READY runtime={version}");
        if role == "clean" {
            noriba_gui::window::shutdown_viewers();
            drop(h);
        } else {
            // As before the fix: the window is destroyed (as when the event
            // loop ends) while the WebView stays in a thread-local, released
            // only at thread teardown. A WebView that outlives `main` with its
            // window still alive raised nothing in this setup (2026-10-07).
            window.test_viewer_leak_past_destroy();
            drop(h);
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
        ..noriba_gui::test_runner::ignored_test(
            "exit_without_viewer_shutdown_leaves_a_crash_report",
            exit::exit_without_viewer_shutdown_leaves_a_crash_report,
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
