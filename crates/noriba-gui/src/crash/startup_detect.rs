//! Previous-launch crash detection (v0.4.8, spec §7.1).
//!
//! Compares `%APPDATA%\noriba\last_launch.txt` against the crash reports
//! directory to find crashes that happened since the app was last launched,
//! then advances the marker to now. A missing or corrupt marker is treated
//! as "the beginning of time" so no crash is silently dropped.

use super::PreviousCrash;
use noriba_config::crash_report::{
    TriggerKind,
    filename::{format_iso8601, parse_iso8601},
    list_pairs, read_report,
};
use std::path::Path;
use std::time::SystemTime;

/// Reads `launch_marker`, scans `reports_dir` for crashes at or after that
/// timestamp, then rewrites the marker to the current time. Returns crashes
/// newest-first.
pub fn detect_and_advance(reports_dir: &Path, launch_marker: &Path) -> Vec<PreviousCrash> {
    let since = read_iso8601(launch_marker).unwrap_or(SystemTime::UNIX_EPOCH);
    let crashes = scan_crashes_after(reports_dir, since);
    if let Err(e) = write_iso8601(launch_marker, SystemTime::now()) {
        tracing::warn!(error = %e, "failed to update last_launch.txt");
    }
    crashes
}

fn scan_crashes_after(reports_dir: &Path, since: SystemTime) -> Vec<PreviousCrash> {
    let pairs = list_pairs(reports_dir).unwrap_or_default();
    let mut crashes: Vec<PreviousCrash> = pairs
        .into_iter()
        .filter(|p| p.timestamp >= since)
        .filter_map(|p| {
            let filename = p.json_path.file_name()?.to_string_lossy().to_string();
            let report = read_report(&p.json_path).ok()?;
            let summary = summarize_trigger(&report.trigger);
            Some(PreviousCrash {
                report_filename: filename,
                summary,
                timestamp: report.timestamp,
            })
        })
        .collect();
    crashes.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    crashes
}

fn summarize_trigger(trigger: &TriggerKind) -> String {
    match trigger {
        TriggerKind::RustPanic { message, .. } => truncate(message, 60),
        TriggerKind::SehException { exception_name, .. } => exception_name.clone(),
        TriggerKind::Signal { signal_name, .. } => signal_name.clone(),
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars).collect();
    out.push('…');
    out
}

pub fn read_iso8601(path: &Path) -> Option<SystemTime> {
    let s = std::fs::read_to_string(path).ok()?;
    parse_iso8601(s.trim())
}

pub fn write_iso8601(path: &Path, t: SystemTime) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, format_iso8601(t))
}
