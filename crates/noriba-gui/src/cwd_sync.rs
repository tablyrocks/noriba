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

/// True when a shell-emitted OSC 0/2 title looks like a filesystem path or
/// executable name rather than a human-chosen label. Used by
/// `App::sync_terminal_names` to suppress the noise a shell reports at
/// startup (e.g. `C:\Program Files\PowerShell\7\pwsh.exe`) so it does not
/// clobber a `spec.name` derived from restore or cwd sync.
///
/// Heuristic (intentionally simple, per v0.4.3 QA-driven design):
///   - Contains `\` — Windows path separator.
///   - Contains `/` — POSIX path separator.
///   - Ends with `.exe` (case-insensitive) — Windows executable extension.
///
/// A user explicitly running `title C:\path\my.exe` is a documented false
/// positive (extremely rare; acknowledged tradeoff).
pub fn is_pathlike_title(title: &str) -> bool {
    let title = title.trim();
    if title.contains('\\') || title.contains('/') {
        return true;
    }
    title
        .get(title.len().saturating_sub(4)..)
        .is_some_and(|s| s.eq_ignore_ascii_case(".exe"))
}

/// True when a title string matches a known shell process name that shells
/// emit as their default fixed prompt title (e.g. `pwsh`, `cmd`, `bash`),
/// or any path-like executable title.
///
/// Used by `App::sync_terminal_names` to suppress repeated auto-emissions
/// of fixed prompt titles from overwriting a cwd-derived name, while still
/// allowing user-chosen custom labels (e.g. `my-task`) to be re-applied
/// after a cwd change.
pub fn is_fixed_prompt_title(title: &str) -> bool {
    let title = title.trim();
    if is_pathlike_title(title) {
        return true;
    }
    matches!(
        title.to_ascii_lowercase().as_str(),
        "pwsh" | "powershell" | "cmd" | "wsl" | "bash" | "zsh"
    )
}

/// Derive a short, non-empty display name from an absolute path.
///
/// Priority:
///   1. Last `Component::Normal` — the typical case (`C:\projects\noriba` → `"noriba"`).
///   2. `Component::Prefix` — root-only Windows paths and UNC roots.
///      `C:\` / `C:`      → `"C:\"`
///      `\\server\share`  → `"share"`
///   3. `Component::RootDir` — POSIX root `/`.
///   4. `Path::to_string_lossy` — always returns a non-empty string for any
///      non-empty absolute path (empty path input returns empty and is
///      unreachable in practice — all call sites filter first).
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
/// Returns `true` if any `TerminalSpec.cwd` or `TerminalSpec.name` changed,
/// so the caller can decide whether to mark the workspace dirty.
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
                let needs_name_repair = is_pathlike_title(&spec.name);
                if spec.cwd != new_cwd || needs_name_repair {
                    spec.cwd = new_cwd;
                    if let Some(ref c) = spec.cwd {
                        spec.name = display_dir_name(c);
                    }
                    changed = true;
                }
                break;
            }
        }
    }
    let homes: Vec<(TerminalId, PathBuf)> = sessions
        .iter()
        .filter_map(|(tid, session)| {
            session
                .observed_home()
                .filter(|s| !s.is_empty())
                .map(|s| (*tid, PathBuf::from(s)))
        })
        .collect();
    for (tid, home) in homes {
        for project in projects.iter_mut() {
            if let Some(spec) = project.terminals.iter_mut().find(|s| s.id == tid) {
                let new_home = Some(home);
                if spec.home != new_home {
                    spec.home = new_home;
                    changed = true;
                }
                break;
            }
        }
    }
    changed
}

