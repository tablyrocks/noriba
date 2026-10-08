//! Workspace I/O (spec §5.3, §7). Path resolution + atomic write + graceful
//! load with broken-file quarantine. Pure Rust — no windows crate dep.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::workspace::{CURRENT_WORKSPACE_SCHEMA_VERSION, WorkspaceState};

#[derive(Debug, Clone)]
pub struct WorkspacePath {
    pub file: PathBuf,
}

impl WorkspacePath {
    // Not `impl Default` because the brief's public interface calls for an
    // inherent `WorkspacePath::default()` associated function.
    #[allow(clippy::should_implement_trait)]
    pub fn default() -> Self {
        Self {
            file: default_workspace_path(),
        }
    }
}

/// Default: `workspace.toml` under [`crate::paths::config_dir`] —
/// `%APPDATA%\noriba\` on Windows, `~/Library/Application Support/noriba/`
/// on macOS. Falls back to `./noriba/workspace.toml` when the platform
/// directory is unknown (matches `default_path()` for config.toml).
pub fn default_workspace_path() -> PathBuf {
    crate::paths::config_dir().join("workspace.toml")
}

/// Load the workspace. Returns `None` for:
/// - file not found (silent, first-run mode);
/// - I/O error, TOML parse error, schema_version mismatch, semantic invalid
///   (WARN log, side effect: quarantine as `<path>.broken.<UTC-ISO>`).
///
/// The signature deliberately never surfaces an error because a broken workspace
/// must not stop the user from opening a terminal — first-run mode is a valid
/// recovery.
pub fn load(path: &WorkspacePath) -> Option<WorkspaceState> {
    let text = match std::fs::read_to_string(&path.file) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // First-run is silent; no log noise for the normal empty state.
            return None;
        }
        Err(e) => {
            tracing::warn!(path = %path.file.display(), error = %e, "failed to read workspace; using defaults");
            return None;
        }
    };
    match toml::from_str::<WorkspaceState>(&text) {
        Ok(ws) if ws.schema_version == CURRENT_WORKSPACE_SCHEMA_VERSION => Some(ws),
        Ok(ws) => {
            tracing::warn!(
                path = %path.file.display(),
                found = ws.schema_version,
                expected = CURRENT_WORKSPACE_SCHEMA_VERSION,
                "workspace schema_version mismatch; quarantining and using defaults",
            );
            quarantine_broken(&path.file);
            None
        }
        Err(e) => {
            tracing::warn!(path = %path.file.display(), error = %e, "failed to parse workspace; quarantining and using defaults");
            quarantine_broken(&path.file);
            None
        }
    }
}

