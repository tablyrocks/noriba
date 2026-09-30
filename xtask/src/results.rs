//! results.json (spec §3.7) and the two-OS verdict.

use crate::link::{GateStatus, ItemResult};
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
