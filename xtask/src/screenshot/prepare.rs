//! `cargo xtask screenshot prepare`: build the demo folder and the capture
//! environment (spec §5.2).

use std::path::Path;
use std::process::Command;

use super::{
    ENV_FILE, MARKER, check_dirs, credential_hint, debug_dir, kit_dir, profile, refuse_link,
    remove_demo_dir, remove_if_present, todo_project_id,
};

/// Fixed author and committer of the demo repository, so the user's git
/// identity never shows up in it (spec §5.2).
const DEMO_NAME: &str = "noriba demo";
const DEMO_EMAIL: &str = "demo@example.invalid";

/// Path git reads as an empty configuration file.
const NULL_DEVICE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// Inherited variables that would point git at another repository or bring in
/// the user's hooks or configuration (xtask may run from a git hook).
const GIT_ENV_REMOVED: [&str; 10] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_TEMPLATE_DIR",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    // `git config` writes to the file this names instead of the repository's.
    "GIT_CONFIG",
];

/// Creates the demo repository, with the noriba skills as its project skills,
/// in `dir` and the dev profile under `state`. `root` is the workspace root.
pub fn prepare(root: &Path, dir: &Path, state: &Path, force: bool) -> Result<u8, String> {
    prepare_reporting(root, dir, state, force, &mut |hint| println!("{hint}"))
}

/// [`prepare`], handing the credential hint for the profile it replaces to
/// `report`.
fn prepare_reporting(
    root: &Path,
    dir: &Path,
    state: &Path,
    force: bool,
    report: &mut dyn FnMut(String),
) -> Result<u8, String> {
    check_dirs(dir, state)?;
    refuse_link(dir)?;
    refuse_link(state)?;
    // The env script is written, and old skills removed, through this folder.
    refuse_link(&state.join("claude"))?;
    // Before anything is removed: a root the script cannot hold stops here.
    let debug = debug_dir(root);
    let debug = debug
        .to_str()
        .ok_or_else(|| format!("{} is not valid Unicode", debug.display()))?;
    let script = env_script(debug, cfg!(windows))?;
    let remove_old = check_demo_dir(dir, force)?;
    // Reported once the run cannot be refused any more and before any removal:
    // one that fails may take the workspace holding the id with it.
    if let Some(id) = todo_project_id(state) {
        report(credential_hint(id, cfg!(windows)));
    }
    if remove_old {
        remove_demo_dir(dir)?;
    }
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
    // Nor may a global signing setting fail their commits or sign them with the user's key.
    git(&repo, &["config", "commit.gpgsign", "false"])?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-m", "Initial commit: todo app"])?;
    git(&repo, &["switch", "-c", "feature/tags"])?;
    // Project skills, so that the paths the agents show hold no user name. They
    // come after the commit and are excluded, so no agent commits them.
    exclude_from_git(&repo, ".claude/")?;
    // The SDD run's working folder; excluded so the skill does not ask about it.
    exclude_from_git(&repo, ".superpowers/")?;
    copy_skills(&root.join("skills"), &repo.join(".claude").join("skills"))?;

    remove_if_present(&state.join("profile"))?;
    profile::write_profile(state, dir)?;
    let claude = state.join("claude");
    // An earlier version of the kit put the skills here.
    remove_if_present(&claude.join("skills"))?;
    std::fs::create_dir_all(&claude)
        .map_err(|e| format!("cannot create {}: {e}", claude.display()))?;
    let env_file = claude.join(ENV_FILE);
    std::fs::write(&env_file, script)
        .map_err(|e| format!("cannot write {}: {e}", env_file.display()))?;

    println!("The demo folder is ready: {}", repo.display());
    println!("Next: run `cargo xtask screenshot launch`, then follow docs/readme-screenshot.md.");
    Ok(0)
}

