use std::io::Write as _;
use std::path::Path;

use noriba_config::crash_report::{TriggerKind, list_pairs, read_report};

pub fn print_list(reports_dir: &Path) -> anyhow::Result<()> {
    // v0.4.9: use writeln!(stdout().lock(), ...) instead of println! —
    // under #![windows_subsystem = "windows"] the process can reach this
    // CLI branch with a NULL stdout handle (e.g. a Windows shortcut whose
    // Target is `noriba.exe --crash-reports`, or a Task Scheduler action).
    // println!'s underlying `_print` panics on write failure; writeln!
    // returns a Result we can discard.
    let stdout = std::io::stdout();
    let mut out = stdout.lock();

    let pairs = list_pairs(reports_dir).unwrap_or_default();
    let _ = writeln!(out, "Crash reports in {}:", reports_dir.display());
    if pairs.is_empty() {
        let _ = writeln!(out, "  (no crash reports)");
        return Ok(());
    }
    let mut sorted = pairs;
    sorted.sort_by_key(|p| std::cmp::Reverse(p.timestamp));
    for pair in sorted.iter().take(20) {
        let report = read_report(&pair.json_path).ok();
        let (kind, summary) = match report.as_ref().map(|r| &r.trigger) {
            Some(TriggerKind::RustPanic { message, .. }) => ("RustPanic", message.clone()),
            Some(TriggerKind::SehException { exception_name, .. }) => {
                ("SEH", exception_name.clone())
            }
            Some(TriggerKind::Signal { signal_name, .. }) => ("Signal", signal_name.clone()),
            None => ("<unreadable>", "(json parse failed)".to_string()),
        };
        let dmp_info = pair
            .dmp_path
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| format!("[+dmp {:.1}MB]", m.len() as f64 / 1_048_576.0))
            .unwrap_or_else(|| "[no dmp]".to_string());
        // Filename basename (crash-*.json → *) for compact display
        let ts_label = pair
            .json_path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        let ts_label = ts_label.strip_prefix("crash-").unwrap_or(&ts_label);
        let _ = writeln!(out, "  {ts_label:24}  {kind:12} {summary:.60}  {dmp_info}");
    }
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "{} reports. Use --detail <filename> for full contents.",
        sorted.len()
    );
    Ok(())
}

pub fn print_detail(reports_dir: &Path, filename: &str) -> anyhow::Result<()> {
    // Accept both "crash-*.json" and "crash-*" (auto-append .json)
    let name = if filename.ends_with(".json") {
        filename.to_string()
    } else {
        format!("{filename}.json")
    };
    let path = reports_dir.join(&name);
    let report = read_report(&path)?;
    let pretty = serde_json::to_string_pretty(&report)?;
    // v0.4.9: writeln! + .ok() — see `print_list` above for rationale.
    let _ = writeln!(std::io::stdout(), "{pretty}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn print_list_empty_dir_prints_no_reports() {
        let dir = TempDir::new().unwrap();
        // Just ensure it doesn't panic on empty dir
        print_list(dir.path()).unwrap();
    }

    #[test]
    fn print_list_accepts_a_signal_report() {
        use noriba_config::crash_report::{CrashReport, SystemEnv, write_report};
        let dir = TempDir::new().unwrap();
        let report = CrashReport {
            schema_version: 1,
            timestamp: "2026-09-29T10:11:12.345Z".into(),
            noriba_version: "0.4.13".into(),
            rust_toolchain: "rustc 1.98.1".into(),
            trigger: TriggerKind::Signal {
                signal: 6,
                signal_name: "SIGABRT".into(),
                fault_address: None,
                instruction_pointer: None,
                backtrace: Vec::new(),
            },
            system_env: SystemEnv {
                os_version: "macOS 26.3 (25D125)".into(),
                os_build: 25,
                gpu_adapter: "Apple M1 Pro".into(),
                physical_memory_bytes: 1024,
                process_memory_bytes: 512,
                monitors: Vec::new(),
                primary_dpi: 192,
            },
            state_snapshot: None,
            minidump_filename: None,
        };
        write_report(dir.path(), &report).unwrap();
        print_list(dir.path()).unwrap();
    }
}
