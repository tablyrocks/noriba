//! The `--install` half of the Windows `bundle` driver (#399, spec 5.1 step 10).

#[cfg(any(windows, test))]
use std::path::Path;

#[cfg(any(windows, test))]
use super::cert::{ps_quote, wrap};
#[cfg(any(windows, test))]
use super::manifest::IDENTITY_NAME;

/// The PowerShell script that reports where `TablyRocks.noriba` is installed
/// (`L:<InstallLocation>` lines) and the path of every running `noriba` /
/// `noriba-cli` process (`P:<Path>` lines). It only reads.
#[cfg(any(windows, test))]
fn script_running_report() -> String {
    wrap(&format!(
        "Get-AppxPackage -Name {name} | Where-Object {{ $_.InstallLocation }} | \
         ForEach-Object {{ 'L:' + $_.InstallLocation }}; \
         Get-Process -Name 'noriba','noriba-cli' -ErrorAction SilentlyContinue | \
         Where-Object {{ $_.Path }} | ForEach-Object {{ 'P:' + $_.Path }}",
        name = ps_quote(IDENTITY_NAME)
    ))
}

/// The PowerShell script that installs (or updates) the package from `msix`.
#[cfg(any(windows, test))]
fn script_add_package(msix: &Path) -> String {
    wrap(&format!(
        "Add-AppxPackage -Path {}",
        ps_quote(&msix.display().to_string())
    ))
}

/// Split the report of `script_running_report` into install locations and
/// process paths; any other line is ignored.
#[cfg(any(windows, test))]
fn parse_report(text: &str) -> (Vec<String>, Vec<String>) {
    let mut locations = Vec::new();
    let mut paths = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(l) = line.strip_prefix("L:") {
            locations.push(l.to_string());
        } else if let Some(p) = line.strip_prefix("P:") {
            paths.push(p.to_string());
        }
    }
    (locations, paths)
}

/// Lower-case, backslash-only form of a path with no trailing separator.
#[cfg(any(windows, test))]
fn normalize(path: &str) -> String {
    path.trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// Whether any process runs from inside one of the package's install
/// locations. The match is case-insensitive and ends on a path boundary, so
/// `...\TablyRocks.noriba_1.0` does not match `...\TablyRocks.noriba_1.0.1`.
#[cfg(any(windows, test))]
pub fn is_running(install_locations: &[String], process_paths: &[String]) -> bool {
    let locations: Vec<String> = install_locations
        .iter()
        .map(|l| normalize(l))
        .filter(|l| !l.is_empty())
        .collect();
    process_paths.iter().map(|p| normalize(p)).any(|p| {
        locations.iter().any(|l| {
            p.strip_prefix(l.as_str())
                .is_some_and(|r| r.starts_with('\\'))
        })
    })
}

/// Whether the installed `TablyRocks.noriba` package is running right now.
#[cfg(windows)]
pub fn package_running() -> Result<bool, String> {
    let text = super::cert::powershell(&script_running_report())?;
    let (locations, paths) = parse_report(&text);
    Ok(is_running(&locations, &paths))
}

/// `Add-AppxPackage <msix>`; only ever called after `install_gate` passed.
#[cfg(windows)]
pub fn add_package(msix: &Path) -> Result<(), String> {
    super::cert::powershell(&script_add_package(msix)).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOC: &str = r"C:\Program Files\WindowsApps\TablyRocks.noriba_1.0.0.0_x64__abc";

    fn procs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_process_inside_the_install_location_counts_as_running() {
        let p = procs(&[&format!(r"{LOC}\noriba.exe")]);
        assert!(is_running(&[LOC.to_string()], &p));
    }

    #[test]
    fn match_ignores_case_and_slash_direction() {
        let p = procs(&[&format!(
            "{}/NORIBA-cli.exe",
            LOC.to_uppercase().replace('\\', "/")
        )]);
        assert!(is_running(&[LOC.to_string()], &p));
    }

    #[test]
    fn a_sibling_folder_with_the_same_prefix_does_not_match() {
        let p = procs(&[&format!(r"{LOC}.1\noriba.exe")]);
        assert!(!is_running(&[LOC.to_string()], &p));
    }

    #[test]
    fn a_trailing_separator_on_the_location_still_matches() {
        let p = procs(&[&format!(r"{LOC}\noriba.exe")]);
        assert!(is_running(&[format!(r"{LOC}\")], &p));
    }

    #[test]
    fn an_unpackaged_noriba_is_not_the_package() {
        let p = procs(&[r"C:\Users\u\.cargo\bin\noriba.exe"]);
        assert!(!is_running(&[LOC.to_string()], &p));
    }

    #[test]
    fn no_install_location_or_no_process_is_not_running() {
        assert!(!is_running(&[], &procs(&[r"C:\x\noriba.exe"])));
        assert!(!is_running(&[LOC.to_string()], &[]));
        assert!(!is_running(&[String::new()], &procs(&[r"C:\x\noriba.exe"])));
    }

    #[test]
    fn the_report_splits_locations_and_process_paths() {
        let text = format!("L:{LOC}\nP:C:\\a\\noriba.exe\r\n\nnoise\nP:C:\\b\\noriba-cli.exe\n");
        let (locs, paths) = parse_report(&text);
        assert_eq!(locs, vec![LOC.to_string()]);
        assert_eq!(paths, procs(&[r"C:\a\noriba.exe", r"C:\b\noriba-cli.exe"]));
    }

    #[test]
    fn the_scripts_quote_the_package_name_and_the_msix_path() {
        let s = script_add_package(std::path::Path::new(r"C:\it's\n.msix"));
        assert!(
            s.contains(r"Add-AppxPackage -Path 'C:\it''s\n.msix'"),
            "{s}"
        );
        assert!(script_running_report().contains("'TablyRocks.noriba'"));
    }
}
