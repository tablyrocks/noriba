//! Rust panic hook (v0.4.8, spec §4.1) — installs early, before settings.toml
//! loads, using `CrashConfig::early_default()` until `apply_settings_inner`
//! swaps in the real config once settings finish loading (two-phase install).

use std::sync::{LazyLock, Mutex, Once, RwLock};

use noriba_config::crash_report::{BacktraceFrame, PanicLocation, TriggerKind};

use super::{CrashConfig, writer};

/// Prevents the crash writer from double-firing (a Rust panic during SEH
/// cleanup, or vice versa). Shared with the SEH filter (Task 13).
pub(super) static CRASH_ONCE: Once = Once::new();

/// Runtime config the panic hook reads. Seeded with `CrashConfig::early_default()`
/// so it's readable before `apply_settings_inner` runs; writes happen once at
/// startup, so a read-mostly `RwLock` is fine. `CrashConfig::early_default()`
/// calls `noriba_config::paths::config_dir()` (not a const fn), hence `LazyLock`.
static CFG: LazyLock<RwLock<CrashConfig>> =
    LazyLock::new(|| RwLock::new(CrashConfig::early_default()));

/// Report path stashed by whichever hook wins `CRASH_ONCE`, read back by
/// `show_message_box_with_report_path`.
static LAST_REPORT_PATH: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

/// Installs the Rust panic hook. Safe to call before settings.toml has
/// loaded — any panic that fires before `apply_settings_inner` runs against
/// `CrashConfig::early_default()`.
pub fn install_panic_hook_early() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // 0) Claim the crash for the panic report. This also tells the unix
        //    signal handler a report is already being written (the abort a
        //    panic can end in must not add a second report); conversely, if
        //    a signal handler on another thread claimed it first, no second
        //    report is written here.
        let claimed = super::claim_crash_in_progress();
        // What may be recorded about this panic (#337). Every step below but
        // the standard hook uses this value and never `info`.
        let summary = summarize(info);
        // 1) Log via tracing — keeps a record even if the writer below fails.
        log_panic(&summary);

        // 2) Write the crash report at most once per process (CRASH_ONCE is
        //    shared with the SEH filter for the same reason).
        write_report_once(&CRASH_ONCE, claimed, || {
            let Ok(cfg) = CFG.read() else {
                return;
            };
            let backtrace = std::backtrace::Backtrace::force_capture();
            let trigger = TriggerKind::RustPanic {
                message: summary.message.to_string(),
                location: summary.location.clone(),
                backtrace: parse_backtrace(&backtrace),
            };
            // Best-effort: a writer failure must not stop the panic hook.
            if let Ok(path) = writer::write_crash_report(&cfg, trigger, None) {
                stash_last_report_path(path);
            }
        });

        // 3) Standard stderr dump, same as before v0.4.8. stderr is the only
        //    place that gets the full message (#337).
        default_hook(info);

        // #144: remove the tray icon before the dialog (exit(1) below leaves a ghost icon).
        #[cfg(target_os = "windows")]
        crate::platform::windows::remove_status_item_for_crash();

        // 4) User-facing dialog, now including the report path when available.
        #[cfg(target_os = "windows")]
        show_message_box_with_report_path(&summary, get_last_report_path());
        #[cfg(target_os = "macos")]
        {
            let message = fatal_error_message(
                &location_text(summary.location.as_ref()),
                summary.message,
                get_last_report_path().as_deref(),
            );
            match DIALOG_PRESENTER.get() {
                Some(present) => present(FATAL_ERROR_TITLE, &message),
                None => super::panic_dialog_macos::show_panic_dialog(&message),
            }
        }

        // 5) Force exit — unwinding back into the message loop would leave
        //    the window in a broken state.
        std::process::exit(1);
    }));
}

