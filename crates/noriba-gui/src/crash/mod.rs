//! Crash diagnostics module hierarchy (v0.4.8).
//!
//! Common runtime config shared by the panic hook, SEH filter, and crash
//! writer. `settings.toml`'s `[crash_diagnostics]` section builds a
//! `CrashConfig`, but the panic hook installs before settings load, so it
//! starts with `CrashConfig::early_default()` and `apply_settings` swaps in
//! the real config once settings finish loading (two-phase install).

pub mod action_history;
pub mod cli;
#[cfg(target_os = "windows")]
pub mod minidump;
#[cfg(target_os = "macos")]
pub mod panic_dialog_macos;
pub mod panic_hook;
#[cfg(unix)]
pub mod prepared;
#[cfg(target_os = "windows")]
pub mod seh_handler;
#[cfg(unix)]
pub mod signal_handler;
pub mod startup_detect;
pub mod state_hook;
#[cfg(target_os = "windows")]
pub mod system_env;
#[cfg(target_os = "macos")]
pub mod system_env_macos;
pub mod writer;

/// Runtime config shared by the panic hook / SEH filter / crash writer.
#[derive(Debug, Clone)]
pub struct CrashConfig {
    pub enabled: bool,
    /// `<config_dir>/crash-reports/` (`%APPDATA%\noriba\crash-reports\` on
    /// Windows, `~/Library/Application Support/noriba/crash-reports/` on macOS)
    pub reports_dir: std::path::PathBuf,
    pub retention_count: usize,
    pub include_pty_output: bool,
    pub include_action_history: bool,
    pub generate_minidump: bool,
    pub notify_on_startup: bool,
}

impl CrashConfig {
    /// Provisional default used at panic-hook early-install time, before
    /// settings.toml has loaded. Mirrors `CrashDiagnosticsSettings::default()`.
    pub fn early_default() -> Self {
        Self {
            enabled: true,
            reports_dir: default_reports_dir(),
            retention_count: 20,
            include_pty_output: false,
            include_action_history: false,
            generate_minidump: true,
            notify_on_startup: true,
        }
    }

    pub fn from_settings(s: &noriba_config::settings::CrashDiagnosticsSettings) -> Self {
        Self {
            enabled: s.enabled,
            reports_dir: default_reports_dir(),
            retention_count: s.retention_count as usize,
            include_pty_output: s.include_pty_output,
            include_action_history: s.include_action_history,
            generate_minidump: s.generate_minidump,
            notify_on_startup: s.notify_on_startup,
        }
    }
}

/// `<config_dir>/crash-reports/` — reuses `noriba_config::paths::config_dir()`
/// (already used for `workspace.toml` / `settings.toml`); no new `dirs` dependency.
pub fn default_reports_dir() -> std::path::PathBuf {
    noriba_config::paths::config_dir().join("crash-reports")
}

/// `<config_dir>/last_launch.txt` (`%APPDATA%\noriba\last_launch.txt` on
/// Windows, `~/Library/Application Support/noriba/last_launch.txt` on macOS)
pub fn default_launch_marker_path() -> std::path::PathBuf {
    noriba_config::paths::config_dir().join("last_launch.txt")
}

