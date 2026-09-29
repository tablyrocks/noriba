//! Crash context pre-rendered for the async-signal-safe signal handler
//! (v0.5.0-mac.5a, spec §3-1).
//!
//! A signal handler may not allocate, lock, or run serde, so everything a
//! signal crash report needs besides the signal itself is prepared here,
//! ahead of time, on an ordinary thread: the report directory as a
//! `CString` and the serde-rendered JSON fragments for the version fields
//! and `SystemEnv`. The context lives behind a `static AtomicPtr` that
//! [`refresh_prepared_context`] swaps; a replaced context is leaked on
//! purpose (the handler may be reading it concurrently). Refreshes happen
//! at `crash::apply_settings` and on screen-configuration changes, and a
//! refresh whose inputs did not change is skipped, so the leak is bounded
//! by real configuration changes.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt as _;
use std::sync::atomic::{AtomicPtr, Ordering};

use noriba_config::crash_report::SystemEnv;

use super::CrashConfig;

pub struct PreparedCrashContext {
    // The three JSON fragments are `pub` (not `pub(crate)`) because only
    // Task 8's signal handler reads them; a `pub` field of a `pub` type in a
    // `pub` module is exempt from the dead-code lint, so this commit stays
    // clippy-clean without `#[allow(dead_code)]`.
    /// `CrashConfig::enabled`; also `false` when `reports_dir` has a NUL.
    pub(crate) enabled: bool,
    /// `CrashConfig::reports_dir`, NUL-terminated for `open(2)` / `mkdir(2)`.
    pub(crate) reports_dir: CString,
    /// `"0.4.13"` — a JSON string literal, quotes included.
    pub noriba_version_json: String,
    /// `"rustc 1.98.1 (...)"` — a JSON string literal, quotes included.
    pub rust_toolchain_json: String,
    /// `SystemEnv` rendered as a JSON object.
    pub system_env_json: String,
    /// The same `SystemEnv`, reused by the panic writer on macOS so a
    /// panicking (possibly non-main) thread never touches AppKit.
    pub(crate) system_env: SystemEnv,
}

impl PreparedCrashContext {
    pub fn new(cfg: &CrashConfig, system_env: SystemEnv) -> Self {
        let reports_dir = CString::new(cfg.reports_dir.as_os_str().as_bytes()).ok();
        Self {
            enabled: cfg.enabled && reports_dir.is_some(),
            reports_dir: reports_dir.unwrap_or_default(),
            noriba_version_json: json_string(env!("CARGO_PKG_VERSION")),
            rust_toolchain_json: json_string(option_env!("RUSTC_VERSION").unwrap_or("unknown")),
            system_env_json: serde_json::to_string(&system_env)
                .unwrap_or_else(|_| "null".to_string()),
            system_env,
        }
    }

    pub fn system_env(&self) -> &SystemEnv {
        &self.system_env
    }

    /// Same report inputs, ignoring `process_memory_bytes` (it changes on
    /// every refresh and the panic path re-reads it anyway).
    pub(crate) fn same_inputs(&self, other: &Self) -> bool {
        let mut a = self.system_env.clone();
        let mut b = other.system_env.clone();
        a.process_memory_bytes = 0;
        b.process_memory_bytes = 0;
        self.enabled == other.enabled && self.reports_dir == other.reports_dir && a == b
    }
}

fn json_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"unknown\"".to_string())
}

static PREPARED: AtomicPtr<PreparedCrashContext> = AtomicPtr::new(std::ptr::null_mut());

/// The current context, or `None` before the first refresh.
/// Async-signal-safe: a single atomic load.
pub(crate) fn load_prepared() -> Option<&'static PreparedCrashContext> {
    let ptr = PREPARED.load(Ordering::Acquire);
    // SAFETY: non-null values only ever come from `Box::into_raw` in
    // `install_prepared` and are never freed.
    unsafe { ptr.as_ref() }
}

/// Publishes `ctx` unless it matches the current context, and returns the
/// context now in effect. A replaced context is leaked (module docs).
pub(crate) fn install_prepared(ctx: PreparedCrashContext) -> &'static PreparedCrashContext {
    if let Some(current) = load_prepared()
        && current.same_inputs(&ctx)
    {
        return current;
    }
    let ptr = Box::into_raw(Box::new(ctx));
    PREPARED.store(ptr, Ordering::Release);
    // SAFETY: `ptr` was just leaked from a Box and is never freed.
    unsafe { &*ptr }
}

/// Rebuilds the context from the current `CrashConfig` and a fresh
/// `SystemEnv`, then swaps it in. Called by `crash::apply_settings` and,
/// on macOS, on `NSApplicationDidChangeScreenParametersNotification`.
/// Must run on the main thread on macOS to see the monitor list; never
/// call it from the signal handler.
///
/// Touches no files: the handler creates `reports_dir` itself (an
/// allocation-free `mkdir -p`, Task 8), so tests that reach this through
/// `MacHost::apply` never write to the real Application Support folder.
pub fn refresh_prepared_context() {
    let Some(cfg) = super::panic_hook::cfg() else {
        return;
    };
    install_prepared(PreparedCrashContext::new(&cfg, current_system_env()));
}