thread_local! {
    /// Lock-free, allocation-free re-entry guard for `CRASH_ONCE` (#23).
    /// Placed in native TLS (`const { Cell::new(false) }`) so a Windows SEH
    /// filter firing on a thread already inside `CRASH_ONCE.call_once` can
    /// detect re-entry safely without deadlocking.
    static IN_CRASH_ONCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct CrashOnceGuard;

impl CrashOnceGuard {
    fn enter() -> Self {
        IN_CRASH_ONCE.set(true);
        Self
    }
}

impl Drop for CrashOnceGuard {
    fn drop(&mut self) {
        IN_CRASH_ONCE.set(false);
    }
}

/// Runs `write` inside `once.call_once`, skipping same-thread re-entry (#23).
/// Cross-thread callers still block on `once.call_once` until the in-flight
/// crash report finishes.
pub(super) fn run_in_crash_once(once: &Once, write: impl FnOnce()) {
    if IN_CRASH_ONCE.get() {
        return;
    }
    once.call_once(|| {
        let _guard = CrashOnceGuard::enter();
        write();
    });
}

/// Runs `write` at most once per `once`, and only when this hook won the
/// crash claim (`claimed`). A lost claim never touches `once`, so it cannot
/// consume the Once on behalf of the winning thread (which would leave the
/// crash with zero reports).
fn write_report_once(once: &Once, claimed: bool, write: impl FnOnce()) {
    if claimed {
        run_in_crash_once(once, write);
    }
}

pub(super) fn stash_last_report_path(path: std::path::PathBuf) {
    if let Ok(mut guard) = LAST_REPORT_PATH.lock() {
        *guard = Some(path);
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(super) fn get_last_report_path() -> Option<std::path::PathBuf> {
    LAST_REPORT_PATH.lock().ok().and_then(|g| g.clone())
}

/// Snapshot of the current runtime config, for the SEH filter (Windows)
/// and `prepared::refresh_prepared_context` (unix).
pub(super) fn cfg() -> Option<CrashConfig> {
    CFG.read().ok().map(|g| g.clone())
}

/// Second phase of the two-phase install: swaps in the settings.toml-derived
/// config. Called from `crash::apply_settings`.
pub(super) fn apply_settings_inner(new_cfg: CrashConfig) {
    if let Ok(mut guard) = CFG.write() {
        *guard = new_cfg;
    }
}

/// Text recorded in place of a panic message that was built at run time (#337).
pub const WITHHELD_MESSAGE: &str = "<panic message withheld: it was built at run time>";

/// The part of a panic payload that may be recorded (#337): a `&'static str`
/// is a compile-time text and is kept; a `String` was built at run time and can
/// hold a secret, so it is withheld; anything else is named as a non-string payload.
fn recordable_message(payload: &(dyn std::any::Any + Send)) -> &'static str {
    if let Some(text) = payload.downcast_ref::<&'static str>() {
        text
    } else if payload.is::<String>() {
        WITHHELD_MESSAGE
    } else {
        "<non-string panic payload>"
    }
}

/// What the hook records about a panic (#337): where it happened and the
/// recordable part of its message. The log line, the report and the dialog are
/// built from this value only; `PanicHookInfo` goes to `summarize` and to the
/// standard hook (stderr) and nowhere else.
struct PanicSummary {
    location: Option<PanicLocation>,
    message: &'static str,
}

fn summarize(info: &std::panic::PanicHookInfo) -> PanicSummary {
    PanicSummary {
        location: info.location().map(location_to_panic_location),
        message: recordable_message(info.payload()),
    }
}

/// `file:line:column` of the panic, or `<unknown location>`.
fn location_text(location: Option<&PanicLocation>) -> String {
    location
        .map(|l| format!("{}:{}:{}", l.file, l.line, l.column))
        .unwrap_or_else(|| "<unknown location>".to_string())
}

fn log_panic(summary: &PanicSummary) {
    tracing::error!(
        location = %location_text(summary.location.as_ref()),
        message = summary.message,
        "noriba panicked"
    );
}

fn location_to_panic_location(l: &std::panic::Location<'_>) -> PanicLocation {
    PanicLocation {
        file: l.file().to_string(),
        line: l.line(),
        column: l.column(),
    }
}

/// Best-effort text parse of `Backtrace::force_capture()`'s `Display` output.
/// `std::backtrace` has no structured-access API yet, so this only recovers
/// the symbol name from frame header lines ("  N: symbol") and skips the
/// "at file:line:col" continuation lines — file/line stay `None`.
fn parse_backtrace(bt: &std::backtrace::Backtrace) -> Vec<BacktraceFrame> {
    bt.to_string()
        .lines()
        .enumerate()
        .filter_map(|(i, line)| parse_frame_line(i as u32, line))
        .collect()
}

fn parse_frame_line(index: u32, line: &str) -> Option<BacktraceFrame> {
    let trimmed = line.trim_start();
    let digits_end = trimmed.find(|c: char| !c.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let symbol = trimmed[digits_end..].strip_prefix(": ")?.trim();
    if symbol.is_empty() {
        return None;
    }
    Some(BacktraceFrame {
        index,
        symbol: Some(symbol.to_string()),
        file: None,
        line: None,
    })
}

/// Title of the fatal-error dialog, shared by the Windows `MessageBoxW`
/// and the macOS `CFUserNotification` alert.
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) const FATAL_ERROR_TITLE: &str = "noriba - fatal error";

/// Body of the fatal-error dialog (v0.4.8 wording; spec §3-5 keeps it
/// identical on macOS). `report_path` is the crash report the writer just
/// saved, when it succeeded.
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) fn fatal_error_message(
    location: &str,
    message: &'static str,
    report_path: Option<&std::path::Path>,
) -> String {
    let report_line = report_path
        .map(|p| format!("\n\nA crash report has been saved to:\n{}", p.display()))
        .unwrap_or_default();
    format!(
        "noriba encountered a fatal error and must exit.\n\n\
         Location: {}\n\n\
         Details: {}{}",
        location, message, report_line
    )
}