/// spec D7: the path with the home directory as `~` (`home` is passed in so
/// tests do not read the real one). Matching is on the text with both `/` and
/// `\` as separators, so the original separators survive on every OS.
pub fn display_cwd_path(path: &Path, home: Option<&Path>) -> String {
    let full = path.to_string_lossy().into_owned();
    let Some(home) = home else { return full };
    let home = home.to_string_lossy();
    let home = home.trim_end_matches(['/', '\\']);
    if home.is_empty() || !full.is_char_boundary(home.len().min(full.len())) {
        return full;
    }
    if full.len() < home.len() {
        return full;
    }
    let (head, rest) = full.split_at(home.len());
    let same = if cfg!(target_os = "windows") {
        head.chars().zip(home.chars()).all(|(ca, cb)| {
            (ca == '/' && cb == '\\') || (ca == '\\' && cb == '/') || ca.eq_ignore_ascii_case(&cb)
        })
    } else {
        head == home
    };
    if !same {
        return full;
    }
    if rest.chars().all(|c| c == '/' || c == '\\') {
        "~".to_string()
    } else if rest.starts_with(['/', '\\']) {
        format!("~{rest}")
    } else {
        full
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    use super::{
        display_cwd_path, display_dir_name, is_fixed_prompt_title, is_pathlike_title,
        sync_terminal_cwds,
    };
    use crate::session::session_with_fake;
    use crate::state::ids::TerminalId;
    use crate::state::project::{Project, TerminalSpec, TerminalStatus};
    use crate::state::shell_choice::ShellChoice;

    #[test]
    fn display_cwd_path_abbreviates_the_home_and_keeps_the_separators() {
        #[cfg(windows)]
        {
            assert_eq!(
                display_cwd_path(
                    Path::new(r"C:\Users\y\projects\noriba"),
                    Some(Path::new(r"C:\Users\y"))
                ),
                r"~\projects\noriba"
            );
            assert_eq!(
                display_cwd_path(
                    Path::new("C:/Users/y/projects/noriba"),
                    Some(Path::new(r"C:\Users\y"))
                ),
                "~/projects/noriba"
            );
        }
        assert_eq!(
            display_cwd_path(Path::new("/home/y/x"), Some(Path::new("/home/y"))),
            "~/x"
        );
        assert_eq!(
            display_cwd_path(Path::new("/home/y"), Some(Path::new("/home/y"))),
            "~"
        );
        assert_eq!(
            display_cwd_path(Path::new("/home/yy/x"), Some(Path::new("/home/y"))),
            "/home/yy/x"
        );
        assert_eq!(
            display_cwd_path(Path::new("/srv/app"), Some(Path::new("/home/y"))),
            "/srv/app"
        );
        assert_eq!(display_cwd_path(Path::new("/srv/app"), None), "/srv/app");
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn display_dir_name_typical_windows_path() {
        let p = PathBuf::from(r"C:\Users\yoichiro\projects\noriba");
        assert_eq!(display_dir_name(&p), "noriba");
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn display_dir_name_windows_path_with_trailing_backslash() {
        let p = PathBuf::from(r"C:\Users\yoichiro\projects\noriba\");
        assert_eq!(display_dir_name(&p), "noriba");
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn display_dir_name_windows_drive_root() {
        let p = PathBuf::from(r"C:\");
        assert_eq!(display_dir_name(&p), r"C:\");
    }

    #[test]
    #[cfg(target_os = "windows")]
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

    fn make_project_with_terminal(tid: TerminalId) -> Project {
        let mut p = Project::default_seed();
        p.name = "test-project".to_string();
        p.terminals.push(TerminalSpec {
            home: None,
            id: tid,
            shell: ShellChoice::PowerShell7,
            name: String::new(),
            cwd: None,
            status: TerminalStatus::Alive,
            messaging: None,
        });
        p
    }

    #[test]
    fn sync_writes_display_name_when_cwd_first_arrives() {
        let (mut session, fake) = session_with_fake(80, 24);
        fake.lock()
            .unwrap()
            .push_incoming(b"\x1b]7;file://host/home/yoichiro/projects/noriba\x07");
        session.pump();

        let tid = TerminalId::new();
        let mut sessions = HashMap::new();
        sessions.insert(tid, session);
        let mut projects = vec![make_project_with_terminal(tid)];

        let changed = sync_terminal_cwds(&sessions, &mut projects);
        assert!(changed, "sync should report change");
        let spec = &projects[0].terminals[0];
        assert_eq!(
            spec.cwd.as_deref().and_then(|p| p.to_str()),
            Some("/home/yoichiro/projects/noriba")
        );
        assert_eq!(spec.name, "noriba");
    }

    #[test]
    fn sync_terminal_cwds_mirrors_observed_home_into_terminal_spec() {
        let (mut session, fake) = session_with_fake(80, 24);
        fake.lock()
            .unwrap()
            .push_incoming(b"\x1b]133;P;home=/home/yoichiro\x07");
        session.pump();

        let tid = TerminalId::new();
        let mut sessions = HashMap::new();
        sessions.insert(tid, session);
        let mut projects = vec![make_project_with_terminal(tid)];

        let changed = sync_terminal_cwds(&sessions, &mut projects);
        assert!(changed, "sync should report change");
        assert_eq!(
            projects[0].terminals[0].home,
            Some(PathBuf::from("/home/yoichiro"))
        );
    }

    #[test]
    fn sync_updates_display_name_when_cwd_changes_to_new_directory() {
        let (mut session, fake) = session_with_fake(80, 24);
        fake.lock()
            .unwrap()
            .push_incoming(b"\x1b]7;file://host/home/yoichiro/projects/noriba\x07");
        session.pump();
        let tid = TerminalId::new();
        let mut sessions = HashMap::new();
        sessions.insert(tid, session);
        let mut projects = vec![make_project_with_terminal(tid)];
        sync_terminal_cwds(&sessions, &mut projects);

        let session = sessions.get_mut(&tid).unwrap();
        fake.lock()
            .unwrap()
            .push_incoming(b"\x1b]7;file://host/home/yoichiro/projects/noriba/docs\x07");
        session.pump();

        let changed = sync_terminal_cwds(&sessions, &mut projects);
        assert!(changed);
        assert_eq!(projects[0].terminals[0].name, "docs");
    }

    #[test]
    fn sync_does_not_touch_name_when_cwd_unchanged() {
        let (mut session, fake) = session_with_fake(80, 24);
        fake.lock()
            .unwrap()
            .push_incoming(b"\x1b]7;file://host/home/yoichiro/projects/noriba\x07");
        session.pump();
        let tid = TerminalId::new();
        let mut sessions = HashMap::new();
        sessions.insert(tid, session);
        let mut projects = vec![make_project_with_terminal(tid)];
        sync_terminal_cwds(&sessions, &mut projects);
        // Manually override the name — a subsequent same-cwd sync must not clobber it.
        projects[0].terminals[0].name = "custom".to_string();

        let changed = sync_terminal_cwds(&sessions, &mut projects);
        assert!(!changed);
        assert_eq!(projects[0].terminals[0].name, "custom");
    }

    #[test]
    fn is_pathlike_windows_exe_path() {
        assert!(is_pathlike_title(r"C:\Program Files\PowerShell\7\pwsh.exe"));
    }

    #[test]
    fn is_pathlike_windows_wsl_exe() {
        assert!(is_pathlike_title(r"C:\WINDOWS\system32\wsl.exe"));
    }

    #[test]
    fn is_pathlike_bare_exe_name() {
        assert!(is_pathlike_title("cmd.exe"));
        assert!(is_pathlike_title("cmd.exe ")); // trailing space
        assert!(is_pathlike_title("PWSH.EXE")); // case-insensitive
    }

    #[test]
    fn is_fixed_prompt_title_shell_process_names() {
        assert!(is_fixed_prompt_title("pwsh"));
        assert!(is_fixed_prompt_title("PowerShell"));
        assert!(is_fixed_prompt_title("cmd"));
        assert!(is_fixed_prompt_title("wsl"));
        assert!(is_fixed_prompt_title("bash"));
        assert!(is_fixed_prompt_title("zsh"));
        assert!(is_fixed_prompt_title(
            r"C:\Program Files\PowerShell\7\pwsh.exe"
        ));
        assert!(!is_fixed_prompt_title("my-task"));
        assert!(!is_fixed_prompt_title("PowerShell 7"));
    }

    #[test]
    fn is_pathlike_posix_path() {
        assert!(is_pathlike_title("/usr/local/bin/bash"));
        assert!(is_pathlike_title("/mnt/c/projects/noriba"));
    }

    #[test]
    fn not_pathlike_plain_label() {
        assert!(!is_pathlike_title("pwsh")); // bare word without .exe or path is not path-like
        assert!(!is_pathlike_title("my-task"));
        assert!(!is_pathlike_title("PowerShell 7"));
        assert!(!is_pathlike_title("WSL (Ubuntu)"));
        assert!(!is_pathlike_title("batch job 1"));
        assert!(!is_pathlike_title("yoichiro"));
    }

    #[test]
    fn not_pathlike_home_tilde() {
        // Tilde is not a path separator; a title of just "~" or "yoichiro@host: ~"
        // is a user-facing label and should pass through.
        assert!(!is_pathlike_title("~"));
        assert!(!is_pathlike_title("yoichiro@host: ~"));
    }

    #[test]
    fn not_pathlike_empty_string() {
        assert!(!is_pathlike_title(""));
    }

    #[test]
    fn is_pathlike_utf8_safe_on_non_ascii_titles() {
        // Regression: previous byte-slicing impl panicked when the last 4
        // bytes crossed a multi-byte char boundary (e.g. é = 2 bytes in UTF-8).
        assert!(is_pathlike_title("café.exe")); // ends with .exe after multi-byte
        assert!(!is_pathlike_title("café-batch")); // no path/exe marker, plain label
        assert!(!is_pathlike_title("日本語タスク")); // no ascii .exe or separators
        assert!(!is_pathlike_title("バッチジョブ")); // Japanese label
    }
}
