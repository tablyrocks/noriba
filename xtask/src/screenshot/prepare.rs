//! `cargo xtask screenshot prepare`: build the demo folder and the capture
//! environment (spec §5.2).

use std::path::Path;
use std::process::Command;

use super::{MARKER, kit_dir, profile};

/// Fixed author and committer of the demo repository, so the user's git
/// identity never shows up in it (spec §5.2).
const DEMO_NAME: &str = "noriba demo";
const DEMO_EMAIL: &str = "demo@example.invalid";

/// Path git reads as an empty configuration file.
const NULL_DEVICE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// Inherited variables that would point git at another repository or bring in
/// the user's hooks or configuration (xtask may run from a git hook).
const GIT_ENV_REMOVED: [&str; 9] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_TEMPLATE_DIR",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
];

/// Creates the demo repository in `dir` and the dev profile and Claude Code
/// skills under `state`. `root` is the workspace root.
pub fn prepare(root: &Path, dir: &Path, state: &Path, force: bool) -> Result<u8, String> {
    clear_demo_dir(dir, force)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    // The marker goes first, so that `--force` can clean up a run that failed halfway.
    let marker = dir.join(MARKER);
    std::fs::write(&marker, "").map_err(|e| format!("cannot write {}: {e}", marker.display()))?;

    let repo = dir.join(profile::PROJECT);
    copy_tree(&kit_dir(root), &repo)?;
    git(&repo, &["init", "-b", "main"])?;
    // The SDD agents commit here later, without the environment `git` sets.
    git(&repo, &["config", "user.name", DEMO_NAME])?;
    git(&repo, &["config", "user.email", DEMO_EMAIL])?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-m", "Initial commit: todo app"])?;
    git(&repo, &["switch", "-c", "feature/tags"])?;

    remove_if_present(&state.join("profile"))?;
    profile::write_profile(state, dir)?;
    replace_skills(&root.join("skills"), &state.join("claude").join("skills"))?;

    println!("The demo folder is ready: {}", repo.display());
    println!("Next: run `cargo xtask screenshot launch`, then follow docs/readme-screenshot.md.");
    Ok(0)
}

/// Makes way for a new demo folder. Only a folder holding [`MARKER`] is ever
/// removed, and only with `force`.
fn clear_demo_dir(dir: &Path, force: bool) -> Result<(), String> {
    let cannot_read = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
    if !dir.try_exists().map_err(cannot_read)? {
        return Ok(());
    }
    if std::fs::read_dir(dir)
        .map_err(cannot_read)?
        .next()
        .is_none()
    {
        return Ok(());
    }
    if !force {
        return Err(format!(
            "{} is not empty; pass --force to recreate it",
            dir.display()
        ));
    }
    if !dir.join(MARKER).is_file() {
        return Err(format!(
            "{} was not made by the screenshot kit; not removing it",
            dir.display()
        ));
    }
    remove_if_present(dir)
}

/// Removes the folder `dir` and everything in it; a missing one is fine.
fn remove_if_present(dir: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("cannot remove {}: {e}", dir.display()))
        }
        _ => Ok(()),
    }
}

