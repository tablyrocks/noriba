//! results.json (spec §3.7) and the two-OS verdict.

use crate::link::{GateStatus, ItemResult, ItemStatus};
use crate::manifest::Os;
use crate::testrun::Summary;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    pub passed: usize,
    pub failed: usize,
    pub ignored: usize,
}

impl Totals {
    pub fn add(&mut self, s: Summary) {
        self.passed += s.passed;
        self.failed += s.failed;
        self.ignored += s.ignored;
    }
}

/// One OS's `qa run`. Must never contain a host name, user name or absolute path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunResults {
    pub schema: u32,
    pub release: Option<String>,
    pub os: Os,
    pub os_version: String,
    pub commit: String,
    pub dirty: bool,
    pub started_at: String,
    pub gates: BTreeMap<String, GateStatus>,
    pub items: BTreeMap<String, ItemResult>,
    pub test_totals: Totals,
}

pub fn results_path(root: &Path, release: &str, os: Os) -> PathBuf {
    root.join("docs")
        .join("qa")
        .join("results")
        .join(format!("{release}-{os}.json"))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn only_results_changed(files: &[String]) -> bool {
    files.iter().all(|f| f.starts_with("docs/qa/results/"))
}

pub fn verdict(
    release: &str,
    win: Option<&RunResults>,
    mac: Option<&RunResults>,
    same_code: bool,
    allow_mixed: bool,
) -> Verdict {
    let mut v = Verdict::default();
    for (os, r) in [(Os::Windows, win), (Os::Macos, mac)] {
        let Some(r) = r else {
            v.errors.push(format!(
                "{os}: results missing (run `cargo xtask qa run --record {release}` on {os})"
            ));
            continue;
        };
        if r.release.as_deref() != Some(release) {
            v.errors.push(format!(
                "{os}: results are for {:?}, not {release}",
                r.release
            ));
        }
        if r.dirty {
            v.errors
                .push(format!("{os}: results come from a dirty working tree"));
        }
        for (g, s) in &r.gates {
            if matches!(s, GateStatus::Fail | GateStatus::Timeout) {
                v.errors.push(format!("{os}: gate {g} {}", s.as_str()));
            } else if matches!(s, GateStatus::Skipped | GateStatus::NotBlessed) {
                v.warnings.push(format!("{os}: gate {g} {}", s.as_str()));
            }
        }
        for (id, i) in &r.items {
            if matches!(
                i.status,
                ItemStatus::Fail | ItemStatus::BrokenLink | ItemStatus::IgnoredMismatch
            ) {
                v.errors.push(format!("{os}: {id} {}", i.status.as_str()));
            } else if i.status == ItemStatus::Skipped {
                v.warnings.push(format!("{os}: {id} skipped"));
            }
        }
    }
    if win.is_some() && mac.is_some() && !same_code {
        let msg = "windows and macos results come from different code (their commits differ outside docs/qa/results/)".to_string();
        if allow_mixed {
            v.warnings.push(msg);
        } else {
            v.errors.push(msg);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{ItemResult, ItemStatus};

    fn ok(os: Os) -> RunResults {
        RunResults {
            schema: SCHEMA,
            release: Some("v0.4.16".into()),
            os,
            os_version: String::new(),
            commit: "c1".into(),
            dirty: false,
            started_at: String::new(),
            gates: BTreeMap::from([("test".to_string(), GateStatus::Pass)]),
            items: BTreeMap::new(),
            test_totals: Totals::default(),
        }
    }

    #[test]
    fn results_only_diffs_count_as_the_same_code() {
        assert!(only_results_changed(&[
            "docs/qa/results/v0.4.16-windows.json".to_string()
        ]));
        assert!(only_results_changed(&[]));
        assert!(!only_results_changed(&["xtask/src/run.rs".to_string()]));
    }

    #[test]
    fn verdict_rules() {
        let (w, m) = (ok(Os::Windows), ok(Os::Macos));
        let v = verdict("v0.4.16", Some(&w), Some(&m), true, false);
        assert!(v.errors.is_empty() && v.warnings.is_empty());
        assert!(
            verdict("v0.4.16", Some(&w), None, true, false).errors[0]
                .contains("macos: results missing")
        );
        let mut dirty = w.clone();
        dirty.dirty = true;
        assert!(
            verdict("v0.4.16", Some(&dirty), Some(&m), true, false)
                .errors
                .iter()
                .any(|e| e.contains("dirty"))
        );
        assert_eq!(
            verdict("v0.4.16", Some(&w), Some(&m), false, false)
                .errors
                .len(),
            1
        );
        let mixed = verdict("v0.4.16", Some(&w), Some(&m), false, true);
        assert!(mixed.errors.is_empty() && mixed.warnings.len() == 1);
        let mut failing = m.clone();
        failing.items.insert(
            "A-001".into(),
            ItemResult {
                status: ItemStatus::Fail,
                tests: BTreeMap::new(),
            },
        );
        assert!(
            verdict("v0.4.16", Some(&w), Some(&failing), true, false)
                .errors
                .iter()
                .any(|e| e.contains("macos: A-001 fail"))
        );
        assert!(
            verdict("v0.4.17", Some(&w), Some(&m), true, false)
                .errors
                .iter()
                .any(|e| e.contains("results are for"))
        );
        let mut partial = m.clone();
        partial
            .gates
            .insert("pixel-gui".into(), GateStatus::Skipped);
        partial
            .gates
            .insert("pixel-gallery".into(), GateStatus::NotBlessed);
        partial.items.insert(
            "A-002".into(),
            ItemResult {
                status: ItemStatus::Skipped,
                tests: BTreeMap::new(),
            },
        );
        let pv = verdict("v0.4.16", Some(&w), Some(&partial), true, false);
        assert!(pv.errors.is_empty());
        assert_eq!(pv.warnings.len(), 3);
        assert!(
            pv.warnings
                .iter()
                .any(|x| x == "macos: gate pixel-gui skipped")
        );
        assert!(
            pv.warnings
                .iter()
                .any(|x| x == "macos: gate pixel-gallery not-blessed")
        );
        assert!(pv.warnings.iter().any(|x| x == "macos: A-002 skipped"));
    }
}