/// Set as soon as any crash path starts (spec §3-1, "1 crash -> 1 report").
/// The Windows SEH filter only `store(true)`s and the panic hook claims it
/// (skipping its report when it loses) — their mutual exclusion still also
/// rests on `panic_hook::CRASH_ONCE`. The
/// unix signal handler `swap`s it and writes no report when it was already
/// set (e.g. the SIGABRT of an abort that follows a panic). `std::sync::Once`
/// is not async-signal-safe, hence a plain lock-free atomic.
static CRASH_IN_PROGRESS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Marks a crash report as in progress (panic hook / SEH filter).
pub fn mark_crash_in_progress() {
    CRASH_IN_PROGRESS.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Claims the crash report for the caller: `true` only for the first
/// caller since process start (or since `mark_crash_in_progress`, which
/// makes every later claim fail). Async-signal-safe.
pub fn claim_crash_in_progress() -> bool {
    !CRASH_IN_PROGRESS.swap(true, std::sync::atomic::Ordering::SeqCst)
}

#[cfg(test)]
fn reset_crash_in_progress_for_test() {
    CRASH_IN_PROGRESS.store(false, std::sync::atomic::Ordering::SeqCst);
}

/// Enforces `retention_count` on the reports directory at startup. The unix
/// signal handler cannot rotate (async-signal-safety), so native crash
/// reports are pruned here on the next launch. Failures are logged, never
/// fatal.
pub fn rotate_reports_on_startup(cfg: &CrashConfig) {
    if let Err(e) = writer::apply_rotation(cfg) {
        tracing::warn!(error = %e, "crash-report rotation at startup failed");
    }
}

/// Rebuilds the signal handler's pre-rendered crash context (unix). See
/// `prepared::refresh_prepared_context`.
#[cfg(unix)]
pub use prepared::refresh_prepared_context;

/// Installs the unix fatal-signal handler (SIGSEGV / SIGBUS / SIGILL /
/// SIGFPE / SIGABRT / SIGTRAP). Call after `apply_settings`, mirroring the
/// Windows `install_seh_handler`. See `signal_handler` for the contract.
#[cfg(unix)]
pub use signal_handler::install_signal_handler;

/// Second phase of the two-phase install: called once settings.toml has
/// loaded. The panic hook / SEH filter are already installed; this swaps
/// the runtime config they read. Any panic that fires before this call runs
/// against `CrashConfig::early_default()`. On unix it also rebuilds the
/// signal handler's `PreparedCrashContext` from the new config.
pub fn apply_settings(cfg: CrashConfig) {
    panic_hook::apply_settings_inner(cfg);
    #[cfg(unix)]
    prepared::refresh_prepared_context();
}

/// Installs the Rust panic hook before settings.toml has loaded. See
/// `panic_hook::install_panic_hook_early` for the two-phase install contract.
pub fn install_panic_hook_early() {
    panic_hook::install_panic_hook_early();
}

/// Installs the Windows SEH top-level filter. See
/// `seh_handler::install_seh_handler` for details. Shares the panic hook's
/// `CRASH_ONCE` and runtime config, so it can be installed at any point
/// relative to `install_panic_hook_early`.
#[cfg(target_os = "windows")]
pub fn install_seh_handler() {
    seh_handler::install_seh_handler();
}

/// Detects crashes that happened since the previous launch by diffing
/// `last_launch.txt` against `reports_dir`, then advances the marker to now.
/// See `startup_detect::detect_and_advance` for details.
pub use startup_detect::detect_and_advance as detect_previous_crash;

/// Test seam (v0.4.18 spec §3.6): this OS's `SystemEnv` collector, so the
/// pixel snapshot harness can record the render environment (OS version /
/// GPU) next to its images without naming the per-OS module.
#[cfg(target_os = "windows")]
#[doc(hidden)]
pub fn collect_system_env_for_snapshot() -> noriba_config::crash_report::SystemEnv {
    system_env::collect()
}

/// macOS twin of the Windows `collect_system_env_for_snapshot`.
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub fn collect_system_env_for_snapshot() -> noriba_config::crash_report::SystemEnv {
    system_env_macos::collect_system_env()
}

#[derive(Debug, thiserror::Error)]
pub enum WriterError {
    #[error("crash diagnostics disabled by settings")]
    Disabled,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serde json error: {0}")]
    Json(#[from] serde_json::Error),
}

/// A crash report discovered on startup, surfaced to the user via an OS notification.
#[derive(Debug, Clone)]
pub struct PreviousCrash {
    pub report_filename: String,
    pub summary: String,
    pub timestamp: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_in_progress_is_claimed_exactly_once() {
        reset_crash_in_progress_for_test();
        assert!(claim_crash_in_progress(), "first claimer wins");
        assert!(!claim_crash_in_progress(), "second claimer loses");
        // A panic hook / SEH filter that already started blocks the
        // signal handler's report (e.g. panic -> abort -> SIGABRT).
        reset_crash_in_progress_for_test();
        mark_crash_in_progress();
        assert!(!claim_crash_in_progress());
        reset_crash_in_progress_for_test();
    }

    #[test]
    fn startup_rotation_keeps_only_the_newest_retention_count_reports() {
        use noriba_config::crash_report::filename::{format_iso8601, timestamp_iso_to_filename};
        let tmp = tempfile::TempDir::new().unwrap();
        let mut cfg = CrashConfig::early_default();
        cfg.reports_dir = tmp.path().to_path_buf();
        cfg.retention_count = 3;
        let name = |i: u64| {
            let iso = format_iso8601(
                std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000 + i),
            );
            format!("crash-{}.json", timestamp_iso_to_filename(&iso))
        };
        for i in 0..7 {
            std::fs::write(tmp.path().join(name(i)), "{}").unwrap();
        }
        rotate_reports_on_startup(&cfg);
        let mut left: Vec<String> = std::fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, vec![name(4), name(5), name(6)]);
    }

    #[test]
    fn early_default_has_privacy_first_defaults() {
        let cfg = CrashConfig::early_default();
        assert!(cfg.enabled);
        assert_eq!(cfg.retention_count, 20);
        assert!(!cfg.include_pty_output);
        assert!(!cfg.include_action_history);
        assert!(cfg.generate_minidump);
        assert!(cfg.notify_on_startup);
    }

    #[test]
    fn default_reports_dir_uses_config_dir() {
        let d = default_reports_dir();
        assert!(d.ends_with("crash-reports"));
        // parent is noriba (from config_dir())
        assert!(d.parent().unwrap().ends_with("noriba"));
    }

    #[test]
    fn from_settings_translates_all_fields() {
        let settings = noriba_config::settings::CrashDiagnosticsSettings {
            enabled: false,
            retention_count: 5,
            include_pty_output: true,
            include_action_history: true,
            generate_minidump: false,
            notify_on_startup: false,
        };
        let cfg = CrashConfig::from_settings(&settings);
        assert!(!cfg.enabled);
        assert_eq!(cfg.retention_count, 5);
        assert!(cfg.include_pty_output);
        assert!(cfg.include_action_history);
        assert!(!cfg.generate_minidump);
        assert!(!cfg.notify_on_startup);
        // reports_dir should still resolve to the default location
        assert!(cfg.reports_dir.ends_with("crash-reports"));
    }
}
