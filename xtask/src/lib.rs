//! noriba developer tasks (`cargo xtask qa ...`). See
//! docs/superpowers/specs/2026-09-30-noriba-v0.4.16-qa-automation-design.md.

pub mod artifacts;
pub mod bundle; // v0.5.0-mac.6
pub mod checklist;
pub mod exec;
pub mod gitinfo;
pub mod glob;
pub mod licenses_gate;
pub mod link;
pub mod manifest;
pub mod merge;
pub mod notices;
pub mod pixel;
pub mod repo_meta;
pub mod report;
pub mod results;
pub mod run;
pub mod screenshot;
pub mod secrets_gate;
pub mod select;
pub mod sync_skills;
pub mod testlist;
pub mod testref;
pub mod testrun;
pub mod timefmt;

use std::path::{Path, PathBuf};

/// The workspace root (the parent of this crate's manifest directory).
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives one level below the workspace root")
        .to_path_buf()
}
