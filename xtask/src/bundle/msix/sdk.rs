//! Windows SDK lookup for the MSIX tools (#399).

use std::path::PathBuf;

/// The two SDK tools `cargo xtask bundle` drives for MSIX packaging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdkTools {
    pub makeappx: PathBuf,
    pub signtool: PathBuf,
}

/// Parse an SDK directory name such as `10.0.22621.0` into numeric parts;
/// names that are not all-numeric versions starting with `10.` are rejected.
fn parse_version(name: &str) -> Option<Vec<u32>> {
    if !name.starts_with("10.") {
        return None;
    }
    name.split('.').map(|p| p.parse::<u32>().ok()).collect()
}

/// Pick the newest SDK version among `(dir name, has both tools)` candidates.
/// Versions compare numerically per part, incomplete installs are skipped.
pub fn pick_sdk_version(candidates: &[(String, bool)]) -> Option<String> {
    candidates
        .iter()
        .filter(|(_, complete)| *complete)
        .filter_map(|(name, _)| parse_version(name).map(|v| (v, name)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, name)| name.clone())
}

/// Find `makeappx.exe` and `signtool.exe` (x64) in the newest installed Windows SDK.
/// Only reads the file system: no process is spawned and nothing is written.
#[cfg(windows)]
pub fn find_sdk() -> Result<SdkTools, String> {
    let pf86 = std::env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"));
    let bin = pf86.join("Windows Kits").join("10").join("bin");
    let not_found = || {
        format!(
            "Windows SDK not found under {}: install the Windows SDK with \"MSIX Packaging Tools\" and \"Signing Tools\"",
            bin.display()
        )
    };
    let entries = std::fs::read_dir(&bin).map_err(|_| not_found())?;
    let candidates: Vec<(String, bool)> = entries
        .filter_map(|e| e.ok())
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let dir = e.path().join("x64");
            let complete = dir.join("makeappx.exe").is_file() && dir.join("signtool.exe").is_file();
            (name, complete)
        })
        .collect();
    let version = pick_sdk_version(&candidates).ok_or_else(not_found)?;
    let dir = bin.join(version).join("x64");
    Ok(SdkTools {
        makeappx: dir.join("makeappx.exe"),
        signtool: dir.join("signtool.exe"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(v: &str, ok: bool) -> (String, bool) {
        (v.to_string(), ok)
    }

    #[test]
    fn newest_complete_version_wins_numerically() {
        let got = pick_sdk_version(&[
            c("10.0.9600.0", true),
            c("10.0.26100.0", true),
            c("10.0.22621.0", true),
        ]);
        assert_eq!(got.as_deref(), Some("10.0.26100.0"));
    }

    #[test]
    fn incomplete_and_non_version_dirs_are_skipped() {
        let got = pick_sdk_version(&[
            c("10.0.26100.0", false),
            c("10.0.22621.0", true),
            c("arm64", true),
            c("x64", true),
        ]);
        assert_eq!(got.as_deref(), Some("10.0.22621.0"));
    }

    #[test]
    fn nothing_usable_is_none() {
        assert_eq!(pick_sdk_version(&[c("10.0.26100.0", false)]), None);
        assert_eq!(pick_sdk_version(&[]), None);
    }
}