/// The [`ENV_FILE`] script: one line putting `debug_dir` first on the `PATH`
/// of a POSIX shell. A Windows path is rewritten the way Git Bash spells it
/// (`C:\a` to `/c/a`). A path the shell would expand or end the quotes on is
/// refused rather than escaped.
fn env_script(debug_dir: &str, windows: bool) -> Result<String, String> {
    if debug_dir.contains(['"', '$', '`', '\n']) {
        return Err(format!(
            "{debug_dir} cannot be quoted in a shell script; move the repository"
        ));
    }
    let path = if windows {
        let slashed = debug_dir.replace('\\', "/");
        match slashed.split_once(':') {
            Some((drive, rest)) if drive.len() == 1 => {
                format!("/{}{rest}", drive.to_ascii_lowercase())
            }
            _ => slashed,
        }
    } else {
        debug_dir.to_string()
    };
    Ok(format!("export PATH=\"{path}:$PATH\"\n"))
}

/// Whether the old demo folder has to be removed to make way for a new one.
/// Only a folder holding [`MARKER`] is ever removed, and only with `force`.
fn check_demo_dir(dir: &Path, force: bool) -> Result<bool, String> {
    let cannot_read = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
    if !dir.try_exists().map_err(cannot_read)? {
        return Ok(false);
    }
    if std::fs::read_dir(dir)
        .map_err(cannot_read)?
        .next()
        .is_none()
    {
        return Ok(false);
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
    Ok(true)
}

/// Adds `pattern` to the exclude file of the repository `repo` itself.
fn exclude_from_git(repo: &Path, pattern: &str) -> Result<(), String> {
    use std::io::Write;
    let info = repo.join(".git").join("info");
    let file = info.join("exclude");
    std::fs::create_dir_all(&info)
        .and_then(|()| {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&file)
        })
        // The leading newline keeps the pattern off an unterminated last line.
        .and_then(|mut exclude| writeln!(exclude, "\n{pattern}"))
        .map_err(|e| format!("cannot write {}: {e}", file.display()))
}

