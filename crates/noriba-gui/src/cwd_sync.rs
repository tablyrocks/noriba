//! Pure logic behind `App::sync_terminal_cwds` (the `noriba` bin crate's
//! per-frame mirror of `Session::observed_cwd` into `TerminalSpec.cwd`).
//!
//! Split out into the lib crate — rather than living as a private method on
//! `App` — so it can be exercised from `crates/noriba-gui/tests/*.rs`: `App`
//! itself needs a live HWND and Direct2D device and cannot be constructed in
//! an integration test, but this function only touches `Session` and
//! `Project`, both of which are plain, OS-independent lib types.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf, Prefix};

use crate::session::Session;
use crate::state::ids::TerminalId;
use crate::state::project::Project;

/// Derive a short, non-empty display name from an absolute path.
///
/// Priority:
///   1. Last `Component::Normal` — the typical case (`C:\projects\noriba` → `"noriba"`).
///   2. `Component::Prefix` — root-only Windows paths and UNC roots.
///      `C:\` / `C:`      → `"C:\"`
///      `\\server\share`  → `"share"`
///   3. `Component::RootDir` — POSIX root `/`.
///   4. `Path::to_string_lossy` — degenerate fallback (empty / unparseable inputs).
///
/// Note: iterating `path.components()` for `C:\` yields `[Prefix, RootDir]`, so a
/// naive `for comp in path.components().rev()` that returns on the FIRST `RootDir`
/// hit would emit `"/"` for `C:\`. This implementation collects Prefix/RootDir
/// as fallbacks during the reverse scan and picks Prefix over RootDir at the end.
pub fn display_dir_name(path: &Path) -> String {
    let mut prefix_fallback: Option<String> = None;
    let mut root_fallback = false;
    for comp in path.components().rev() {
        match comp {
            Component::Normal(name) => return name.to_string_lossy().into_owned(),
            Component::Prefix(pc) if prefix_fallback.is_none() => {
                prefix_fallback = Some(match pc.kind() {
                    Prefix::UNC(_, share) | Prefix::VerbatimUNC(_, share) => {
                        share.to_string_lossy().into_owned()
                    }
                    _ => format!("{}\\", pc.as_os_str().to_string_lossy()),
                });
            }
            Component::RootDir => root_fallback = true,
            _ => continue,
        }
    }
    if let Some(pfx) = prefix_fallback {
        return pfx;
    }
    if root_fallback {
        return "/".to_string();
    }
    path.to_string_lossy().into_owned()
}

/// Mirror each session's `observed_cwd()` into the matching `TerminalSpec`.
/// Returns `true` if any `TerminalSpec.cwd` changed, so the caller can
/// decide whether to mark the workspace dirty.
pub fn sync_terminal_cwds(
    sessions: &HashMap<TerminalId, Session>,
    projects: &mut [Project],
) -> bool {
    let updates: Vec<(TerminalId, PathBuf)> = sessions
        .iter()
        .filter_map(|(tid, session)| {
            session
                .observed_cwd()
                .filter(|s| !s.is_empty())
                .map(|s| (*tid, PathBuf::from(s)))
        })
        .collect();
    let mut changed = false;
    for (tid, cwd) in updates {
        for project in projects.iter_mut() {
            if let Some(spec) = project.terminals.iter_mut().find(|s| s.id == tid) {
                let new_cwd = Some(cwd);
                if spec.cwd != new_cwd {
                    spec.cwd = new_cwd;
                    changed = true;
                }
                break;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::display_dir_name;

    #[test]
    fn display_dir_name_typical_windows_path() {
        let p = PathBuf::from(r"C:\Users\yoichiro\projects\noriba");
        assert_eq!(display_dir_name(&p), "noriba");
    }

    #[test]
    fn display_dir_name_windows_path_with_trailing_backslash() {
        let p = PathBuf::from(r"C:\Users\yoichiro\projects\noriba\");
        assert_eq!(display_dir_name(&p), "noriba");
    }

    #[test]
    fn display_dir_name_windows_drive_root() {
        let p = PathBuf::from(r"C:\");
        assert_eq!(display_dir_name(&p), r"C:\");
    }

    #[test]
    fn display_dir_name_windows_drive_only() {
        let p = PathBuf::from("C:");
        assert_eq!(display_dir_name(&p), r"C:\");
    }

    #[test]
    fn display_dir_name_posix_typical_path() {
        let p = PathBuf::from("/home/yoichiro/projects/noriba");
        assert_eq!(display_dir_name(&p), "noriba");
    }

    #[test]
    fn display_dir_name_posix_root() {
        let p = PathBuf::from("/");
        assert_eq!(display_dir_name(&p), "/");
    }

    #[test]
    fn display_dir_name_wsl_mnt_c_typical() {
        let p = PathBuf::from("/mnt/c/projects/noriba");
        assert_eq!(display_dir_name(&p), "noriba");
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn display_dir_name_unc_share_with_folder() {
        let p = PathBuf::from(r"\\server\share\folder");
        assert_eq!(display_dir_name(&p), "folder");
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn display_dir_name_unc_share_root_returns_share_name() {
        // A UNC "root" path — no Normal component after the prefix.
        let p = PathBuf::from(r"\\server\share");
        assert_eq!(display_dir_name(&p), "share");
    }

    #[test]
    fn display_dir_name_never_returns_empty_string_for_typical_input() {
        for input in ["/", r"C:\", r"C:\projects", "/home/user"] {
            let out = display_dir_name(&PathBuf::from(input));
            assert!(!out.is_empty(), "unexpected empty return for {input:?}");
        }
    }
}
