use crate::crash_report::{
    CrashPair, CrashReport,
    filename::{filename_to_timestamp_iso, parse_iso8601, timestamp_iso_to_filename},
};
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json parse error: {0}")]
    Json(#[from] serde_json::Error),
}

pub fn write_report(dir: &Path, report: &CrashReport) -> Result<PathBuf, std::io::Error> {
    std::fs::create_dir_all(dir)?;
    let filename_body = timestamp_iso_to_filename(&report.timestamp);
    let path = dir.join(format!("crash-{filename_body}.json"));
    let json = serde_json::to_string_pretty(report)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&path, json)?;
    Ok(path)
}

pub fn read_report(path: &Path) -> Result<CrashReport, ReadError> {
    let s = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&s)?)
}

pub fn list_pairs(dir: &Path) -> Result<Vec<CrashPair>, std::io::Error> {
    let mut pairs = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        // Only json files that look like crash-*.json
        let Some(body) = name
            .strip_prefix("crash-")
            .and_then(|s| s.strip_suffix(".json"))
        else {
            continue;
        };
        let Some(iso) = filename_to_timestamp_iso(body) else {
            continue;
        };
        let Some(ts) = parse_iso8601(&iso) else {
            continue;
        };
        let dmp_candidate = dir.join(format!("crash-{body}.dmp"));
        let dmp_path = if dmp_candidate.exists() {
            Some(dmp_candidate)
        } else {
            None
        };
        pairs.push(CrashPair {
            timestamp: ts,
            json_path: path,
            dmp_path,
        });
    }
    Ok(pairs)
}