/// Replaces `to` with a copy of every skill folder in `from`; plain files such
/// as `README.md` are not skills. Nothing outside `to` is touched, so the
/// Claude Code login beside it stays.
fn replace_skills(from: &Path, to: &Path) -> Result<(), String> {
    remove_if_present(to)?;
    let cannot_read = |e: std::io::Error| format!("cannot read {}: {e}", from.display());
    for entry in std::fs::read_dir(from).map_err(cannot_read)? {
        let entry = entry.map_err(cannot_read)?;
        if entry.file_type().map_err(cannot_read)?.is_dir() {
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// Copies the files and folders under `from` into `to`. A symlink is an error,
/// so the copy never follows a link out of `from`.
pub(crate) fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    let cannot_read = |e: std::io::Error| format!("cannot read {}: {e}", from.display());
    std::fs::create_dir_all(to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
    for entry in std::fs::read_dir(from).map_err(cannot_read)? {
        let entry = entry.map_err(cannot_read)?;
        let kind = entry.file_type().map_err(cannot_read)?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if kind.is_symlink() {
            return Err(format!("{} is a symlink; not copying it", source.display()));
        }
        if kind.is_dir() {
            copy_tree(&source, &target)?;
        } else {
            std::fs::copy(&source, &target)
                .map_err(|e| format!("cannot copy {}: {e}", source.display()))?;
        }
    }
    Ok(())
}

/// The `git` invocation [`git`] runs: no shell, no system or user
/// configuration (including the default ignore file), and a fixed identity.
fn git_command(repo: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    for name in GIT_ENV_REMOVED {
        cmd.env_remove(name);
    }
    cmd.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
        .env("GIT_AUTHOR_NAME", DEMO_NAME)
        .env("GIT_AUTHOR_EMAIL", DEMO_EMAIL)
        .env("GIT_COMMITTER_NAME", DEMO_NAME)
        .env("GIT_COMMITTER_EMAIL", DEMO_EMAIL)
        .current_dir(repo)
        .args(["-c", "commit.gpgsign=false", "-c"])
        .arg(format!("core.excludesFile={NULL_DEVICE}"))
        .args(args);
    cmd
}

/// Runs `git` in `repo`; a non-zero exit is an error holding its stderr.
pub(crate) fn git(repo: &Path, args: &[&str]) -> Result<(), String> {
    let command = args.join(" ");
    let out = git_command(repo, args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("cannot run git {command}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {command} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::screenshot::{MARKER, kit_dir, profile};

    /// A temp workspace root, demo folder and state folder.
    struct Fixture {
        tmp: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            let f = Fixture {
                tmp: tempfile::tempdir().unwrap(),
            };
            copy_tree(&kit_dir(&crate::repo_root()), &kit_dir(&f.root())).unwrap();
            for skill in ["noriba-subagent-driven-development", "noriba-list"] {
                write(&f.root().join("skills").join(skill).join("SKILL.md"), skill);
            }
            write(&f.root().join("skills/README.md"), "not a skill");
            write(
                &f.root()
                    .join("skills/noriba-subagent-driven-development/prompts/p.md"),
                "prompt",
            );
            f
        }
        fn root(&self) -> PathBuf {
            self.tmp.path().join("root")
        }
        fn dir(&self) -> PathBuf {
            self.tmp.path().join("demo")
        }
        fn state(&self) -> PathBuf {
            self.tmp.path().join("state")
        }
        fn prepare(&self, force: bool) -> Result<u8, String> {
            prepare(&self.root(), &self.dir(), &self.state(), force)
        }
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn git_output(repo: &Path, args: &[&str]) -> String {
        let out = git_command(repo, args).output().unwrap();
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[test]
    fn prepare_builds_repo_profile_and_skills() {
        let f = Fixture::new();
        assert_eq!(f.prepare(false), Ok(0));
        let repo = f.dir().join("todo-app");
        assert!(f.dir().join(MARKER).is_file());
        assert!(repo.join("docs/plan/tags.md").is_file());
        assert_eq!(
            git_output(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]),
            "feature/tags"
        );
        assert_eq!(
            git_output(&repo, &["log", "--format=%an <%ae>|%cn <%ce>|%s"]),
            "noriba demo <demo@example.invalid>|noriba demo <demo@example.invalid>|Initial commit: todo app"
        );
        assert_eq!(git_output(&repo, &["rev-parse", "main"]).len(), 40);
        assert_eq!(git_output(&repo, &["status", "--porcelain"]), "");
        assert!(
            profile::config_dir(&f.state())
                .join("workspace.toml")
                .is_file()
        );
        let skills = f.state().join("claude/skills");
        let sdd = skills.join("noriba-subagent-driven-development");
        assert!(sdd.join("SKILL.md").is_file());
        assert!(sdd.join("prompts/p.md").is_file());
        assert!(skills.join("noriba-list/SKILL.md").is_file());
        assert!(!skills.join("README.md").exists());
    }

    #[test]
    fn prepare_gives_the_demo_repo_its_own_identity() {
        let f = Fixture::new();
        assert_eq!(f.prepare(false), Ok(0));
        let repo = f.dir().join("todo-app");
        let local = |key: &str| git_output(&repo, &["config", "--local", key]);
        assert_eq!(local("user.name"), "noriba demo");
        assert_eq!(local("user.email"), "demo@example.invalid");
    }

    #[test]
    fn prepare_accepts_an_empty_dir() {
        let f = Fixture::new();
        std::fs::create_dir(f.dir()).unwrap();
        assert_eq!(f.prepare(false), Ok(0));
    }

    #[test]
    fn prepare_refuses_a_non_empty_dir_without_force() {
        let f = Fixture::new();
        write(&f.dir().join(MARKER), "");
        write(&f.dir().join("keep.txt"), "mine");
        let err = f.prepare(false).unwrap_err();
        assert!(err.contains("--force"), "{err}");
        assert!(f.dir().join("keep.txt").is_file());
        assert!(!f.state().exists());
    }

    #[test]
    fn force_never_removes_a_dir_without_the_marker() {
        let f = Fixture::new();
        write(&f.dir().join("keep.txt"), "mine");
        let err = f.prepare(true).unwrap_err();
        assert!(err.contains("not made by the screenshot kit"), "{err}");
        assert_eq!(
            std::fs::read_to_string(f.dir().join("keep.txt")).unwrap(),
            "mine"
        );
        assert!(!f.state().exists());
    }

    #[test]
    fn force_recreates_a_kit_dir() {
        let f = Fixture::new();
        assert_eq!(f.prepare(false), Ok(0));
        write(&f.dir().join("todo-app/left-over.txt"), "x");
        write(&f.state().join("profile/old.txt"), "x");
        assert_eq!(f.prepare(true), Ok(0));
        assert!(!f.dir().join("todo-app/left-over.txt").exists());
        assert!(!f.state().join("profile/old.txt").exists());
        assert!(f.dir().join("todo-app/package.json").is_file());
    }

    #[test]
    fn prepare_keeps_the_claude_login_and_replaces_skills() {
        let f = Fixture::new();
        let claude = f.state().join("claude");
        write(&claude.join(".credentials.json"), "login");
        write(&claude.join("settings.json"), "{}");
        write(&claude.join("skills/stale/SKILL.md"), "old");
        assert_eq!(f.prepare(false), Ok(0));
        assert_eq!(
            std::fs::read_to_string(claude.join(".credentials.json")).unwrap(),
            "login"
        );
        assert!(claude.join("settings.json").is_file());
        assert!(!claude.join("skills/stale").exists());
        assert!(claude.join("skills/noriba-list/SKILL.md").is_file());
    }

    #[test]
    fn copy_tree_refuses_a_symlink() {
        let tmp = tempfile::tempdir().unwrap();
        let from = tmp.path().join("from");
        write(&tmp.path().join("outside/secret.txt"), "s");
        std::fs::create_dir(&from).unwrap();
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(tmp.path().join("outside"), from.join("link"));
        #[cfg(windows)]
        let linked =
            std::os::windows::fs::symlink_dir(tmp.path().join("outside"), from.join("link"));
        if let Err(e) = linked {
            eprintln!("skip: cannot create a symlink: {e}");
            return;
        }
        let to = tmp.path().join("to");
        let err = copy_tree(&from, &to).unwrap_err();
        assert!(err.contains("symlink"), "{err}");
        assert!(!to.join("link").exists());
    }

    #[test]
    fn git_never_sees_the_users_configuration() {
        let cmd = git_command(Path::new("repo"), &["commit"]);
        assert_eq!(cmd.get_program(), "git");
        let env = |name: &str| {
            cmd.get_envs()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()))
        };
        let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
        assert_eq!(env("GIT_CONFIG_NOSYSTEM"), Some(Some("1".into())));
        assert_eq!(env("GIT_CONFIG_GLOBAL"), Some(Some(null.into())));
        for who in ["AUTHOR", "COMMITTER"] {
            assert_eq!(
                env(&format!("GIT_{who}_NAME")),
                Some(Some("noriba demo".into()))
            );
            assert_eq!(
                env(&format!("GIT_{who}_EMAIL")),
                Some(Some("demo@example.invalid".into()))
            );
        }
        // Inherited variables that would point git elsewhere are removed.
        for name in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_TEMPLATE_DIR",
            "GIT_CONFIG_COUNT",
            "GIT_CONFIG_PARAMETERS",
        ] {
            assert_eq!(env(name), Some(None), "{name}");
        }
        let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy()).collect();
        assert!(args.windows(2).any(|w| w == ["-c", "commit.gpgsign=false"]));
    }

    #[test]
    fn a_failing_git_reports_the_command_and_stderr() {
        let tmp = tempfile::tempdir().unwrap();
        let err = git(tmp.path(), &["rev-parse", "--verify", "no-such-ref"]).unwrap_err();
        assert!(err.contains("git rev-parse --verify no-such-ref"), "{err}");
        assert!(err.contains("fatal"), "{err}");
    }
}