/// Atomic write: `write(<tmp>)` + `rename(<tmp>, <target>)`. Creates parent
/// dirs as needed. Errors bubble up to the caller (the save thread logs +
/// preserves `latest` for retry).
pub fn save_atomic(path: &WorkspacePath, state: &WorkspaceState) -> io::Result<()> {
    let target = &path.file;
    let parent = target.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "workspace path has no parent")
    })?;
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!("workspace.toml.tmp.{}", std::process::id()));
    let text = toml::to_string_pretty(state).map_err(io::Error::other)?;
    // Write via std::fs::File so a partial write leaves the .tmp visible (which
    // the next rename overwrites). std::fs::write would also work; we use the
    // File form to be explicit about flush semantics.
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    // atomic on Windows (ReplaceFileW) and POSIX
    match std::fs::rename(&tmp, target) {
        Ok(()) => Ok(()),
        Err(e) => {
            // best-effort cleanup so tmp files don't accumulate
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn quarantine_broken(target: &Path) {
    let ts = utc_basic_iso_now();
    let quarantined = target.with_file_name(format!(
        "{}.broken.{}",
        target.file_name().unwrap().to_string_lossy(),
        ts,
    ));
    if let Err(e) = std::fs::rename(target, &quarantined) {
        tracing::warn!(
            path = %target.display(),
            error = %e,
            "failed to quarantine broken workspace file",
        );
    }
}

fn utc_basic_iso_now() -> String {
    let dur = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    utc_basic_iso_from_secs(dur.as_secs() as i64)
}

/// "20260915T143000Z" — UTC basic ISO 8601, second precision. Hand-rolled to
/// avoid pulling chrono/time just for a timestamp string.
pub(crate) fn utc_basic_iso_from_secs(secs: i64) -> String {
    let (y, m, d, hh, mm, ss) = ymd_hms_from_unix_secs(secs);
    format!("{:04}{:02}{:02}T{:02}{:02}{:02}Z", y, m, d, hh, mm, ss)
}

fn ymd_hms_from_unix_secs(secs: i64) -> (i32, u32, u32, u32, u32, u32) {
    // Civil-from-days algorithm (Howard Hinnant, public domain). Handles
    // negative secs gracefully via Euclidean division, but this project only
    // needs post-1970 timestamps.
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let hh = (secs_of_day / 3600) as u32;
    let mm = ((secs_of_day % 3600) / 60) as u32;
    let ss = (secs_of_day % 60) as u32;
    // Days since 1970-01-01 → (y, m, d)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i32 + era as i32 * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d, hh, mm, ss)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::{CURRENT_WORKSPACE_SCHEMA_VERSION, WorkspaceState};
    use std::fs;
    use tempfile::TempDir;

    fn empty_state() -> WorkspaceState {
        WorkspaceState {
            schema_version: CURRENT_WORKSPACE_SCHEMA_VERSION,
            sidebar_width: 288.0,
            sidebar_collapsed: false,
            active_project: None,
            active_terminal: None,
            expanded_projects: vec![],
            projects: vec![],
        }
    }

    fn tmp_workspace_path() -> (TempDir, WorkspacePath) {
        let dir = TempDir::new().unwrap();
        let path = WorkspacePath {
            file: dir.path().join("workspace.toml"),
        };
        (dir, path)
    }

    #[test]
    fn load_missing_returns_none_without_warning() {
        let (_dir, path) = tmp_workspace_path();
        assert!(load(&path).is_none());
    }

    #[test]
    fn save_creates_parent_dir_and_file() {
        let dir = TempDir::new().unwrap();
        let deep = dir.path().join("subdir").join("workspace.toml");
        let path = WorkspacePath { file: deep.clone() };
        save_atomic(&path, &empty_state()).unwrap();
        assert!(deep.exists());
    }

    #[test]
    fn save_then_load_round_trips() {
        let (_dir, path) = tmp_workspace_path();
        let original = empty_state();
        save_atomic(&path, &original).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded, original);
    }

    #[test]
    fn broken_toml_is_quarantined_and_load_returns_none() {
        let (dir, path) = tmp_workspace_path();
        fs::write(&path.file, "this is definitely not = valid ][ toml").unwrap();
        let result = load(&path);
        assert!(result.is_none());
        // Original file gone; a .broken.<timestamp> sibling appears.
        assert!(!path.file.exists(), "broken file should have been renamed");
        let siblings: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(
            siblings.iter().any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("workspace.toml.broken.")
            }),
            "expected a workspace.toml.broken.<ts> sibling; got {:?}",
            siblings.iter().map(|e| e.file_name()).collect::<Vec<_>>(),
        );
    }

    #[test]
    fn schema_mismatch_is_quarantined_and_load_returns_none() {
        let (_dir, path) = tmp_workspace_path();
        let text =
            "schema_version = 999\nsidebar_width = 200.0\nexpanded_projects = []\nprojects = []\n";
        fs::write(&path.file, text).unwrap();
        assert!(load(&path).is_none());
        assert!(!path.file.exists());
    }

    #[test]
    fn atomic_write_leaves_no_tmp_file_on_success() {
        let (dir, path) = tmp_workspace_path();
        save_atomic(&path, &empty_state()).unwrap();
        let tmp_leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|n| n.to_string_lossy().starts_with("workspace.toml.tmp."))
            .collect();
        assert!(
            tmp_leftovers.is_empty(),
            "no .tmp file should remain: {tmp_leftovers:?}"
        );
    }

    #[test]
    fn utc_basic_iso_matches_known_timestamp() {
        // 2026-09-15T14:30:00Z → 1789482600 (defensive sanity check on the
        // hand-rolled civil-from-days algorithm; not in the brief's spec).
        // Cross-checked against the known epoch 2024-01-01T00:00:00Z =
        // 1704067200 by manual day-count arithmetic.
        assert_eq!(utc_basic_iso_from_secs(1_789_482_600), "20260915T143000Z");
    }

    #[test]
    fn default_workspace_path_ends_with_noriba_workspace_toml() {
        let p = default_workspace_path();
        let tail: PathBuf = p.iter().rev().take(2).collect::<PathBuf>();
        let tail_str = tail.to_string_lossy();
        assert!(tail_str.contains("workspace.toml"), "got {p:?}");
        assert!(tail_str.contains("noriba"), "got {p:?}");
    }
}
