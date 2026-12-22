//! The bundled-asset list (`xtask/notices/assets.toml`): files that are not Rust crates
//! but are compiled into or shipped with noriba. It has its own license allow-list, so
//! asset licenses never widen the one for crates.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The whole asset list: the allow-list and the assets in file order.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetList {
    /// SPDX ids (or `LicenseRef-*`) an asset may be used under.
    pub allow: Vec<String>,
    #[serde(rename = "asset", default)]
    pub assets: Vec<Asset>,
}

/// One bundled asset (`[[asset]]`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub name: String,
    pub version: String,
    /// Where it comes from (URL).
    pub source: String,
    /// SPDX expression; only a plain id or `A OR B` is accepted.
    pub license: String,
    /// The alternative of an `OR` expression noriba uses it under.
    pub chosen: Option<String>,
    /// Repo-relative paths of the license texts.
    pub license_files: Vec<PathBuf>,
    /// "windows", "macos".
    pub ships_in: Vec<String>,
    pub note: Option<String>,
}

/// Parse the TOML text of the asset list. Unknown keys are an error.
pub fn parse_assets(text: &str) -> Result<AssetList, String> {
    toml::from_str(text).map_err(|e| format!("asset list: {e}"))
}

/// Every problem of the list, checked against the files under `root`; empty means ok.
pub fn validate_assets(list: &AssetList, root: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    let mut names = HashSet::new();
    for asset in &list.assets {
        let mut report = |p: String| problems.push(format!("asset {}: {p}", asset.name));
        if !names.insert(asset.name.as_str()) {
            report("duplicate name".to_string());
        }
        if let Err(p) = check_license(asset, &list.allow) {
            report(p);
        }
        if asset.license_files.is_empty() {
            report("license_files is empty".to_string());
        }
        for file in &asset.license_files {
            if !root.join(file).is_file() {
                report(format!("license file {} does not exist", file.display()));
            }
        }
        if asset.ships_in.is_empty() {
            report("ships_in is empty".to_string());
        }
        for os in &asset.ships_in {
            if os != "windows" && os != "macos" {
                report(format!("ships_in has unknown value {os:?}"));
            }
        }
    }
    problems
}

