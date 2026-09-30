//! Maps `cargo test --no-run --message-format=json` output to the test
//! executables of workspace packages (spec §3.4).

use crate::testref::{TargetId, TargetKind};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub manifest_path: PathBuf,
}

impl Package {
    pub fn dir(&self) -> PathBuf {
        self.manifest_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestExe {
    pub target: TargetId,
    /// Crate name as rustc sees it (`-` replaced by `_`), for `CARGO_CRATE_NAME`.
    pub crate_name: String,
    pub exe: PathBuf,
    pub package: Package,
}

fn field<'a>(v: &'a Value, key: &str, what: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("{what}: missing `{key}`"))
}

/// Parses `cargo metadata --no-deps --format-version 1` (output may contain
/// human lines; the JSON document is the first line starting with `{`).
pub fn parse_metadata(text: &str) -> Result<Vec<Package>, String> {
    let line = text
        .lines()
        .find(|l| l.starts_with('{'))
        .ok_or("cargo metadata printed no JSON")?;
    let v: Value = serde_json::from_str(line).map_err(|e| format!("cargo metadata: {e}"))?;
    let packages = v["packages"]
        .as_array()
        .ok_or("cargo metadata: no `packages` array")?;
    packages
        .iter()
        .map(|p| -> Result<Package, String> {
            Ok(Package {
                name: field(p, "name", "package")?.to_string(),
                version: field(p, "version", "package")?.to_string(),
                manifest_path: PathBuf::from(field(p, "manifest_path", "package")?),
            })
        })
        .collect()
}

pub fn parse_artifacts(text: &str, packages: &[Package]) -> Result<Vec<TestExe>, String> {
    let mut out: Vec<TestExe> = Vec::new();
    for line in text.lines().filter(|l| l.starts_with('{')) {
        let v: Value = serde_json::from_str(line).map_err(|e| format!("cargo json: {e}"))?;
        if v["reason"] != "compiler-artifact" || v["profile"]["test"] != true {
            continue;
        }
        let Some(exe) = v["executable"].as_str() else {
            continue;
        };
        let manifest_path = Path::new(v["manifest_path"].as_str().unwrap_or_default());
        let Some(package) = packages.iter().find(|p| p.manifest_path == manifest_path) else {
            continue;
        };
        let name = v["target"]["name"].as_str().unwrap_or_default().to_string();
        let kind = match v["target"]["kind"][0].as_str() {
            Some("lib" | "rlib") => TargetKind::Lib,
            Some("bin") => TargetKind::Bin(name.clone()),
            Some("test") => TargetKind::Test(name.clone()),
            _ => continue,
        };
        let target = TargetId {
            package: package.name.clone(),
            kind,
        };
        if out.iter().any(|t| t.target == target) {
            continue;
        }
        out.push(TestExe {
            target,
            crate_name: name.replace('-', "_"),
            exe: PathBuf::from(exe),
            package: package.clone(),
        });
    }
    out.sort_by(|a, b| a.target.cmp(&b.target));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testref::{TargetId, TargetKind};

    fn packages_windows() -> Vec<Package> {
        parse_metadata(include_str!("../tests/fixtures/cargo_metadata.json")).unwrap()
    }

    #[test]
    fn metadata_lists_workspace_packages() {
        let p = packages_windows();
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].name, "noriba-config");
        assert_eq!(p[0].version, "0.0.1");
    }

    #[test]
    fn keeps_only_test_profile_artifacts_of_workspace_packages() {
        let exes = parse_artifacts(
            include_str!("../tests/fixtures/artifacts_windows.jsonl"),
            &packages_windows(),
        )
        .unwrap();
        let targets: Vec<String> = exes.iter().map(|e| e.target.to_string()).collect();
        assert_eq!(
            targets,
            vec![
                "noriba-config[lib]".to_string(),
                "noriba-gallery[bin:noriba-gallery]".to_string(),
                "noriba-terminal[test:print_throughput]".to_string(),
            ]
        );
        let gallery = &exes[1];
        assert!(
            gallery
                .exe
                .to_string_lossy()
                .ends_with("noriba_gallery-0a1b2c3d4e5f6a7b.exe")
        );
        assert_eq!(gallery.crate_name, "noriba_gallery");
        assert_eq!(exes[0].package.name, "noriba-config");
        assert_eq!(
            exes[2].target,
            TargetId {
                package: "noriba-terminal".into(),
                kind: TargetKind::Test("print_throughput".into())
            }
        );
    }

    #[test]
    fn unix_paths_work_too() {
        let packages = vec![Package {
            name: "noriba-config".into(),
            version: "0.0.1".into(),
            manifest_path: "/Users/u/noriba/crates/noriba-config/Cargo.toml".into(),
        }];
        let exes = parse_artifacts(
            include_str!("../tests/fixtures/artifacts_macos.jsonl"),
            &packages,
        )
        .unwrap();
        assert_eq!(exes.len(), 1);
        assert_eq!(
            exes[0].package.dir(),
            std::path::PathBuf::from("/Users/u/noriba/crates/noriba-config")
        );
    }

    #[test]
    fn human_lines_are_skipped() {
        let text = format!(
            "   Compiling noriba-config v0.0.1\n{}",
            include_str!("../tests/fixtures/artifacts_macos.jsonl")
        );
        let packages = vec![Package {
            name: "noriba-config".into(),
            version: "0.0.1".into(),
            manifest_path: "/Users/u/noriba/crates/noriba-config/Cargo.toml".into(),
        }];
        assert_eq!(parse_artifacts(&text, &packages).unwrap().len(), 1);
    }
}
