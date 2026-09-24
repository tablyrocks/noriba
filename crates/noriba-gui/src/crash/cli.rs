use std::path::Path;

use noriba_config::crash_report::{TriggerKind, list_pairs, read_report};

pub fn print_list(reports_dir: &Path) -> anyhow::Result<()> {
    let pairs = list_pairs(reports_dir).unwrap_or_default();
    println!("Crash reports in {}:", reports_dir.display());
    if pairs.is_empty() {
        println!("  (no crash reports)");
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
        println!("  {ts_label:24}  {kind:12} {summary:.60}  {dmp_info}");
    }
    println!();
    println!(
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
    println!("{}", pretty);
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
}