/// Copies every skill folder in `from` into `to`; plain files such as
/// `README.md` are not skills.
fn copy_skills(from: &Path, to: &Path) -> Result<(), String> {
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
/// configuration (including the default ignore and attributes files), no hooks,
/// and a fixed identity.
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
        .arg("-c")
        .arg(format!("core.attributesFile={NULL_DEVICE}"))
        .arg("-c")
        .arg(format!("core.hooksPath={NULL_DEVICE}"))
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

    use super::super::testing::symlink_dir;
    use super::*;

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
        let skills = repo.join(".claude/skills");
        let sdd = skills.join("noriba-subagent-driven-development");
        assert!(sdd.join("SKILL.md").is_file());
        assert!(sdd.join("prompts/p.md").is_file());
        assert!(skills.join("noriba-list/SKILL.md").is_file());
        assert!(!skills.join("README.md").exists());
    }

    #[test]
    fn prepare_keeps_the_skills_out_of_git() {
        let f = Fixture::new();
        assert_eq!(f.prepare(false), Ok(0));
        let repo = f.dir().join("todo-app");
        let exclude = std::fs::read_to_string(repo.join(".git/info/exclude")).unwrap();
        for pattern in [".claude/", ".superpowers/"] {
            assert!(exclude.lines().any(|line| line == pattern), "{exclude}");
        }
        assert!(repo.join(".claude/skills/noriba-list/SKILL.md").is_file());
        assert_eq!(git_output(&repo, &["status", "--porcelain"]), "");
        assert_eq!(git_output(&repo, &["ls-files", ".claude"]), "");
    }

    #[test]
    fn prepare_gives_the_demo_repo_its_own_identity() {
        let f = Fixture::new();
        assert_eq!(f.prepare(false), Ok(0));
        let repo = f.dir().join("todo-app");
        let local = |key: &str| git_output(&repo, &["config", "--local", key]);
        assert_eq!(local("user.name"), "noriba demo");
        assert_eq!(local("user.email"), "demo@example.invalid");
        assert_eq!(local("commit.gpgsign"), "false");
    }

    #[test]
    fn prepare_writes_the_env_file() {
        let f = Fixture::new();
        let file = f.state().join("claude").join("noriba-env.sh");
        write(&file, "stale");
        assert_eq!(f.prepare(false), Ok(0));
        let debug = f.root().join("target").join("debug");
        let script = env_script(debug.to_str().unwrap(), cfg!(windows)).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), script);
    }

    #[test]
    fn the_env_script_puts_the_debug_folder_first() {
        assert_eq!(
            env_script(r"C:\Users\a b\noriba\target\debug", true).unwrap(),
            "export PATH=\"/c/Users/a b/noriba/target/debug:$PATH\"\n"
        );
        assert_eq!(
            env_script("/Users/a/noriba/target/debug", false).unwrap(),
            "export PATH=\"/Users/a/noriba/target/debug:$PATH\"\n"
        );
    }

    #[test]
    fn the_env_script_refuses_what_a_shell_would_expand() {
        for bad in ["/a\"b", "/a$b", "/a`b", "/a\nb"] {
            assert!(env_script(bad, false).is_err(), "{bad:?}");
        }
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

    #[cfg(windows)]
    #[test]
    fn a_force_that_fails_halfway_can_be_run_again() {
        use std::os::windows::fs::OpenOptionsExt;
        let f = Fixture::new();
        assert_eq!(f.prepare(false), Ok(0));
        // No sharing: the file cannot be deleted while it is open.
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(f.dir().join("todo-app/package.json"))
            .unwrap();
        let err = f.prepare(true).unwrap_err();
        assert!(err.contains("cannot remove"), "{err}");
        assert!(f.dir().join(MARKER).is_file());
        drop(held);
        assert_eq!(f.prepare(true), Ok(0));
    }

    /// Runs `prepare` and returns its result with the hints it reported.
    fn prepare_hints(f: &Fixture, force: bool) -> (Result<u8, String>, Vec<String>) {
        let mut hints = Vec::new();
        let result = prepare_reporting(&f.root(), &f.dir(), &f.state(), force, &mut |hint| {
            hints.push(hint)
        });
        (result, hints)
    }

    fn todo_id(f: &Fixture) -> String {
        let file = profile::config_dir(&f.state()).join("workspace.toml");
        let workspace =
            noriba_config::workspace_io::load(&noriba_config::workspace_io::WorkspacePath { file })
                .unwrap();
        let todo = workspace.projects.iter().find(|p| p.name == "todo-app");
        todo.unwrap().id.to_string()
    }

    #[test]
    fn a_first_prepare_has_no_credential_hint() {
        let f = Fixture::new();
        assert_eq!(prepare_hints(&f, false), (Ok(0), Vec::new()));
    }

    #[test]
    fn a_second_prepare_reports_the_replaced_credential() {
        let f = Fixture::new();
        assert_eq!(f.prepare(false), Ok(0));
        let first = todo_id(&f);
        // A refused run replaces nothing, so it must not invite a removal.
        let (refused, hints) = prepare_hints(&f, false);
        assert!(refused.is_err());
        assert_eq!(hints, Vec::<String>::new());
        let (result, hints) = prepare_hints(&f, true);
        assert_eq!(result, Ok(0));
        assert_eq!(hints.len(), 1, "{hints:?}");
        assert!(hints[0].contains("noriba-dev"), "{hints:?}");
        if cfg!(windows) {
            assert!(hints[0].contains(&first), "{hints:?}");
        }
        assert_ne!(todo_id(&f), first);
    }

    #[cfg(windows)]
    #[test]
    fn the_credential_hint_comes_before_any_removal() {
        use std::os::windows::fs::OpenOptionsExt;
        let f = Fixture::new();
        assert_eq!(f.prepare(false), Ok(0));
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(f.dir().join("todo-app/package.json"))
            .unwrap();
        let (result, hints) = prepare_hints(&f, true);
        assert!(result.is_err());
        assert_eq!(hints.len(), 1, "{hints:?}");
        drop(held);
    }

    #[test]
    fn prepare_keeps_the_claude_login_and_removes_old_skills() {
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
        // Skills an earlier `prepare` left there would show the user name's path.
        assert!(!claude.join("skills").exists());
    }

    #[test]
    fn prepare_refuses_a_linked_dir_or_state() {
        for linked_state in [false, true] {
            let f = Fixture::new();
            let target = f.tmp.path().join("elsewhere");
            std::fs::create_dir(&target).unwrap();
            let link = if linked_state { f.state() } else { f.dir() };
            if !symlink_dir(&target, &link) {
                return;
            }
            // A trailing separator must not make the check follow the link.
            let trailing =
                PathBuf::from(format!("{}{}", link.display(), std::path::MAIN_SEPARATOR));
            for given in [link.clone(), trailing] {
                let (dir, state) = if linked_state {
                    (f.dir(), given)
                } else {
                    (given, f.state())
                };
                let err = prepare(&f.root(), &dir, &state, true).unwrap_err();
                assert!(err.contains("link"), "{err}");
                assert!(err.contains(&link.display().to_string()), "{err}");
                assert!(std::fs::read_dir(&target).unwrap().next().is_none());
                let other = if linked_state { f.dir() } else { f.state() };
                assert!(!other.exists());
            }
        }
    }

    #[test]
    fn prepare_refuses_a_linked_claude_folder() {
        let f = Fixture::new();
        let target = f.tmp.path().join("elsewhere");
        let skill = target.join("skills/my-skill/SKILL.md");
        write(&skill, "mine");
        std::fs::create_dir(f.state()).unwrap();
        if !symlink_dir(&target, &f.state().join("claude")) {
            return;
        }
        let err = f.prepare(false).unwrap_err();
        assert!(err.contains("link"), "{err}");
        assert!(skill.is_file());
        assert!(!target.join("noriba-env.sh").exists());
        assert!(!f.dir().exists());
    }

    #[test]
    fn prepare_refuses_a_dir_inside_state() {
        let f = Fixture::new();
        let dir = f.state().join("demo");
        let err = prepare(&f.root(), &dir, &f.state(), false).unwrap_err();
        assert!(err.contains("overlap"), "{err}");
        assert!(!f.state().exists());
    }

    #[test]
    fn git_runs_no_hooks() {
        let cmd = git_command(Path::new("repo"), &["commit"]);
        let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy()).collect();
        let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
        let hooks = format!("core.hooksPath={null}");
        assert!(args.windows(2).any(|w| w[0] == "-c" && w[1] == hooks));
    }

    #[test]
    fn copy_tree_refuses_a_symlink() {
        let tmp = tempfile::tempdir().unwrap();
        let from = tmp.path().join("from");
        write(&tmp.path().join("outside/secret.txt"), "s");
        std::fs::create_dir(&from).unwrap();
        if !symlink_dir(&tmp.path().join("outside"), &from.join("link")) {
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
        let removed = [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_OBJECT_DIRECTORY",
            "GIT_COMMON_DIR",
            "GIT_NAMESPACE",
            "GIT_TEMPLATE_DIR",
            "GIT_CONFIG_COUNT",
            "GIT_CONFIG_PARAMETERS",
            "GIT_CONFIG",
        ];
        assert_eq!(GIT_ENV_REMOVED, removed);
        for name in removed {
            assert_eq!(env(name), Some(None), "{name}");
        }
        let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy()).collect();
        for setting in [
            "commit.gpgsign=false".to_string(),
            format!("core.excludesFile={null}"),
            format!("core.attributesFile={null}"),
            format!("core.hooksPath={null}"),
        ] {
            assert!(
                args.windows(2).any(|w| w[0] == "-c" && w[1] == setting),
                "{setting}"
            );
        }
    }

    #[test]
    fn a_failing_git_reports_the_command_and_stderr() {
        let tmp = tempfile::tempdir().unwrap();
        let err = git(tmp.path(), &["rev-parse", "--verify", "no-such-ref"]).unwrap_err();
        assert!(err.contains("git rev-parse --verify no-such-ref"), "{err}");
        assert!(err.contains("fatal"), "{err}");
    }
}