/// The license noriba uses the asset under must be in `allow`. Only a plain id and
/// `A OR B` are understood, so that no compound license slips in unread.
fn check_license(asset: &Asset, allow: &[String]) -> Result<(), String> {
    let license = asset.license.as_str();
    if ["(", " AND ", " WITH "].iter().any(|t| license.contains(t)) {
        return Err(format!("unsupported expression {license:?}"));
    }
    let used = match (license.contains(" OR "), asset.chosen.as_deref()) {
        (false, None) => license,
        (false, Some(_)) => return Err(format!("chosen is set but {license:?} has no OR")),
        (true, None) => return Err(format!("{license:?} needs chosen")),
        (true, Some(chosen)) => {
            if !license.split(" OR ").any(|alt| alt == chosen) {
                return Err(format!(
                    "chosen {chosen:?} is not an alternative of {license:?}"
                ));
            }
            chosen
        }
    };
    if !allow.iter().any(|a| a == used) {
        return Err(format!("license {used:?} is not in allow"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = r#"
allow = ["MIT", "Apache-2.0"]

[[asset]]
name = "one"
version = "1.0"
source = "https://example.com/one"
license = "MIT"
license_files = ["LICENSE-one"]
ships_in = ["windows", "macos"]

[[asset]]
name = "two"
version = "2.0"
source = "https://example.com/two"
license = "MPL-2.0 OR Apache-2.0"
chosen = "Apache-2.0"
license_files = ["LICENSE-two"]
ships_in = ["windows"]
note = "a note"
"#;

    /// A root holding the license files of `TWO`.
    fn root() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for f in ["LICENSE-one", "LICENSE-two"] {
            std::fs::write(dir.path().join(f), "text\n").unwrap();
        }
        dir
    }

    fn list() -> AssetList {
        parse_assets(TWO).unwrap()
    }

    /// Validate and require exactly one problem containing every needle.
    fn assert_one_problem(list: &AssetList, needles: &[&str]) {
        let dir = root();
        let problems = validate_assets(list, dir.path());
        assert_eq!(problems.len(), 1, "{problems:?}");
        for n in needles {
            assert!(problems[0].contains(n), "{n:?} not in {problems:?}");
        }
    }

    #[test]
    fn parses_allow_list_and_assets_in_file_order() {
        let l = list();
        assert_eq!(l.allow, ["MIT", "Apache-2.0"]);
        assert_eq!(l.assets.len(), 2);
        assert_eq!(l.assets[0].name, "one");
        assert_eq!(l.assets[0].chosen, None);
        assert_eq!(l.assets[0].note, None);
        assert_eq!(l.assets[1].chosen.as_deref(), Some("Apache-2.0"));
        assert_eq!(l.assets[1].license_files, [PathBuf::from("LICENSE-two")]);
        assert_eq!(l.assets[1].note.as_deref(), Some("a note"));
    }

    #[test]
    fn unknown_keys_are_an_error() {
        let top = format!("extra = 1\n{TWO}");
        assert!(parse_assets(&top).unwrap_err().contains("extra"));
        let asset = format!("{TWO}homepage = \"x\"\n");
        assert!(parse_assets(&asset).unwrap_err().contains("homepage"));
    }

    #[test]
    fn a_valid_list_with_a_chosen_or_alternative_passes() {
        let dir = root();
        assert_eq!(validate_assets(&list(), dir.path()), Vec::<String>::new());
    }

    #[test]
    fn a_license_outside_the_allow_list_is_reported() {
        let mut l = list();
        l.assets[0].license = "GPL-3.0".into();
        assert_one_problem(&l, &["one", "GPL-3.0", "allow"]);
    }

    #[test]
    fn a_chosen_license_outside_the_allow_list_is_reported() {
        let mut l = list();
        l.assets[1].chosen = Some("MPL-2.0".into());
        assert_one_problem(&l, &["two", "MPL-2.0", "allow"]);
    }

    #[test]
    fn chosen_must_be_one_of_the_alternatives() {
        let mut l = list();
        l.assets[1].chosen = Some("MIT".into());
        assert_one_problem(&l, &["two", "MIT", "alternative"]);
    }

    #[test]
    fn an_or_expression_needs_chosen() {
        let mut l = list();
        l.assets[1].chosen = None;
        assert_one_problem(&l, &["two", "chosen"]);
    }

    #[test]
    fn chosen_without_an_or_expression_is_reported() {
        let mut l = list();
        l.assets[0].chosen = Some("MIT".into());
        assert_one_problem(&l, &["one", "chosen"]);
    }

    #[test]
    fn compound_expressions_are_unsupported() {
        for expr in [
            "(MIT OR Apache-2.0)",
            "MIT AND Apache-2.0",
            "Apache-2.0 WITH LLVM-exception",
        ] {
            let mut l = list();
            l.assets[0].license = expr.into();
            assert_one_problem(&l, &["one", "unsupported expression"]);
        }
    }

    #[test]
    fn a_missing_license_file_is_reported() {
        let mut l = list();
        l.assets[0].license_files = vec!["LICENSE-none".into()];
        assert_one_problem(&l, &["one", "LICENSE-none"]);
    }

    #[test]
    fn empty_license_files_are_reported() {
        let mut l = list();
        l.assets[0].license_files.clear();
        assert_one_problem(&l, &["one", "license_files"]);
    }

    #[test]
    fn a_duplicate_name_is_reported() {
        let mut l = list();
        l.assets[1].name = "one".into();
        assert_one_problem(&l, &["one", "duplicate"]);
    }

    #[test]
    fn empty_or_unknown_ships_in_is_reported() {
        let mut l = list();
        l.assets[0].ships_in.clear();
        assert_one_problem(&l, &["one", "ships_in"]);
        let mut l = list();
        l.assets[0].ships_in = vec!["linux".into()];
        assert_one_problem(&l, &["one", "linux"]);
    }
}
