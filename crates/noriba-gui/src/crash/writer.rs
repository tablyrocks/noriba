//! CrashWriter core (v0.4.8, spec §4.4) — assembles a `CrashReport` from the
//! trigger, system env, and (opt-in) state snapshot, writes the JSON +
//! paired minidump, and applies retention rotation.

use noriba_config::crash_report::{
    CrashReport, TriggerKind, compute_rotation, filename, list_pairs, write_report,
};
use std::path::PathBuf;

#[cfg(not(target_os = "windows"))]
use noriba_config::crash_report::SystemEnv;

use super::{CrashConfig, WriterError};

#[cfg(target_os = "windows")]
use windows::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS;

// Opaque pointee on targets without SEH; only the `None` case is ever passed.
#[cfg(not(target_os = "windows"))]
use std::ffi::c_void as EXCEPTION_POINTERS;

pub fn write_crash_report(
    cfg: &CrashConfig,
    trigger: TriggerKind,
    exception_info: Option<*mut EXCEPTION_POINTERS>,
) -> Result<PathBuf, WriterError> {
    if !cfg.enabled {
        return Err(WriterError::Disabled);
    }

    let now = std::time::SystemTime::now();
    let timestamp_iso = filename::format_iso8601(now);
    let filename_body = filename::timestamp_iso_to_filename(&timestamp_iso);

    std::fs::create_dir_all(&cfg.reports_dir)?;

    let dmp_path = cfg.reports_dir.join(format!("crash-{filename_body}.dmp"));
    let minidump_filename = if cfg.generate_minidump {
        #[cfg(target_os = "windows")]
        {
            match super::minidump::write_minidump(&dmp_path, exception_info) {
                Ok(_) => Some(format!("crash-{filename_body}.dmp")),
                Err(e) => {
                    tracing::warn!(error = %e, "MiniDumpWriteDump failed, JSON-only report");
                    None
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = &dmp_path;
            let _ = &exception_info;
            None
        }
    } else {
        None
    };

    let state_snapshot = if cfg.include_pty_output || cfg.include_action_history {
        super::state_hook::try_snapshot(cfg)
    } else {
        None
    };

    let report = CrashReport {
        schema_version: 1,
        timestamp: timestamp_iso,
        noriba_version: env!("CARGO_PKG_VERSION").to_string(),
        rust_toolchain: option_env!("RUSTC_VERSION")
            .unwrap_or("unknown")
            .to_string(),
        trigger,
        system_env: {
            #[cfg(target_os = "windows")]
            {
                super::system_env::collect()
            }
            #[cfg(target_os = "macos")]
            {
                system_env_for_report()
            }
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            {
                placeholder_system_env()
            }
        },
        state_snapshot,
        minidump_filename,
    };

    let json_path = write_report(&cfg.reports_dir, &report)?;

    if let Err(e) = apply_rotation(cfg) {
        tracing::warn!(error = %e, "crash-report rotation failed");
    }

    Ok(json_path)
}

/// macOS: the `SystemEnv` cached in the `PreparedCrashContext` (collected
/// on the main thread at startup / on screen changes), with only
/// `process_memory_bytes` re-read now (spec §3-3). Falls back to a fresh
/// collection before the first refresh; off the main thread that leaves
/// the monitor list empty rather than touching AppKit.
#[cfg(target_os = "macos")]
fn system_env_for_report() -> SystemEnv {
    let mut env = super::prepared::load_prepared()
        .map(|ctx| ctx.system_env().clone())
        .unwrap_or_else(super::system_env_macos::collect_system_env);
    env.process_memory_bytes = super::system_env_macos::process_resident_bytes();
    env
}

/// Targets without a native collector (neither Windows nor macOS).
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(crate) fn placeholder_system_env() -> SystemEnv {
    SystemEnv {
        os_version: "n/a".into(),
        os_build: 0,
        gpu_adapter: "n/a".into(),
        physical_memory_bytes: 0,
        process_memory_bytes: 0,
        monitors: Vec::new(),
        primary_dpi: 96,
    }
}

pub fn apply_rotation(cfg: &CrashConfig) -> Result<(), std::io::Error> {
    let pairs = list_pairs(&cfg.reports_dir)?;
    let (_keep, drop) = compute_rotation(pairs, cfg.retention_count);
    for pair in drop {
        let _ = std::fs::remove_file(&pair.json_path);
        if let Some(dmp) = pair.dmp_path {
            let _ = std::fs::remove_file(&dmp);
        }
    }
    Ok(())
}