#[cfg(target_os = "macos")]
fn current_system_env() -> SystemEnv {
    super::system_env_macos::collect_system_env()
}

#[cfg(not(target_os = "macos"))]
fn current_system_env() -> SystemEnv {
    super::writer::placeholder_system_env()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use noriba_config::crash_report::MonitorInfo;
    use std::sync::Mutex;

    /// `PREPARED` is process-global; serialize the tests that swap it.
    static PREPARED_GUARD: Mutex<()> = Mutex::new(());

    pub(crate) fn sample_env(monitors: usize) -> SystemEnv {
        SystemEnv {
            os_version: "macOS 26.3 (25D125)".into(),
            os_build: 25,
            gpu_adapter: "Apple M1 Pro".into(),
            physical_memory_bytes: 32 << 30,
            process_memory_bytes: 200 << 20,
            monitors: (0..monitors)
                .map(|i| MonitorInfo {
                    width_px: 3024,
                    height_px: 1964,
                    dpi: 192,
                    position_x: i as i32 * 1512,
                    position_y: 0,
                    is_primary: i == 0,
                })
                .collect(),
            primary_dpi: 192,
        }
    }

    pub(crate) fn sample_cfg(dir: &str) -> CrashConfig {
        CrashConfig {
            reports_dir: dir.into(),
            ..CrashConfig::early_default()
        }
    }

    #[test]
    fn new_prerenders_valid_json_fragments() {
        let ctx = PreparedCrashContext::new(&sample_cfg("/tmp/r"), sample_env(2));
        assert!(ctx.enabled);
        assert_eq!(ctx.reports_dir.as_bytes(), b"/tmp/r");
        let v: String = serde_json::from_str(&ctx.noriba_version_json).unwrap();
        assert_eq!(v, env!("CARGO_PKG_VERSION"));
        let t: String = serde_json::from_str(&ctx.rust_toolchain_json).unwrap();
        assert_eq!(t, option_env!("RUSTC_VERSION").unwrap_or("unknown"));
        let env: SystemEnv = serde_json::from_str(&ctx.system_env_json).unwrap();
        assert_eq!(env, sample_env(2));
        assert_eq!(ctx.system_env(), &sample_env(2));
    }

    #[test]
    fn new_follows_the_enabled_flag() {
        let mut cfg = sample_cfg("/tmp/r");
        cfg.enabled = false;
        assert!(!PreparedCrashContext::new(&cfg, sample_env(0)).enabled);
    }

    #[test]
    fn new_disables_a_reports_dir_with_a_nul_byte() {
        let ctx = PreparedCrashContext::new(&sample_cfg("/tmp/a\0b"), sample_env(0));
        assert!(!ctx.enabled);
    }

    /// Only the returned references are asserted: `MacHost::apply` tests
    /// (Task 6's `ScreenParametersChanged`) may refresh the global
    /// concurrently, so `load_prepared()` is not compared here.
    #[test]
    fn install_prepared_swaps_and_keeps_the_old_context_readable() {
        let _guard = PREPARED_GUARD.lock().unwrap_or_else(|p| p.into_inner());
        let first = install_prepared(PreparedCrashContext::new(
            &sample_cfg("/tmp/one"),
            sample_env(1),
        ));
        let second = install_prepared(PreparedCrashContext::new(
            &sample_cfg("/tmp/two"),
            sample_env(1),
        ));
        assert!(!std::ptr::eq(first, second));
        assert_eq!(second.reports_dir.as_bytes(), b"/tmp/two");
        assert!(load_prepared().is_some());
        // The replaced context was leaked, not freed.
        assert_eq!(first.reports_dir.as_bytes(), b"/tmp/one");
    }

    #[test]
    fn same_inputs_ignores_only_process_memory() {
        let base = PreparedCrashContext::new(&sample_cfg("/tmp/same"), sample_env(1));
        let mut env = sample_env(1);
        env.process_memory_bytes += 4096;
        let mem_only = PreparedCrashContext::new(&sample_cfg("/tmp/same"), env);
        assert!(base.same_inputs(&mem_only));
        let mut moved = sample_env(1);
        moved.monitors[0].position_x = 42;
        let moved = PreparedCrashContext::new(&sample_cfg("/tmp/same"), moved);
        assert!(!base.same_inputs(&moved));
        let other_dir = PreparedCrashContext::new(&sample_cfg("/tmp/other"), sample_env(1));
        assert!(!base.same_inputs(&other_dir));
    }
}