/// Test-only replacement for the fatal-error `MessageBoxW` (v0.4.17 CRASH-002).
/// Never set by the product.
#[cfg(any(target_os = "windows", target_os = "macos"))]
static DIALOG_PRESENTER: std::sync::OnceLock<fn(&str, &str)> = std::sync::OnceLock::new();

/// Test-only: show the fatal-error dialog through `f(title, body)` instead of
/// `MessageBoxW`. The first call wins (the hook ends the process anyway).
#[cfg(any(target_os = "windows", target_os = "macos"))]
#[doc(hidden)]
pub fn set_panic_dialog_presenter_for_test(f: fn(&str, &str)) {
    let _ = DIALOG_PRESENTER.set(f);
}

/// Enhanced `MessageBoxW` (formerly `main.rs::install_panic_hook`,
/// crates/noriba-gui/src/main.rs:663-717) that appends the crash report path
/// when the writer succeeded, falling back to the v0.3.3 message otherwise.
#[cfg(target_os = "windows")]
fn show_message_box_with_report_path(
    summary: &PanicSummary,
    report_path: Option<std::path::PathBuf>,
) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_TASKMODAL, MessageBoxW};
    use windows::core::PCWSTR;

    let full_msg = fatal_error_message(
        &location_text(summary.location.as_ref()),
        summary.message,
        report_path.as_deref(),
    );

    if let Some(present) = DIALOG_PRESENTER.get() {
        present(FATAL_ERROR_TITLE, &full_msg);
        return;
    }

    let msg_utf16: Vec<u16> = full_msg.encode_utf16().chain(std::iter::once(0)).collect();
    let title_utf16: Vec<u16> = FATAL_ERROR_TITLE
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        MessageBoxW(
            None,
            PCWSTR(msg_utf16.as_ptr()),
            PCWSTR(title_utf16.as_ptr()),
            MB_OK | MB_ICONERROR | MB_TASKMODAL,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // CFG and LAST_REPORT_PATH are process-global statics; serialize this
    // module's tests so they don't race each other (same pattern as Task 10).
    static TEST_GUARD: Mutex<()> = Mutex::new(());

    #[test]
    fn panic_report_is_skipped_when_another_hook_already_claimed_the_crash() {
        let ran = std::cell::Cell::new(false);
        write_report_once(&Once::new(), false, || ran.set(true));
        assert!(!ran.get(), "a lost claim must not write a second report");

        write_report_once(&Once::new(), true, || ran.set(true));
        assert!(ran.get(), "the single-crash case still writes");

        let count = std::cell::Cell::new(0);
        let once = Once::new();
        write_report_once(&once, true, || count.set(count.get() + 1));
        write_report_once(&once, true, || count.set(count.get() + 1));
        assert_eq!(count.get(), 1, "Once still bounds it to one report");

        // A lost claim must not consume the Once: a later winning writer
        // (the thread that owns the crash) still has to write its report.
        let once = Once::new();
        let ran = std::cell::Cell::new(false);
        write_report_once(&once, false, || ran.set(true));
        assert!(!ran.get());
        write_report_once(&once, true, || ran.set(true));
        assert!(ran.get(), "a lost claim must leave the Once unconsumed");
    }

    #[test]
    fn cfg_returns_early_default_before_apply_settings() {
        let _guard = TEST_GUARD.lock().unwrap();
        apply_settings_inner(CrashConfig::early_default());

        let c = cfg();
        assert!(c.is_some());
        let c = c.unwrap();
        assert!(c.enabled);
        assert_eq!(c.retention_count, 20);
    }

    #[test]
    fn apply_settings_updates_cfg() {
        let _guard = TEST_GUARD.lock().unwrap();
        let mut new_cfg = CrashConfig::early_default();
        new_cfg.retention_count = 42;
        apply_settings_inner(new_cfg);
        let c = cfg().unwrap();
        assert_eq!(c.retention_count, 42);
        // Restore for other tests.
        apply_settings_inner(CrashConfig::early_default());
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[test]
    fn stash_and_get_last_report_path_roundtrip() {
        let _guard = TEST_GUARD.lock().unwrap();
        stash_last_report_path(std::path::PathBuf::from("C:\\test\\path.json"));
        let got = get_last_report_path();
        assert_eq!(got, Some(std::path::PathBuf::from("C:\\test\\path.json")));
    }

    /// Spec §3-5: the macOS dialog uses the Windows MessageBox wording
    /// verbatim (v0.4.8 text, pinned byte-for-byte).
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[test]
    fn fatal_error_message_keeps_the_v0_4_8_wording() {
        let with_report = fatal_error_message(
            "src/app/mod.rs:10:5",
            "boom",
            Some(std::path::Path::new(
                "/r/crash-2026-09-29T10-11-12-345Z.json",
            )),
        );
        assert_eq!(
            with_report,
            "noriba encountered a fatal error and must exit.\n\n\
             Location: src/app/mod.rs:10:5\n\n\
             Details: boom\n\n\
             A crash report has been saved to:\n\
             /r/crash-2026-09-29T10-11-12-345Z.json"
        );
        let without_report = fatal_error_message("<unknown location>", "boom", None);
        assert_eq!(
            without_report,
            "noriba encountered a fatal error and must exit.\n\n\
             Location: <unknown location>\n\n\
             Details: boom"
        );
        assert_eq!(FATAL_ERROR_TITLE, "noriba - fatal error");
    }

    const MARKER: &str = "MARKER-337-do-not-record";

    fn payload_of(f: impl FnOnce() + std::panic::UnwindSafe) -> Box<dyn std::any::Any + Send> {
        std::panic::catch_unwind(f).expect_err("the closure panics")
    }

    #[test]
    fn a_static_payload_is_recorded_and_a_string_payload_is_withheld() {
        let fixed: Box<dyn std::any::Any + Send> = Box::new("fixed text");
        assert_eq!(recordable_message(fixed.as_ref()), "fixed text");

        let built: Box<dyn std::any::Any + Send> = Box::new(format!("key={MARKER}"));
        let recorded = recordable_message(built.as_ref());
        assert_eq!(recorded, WITHHELD_MESSAGE);
        assert!(!recorded.contains(MARKER));

        let other: Box<dyn std::any::Any + Send> = Box::new(7u32);
        assert_eq!(
            recordable_message(other.as_ref()),
            "<non-string panic payload>"
        );
    }

    #[test]
    fn real_panics_with_a_literal_are_recorded_and_those_with_run_time_values_are_withheld() {
        let marker = String::from(MARKER);

        let literal = payload_of(|| panic!("a literal message"));
        assert_eq!(recordable_message(literal.as_ref()), "a literal message");

        let m = marker.clone();
        let formatted = payload_of(move || panic!("value: {m}"));
        assert_eq!(recordable_message(formatted.as_ref()), WITHHELD_MESSAGE);

        let m = marker.clone();
        let unwrapped = payload_of(move || m.parse::<u8>().map(drop).map_err(|_| m).unwrap());
        assert_eq!(recordable_message(unwrapped.as_ref()), WITHHELD_MESSAGE);

        let m = marker.clone();
        let compared = payload_of(move || assert_eq!(m, "other"));
        assert_eq!(recordable_message(compared.as_ref()), WITHHELD_MESSAGE);

        // Values the compiler cannot see through, so the panics happen at run time.
        let none: Option<u8> = std::hint::black_box(None);
        let n = std::hint::black_box(3usize);

        let unwrapped_none = payload_of(move || {
            let _ = none.unwrap();
        });
        assert_eq!(
            recordable_message(unwrapped_none.as_ref()),
            "called `Option::unwrap()` on a `None` value"
        );

        let asserted = payload_of(move || assert!(n == 7, "n must be 7"));
        assert_eq!(recordable_message(asserted.as_ref()), "n must be 7");

        let unreachable = payload_of(move || {
            if n == 3 {
                unreachable!("never reached")
            }
        });
        assert_eq!(
            recordable_message(unreachable.as_ref()),
            "internal error: entered unreachable code: never reached"
        );

        // A fixed text, but std builds a `String` for it, so it is withheld.
        let expected = payload_of(move || {
            let _ = none.expect("must be set");
        });
        assert_eq!(recordable_message(expected.as_ref()), WITHHELD_MESSAGE);

        let items = [1u8];
        let out_of_bounds = payload_of(move || {
            let _ = items[n];
        });
        assert_eq!(recordable_message(out_of_bounds.as_ref()), WITHHELD_MESSAGE);
    }

    #[derive(Clone, Default)]
    struct LogBuffer(std::sync::Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for LogBuffer {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_log_line_carries_the_location_and_the_recordable_message() {
        let buffer = LogBuffer::default();
        let writer = buffer.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        let summary = PanicSummary {
            location: Some(PanicLocation {
                file: "src/app/mod.rs".into(),
                line: 10,
                column: 5,
            }),
            message: WITHHELD_MESSAGE,
        };
        tracing::subscriber::with_default(subscriber, || log_panic(&summary));
        let line = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
        assert!(line.contains("noriba panicked"), "{line}");
        assert!(line.contains("src/app/mod.rs:10:5"), "{line}");
        assert!(line.contains(WITHHELD_MESSAGE), "{line}");

        assert_eq!(location_text(None), "<unknown location>");
    }

    #[test]
    fn run_in_crash_once_skips_same_thread_reentry_without_deadlock() {
        let once = Once::new();
        let mut outer_ran = false;
        let mut inner_ran = false;
        run_in_crash_once(&once, || {
            outer_ran = true;
            run_in_crash_once(&once, || {
                inner_ran = true;
            });
        });
        assert!(outer_ran, "outer closure must run");
        assert!(!inner_ran, "same-thread re-entry must be skipped");
        assert!(
            !IN_CRASH_ONCE.get(),
            "IN_CRASH_ONCE must be reset after run_in_crash_once returns"
        );

        let fresh = Once::new();
        let mut second_ran = false;
        run_in_crash_once(&fresh, || {
            second_ran = true;
        });
        assert!(
            second_ran,
            "fresh Once on the same thread must run after guard reset"
        );
    }
}
