//! `cargo xtask screenshot clean`: remove what `prepare` made (spec §5.2).

use std::path::Path;

use noriba_config::workspace_io::{self, WorkspacePath};
use uuid::Uuid;

use super::{MARKER, check_dirs, profile, refuse_link, remove_demo_dir, remove_if_present};

/// Removes the demo folder `dir` and the dev profile under `state`; with `all`
/// the whole `state` folder, otherwise the Claude Code login in it stays. A
/// `dir` that holds something but no [`MARKER`] is an error and then nothing at
/// all is removed.
pub fn clean(dir: &Path, state: &Path, all: bool) -> Result<u8, String> {
    check_dirs(dir, state)?;
    refuse_link(dir)?;
    refuse_link(state)?;
    let cannot_read = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
    let has_dir = dir.try_exists().map_err(cannot_read)?;
    let marked = has_dir && dir.join(MARKER).is_file();
    if has_dir
        && !marked
        && std::fs::read_dir(dir)
            .map_err(cannot_read)?
            .next()
            .is_some()
    {
        return Err(format!(
            "{} was not made by the screenshot kit; nothing was removed",
            dir.display()
        ));
    }
    // Printed before the removals: one that fails may take the workspace
    // holding the id with it.
    if let Some(id) = todo_project_id(state) {
        println!("{}", credential_hint(id, cfg!(windows)));
    }
    if marked {
        remove_demo_dir(dir)?;
    } else if has_dir {
        // Empty, so possibly left by a removal that could not take the folder
        // itself; `remove_dir` removes nothing but an empty folder.
        std::fs::remove_dir(dir).map_err(|e| format!("cannot remove {}: {e}", dir.display()))?;
    }
    if all {
        remove_if_present(state)?;
    } else {
        remove_if_present(&state.join("profile"))?;
    }
    println!("The screenshot folders are cleaned up.");
    Ok(0)
}

/// The id of the dev profile's project with a passcode, which names its
/// credential; `None` without a readable workspace.
fn todo_project_id(state: &Path) -> Option<Uuid> {
    let file = profile::config_dir(state).join("workspace.toml");
    let workspace = workspace_io::load(&WorkspacePath { file })?;
    let project = workspace
        .projects
        .iter()
        .find(|p| p.name == profile::PROJECT)?;
    Some(project.id)
}

/// How to get rid of the stored passcode of project `id`. The kit itself never
/// deletes a credential (spec §5.2).
fn credential_hint(id: Uuid, windows: bool) -> String {
    if windows {
        let name = format!("noriba-dev/passcode/{id}");
        format!("Credential Manager may still hold {name}; remove it with: cmdkey /delete:{name}")
    } else {
        "The dev keychain item `noriba-dev` holds every dev profile's passcodes and is left alone."
            .into()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::testing::symlink_dir;
    use super::super::{MARKER, profile};
    use super::*;

    /// A temp demo folder and state folder as `prepare` leaves them.
    struct Fixture {
        tmp: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            let f = Fixture {
                tmp: tempfile::tempdir().unwrap(),
            };
            write(&f.dir().join(MARKER), "");
            write(&f.dir().join("todo-app/package.json"), "{}");
            profile::write_profile(&f.state(), &f.dir()).unwrap();
            write(&f.login(), "login");
            f
        }
        fn dir(&self) -> PathBuf {
            self.tmp.path().join("demo")
        }
        fn state(&self) -> PathBuf {
            self.tmp.path().join("state")
        }
        fn login(&self) -> PathBuf {
            self.state().join("claude/.credentials.json")
        }
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn clean_removes_kit_dir_and_profile_but_keeps_the_login() {
        let f = Fixture::new();
        assert_eq!(clean(&f.dir(), &f.state(), false), Ok(0));
        assert!(!f.dir().exists());
        assert!(!f.state().join("profile").exists());
        assert_eq!(std::fs::read_to_string(f.login()).unwrap(), "login");
    }

    #[test]
    fn clean_all_removes_the_state() {
        let f = Fixture::new();
        assert_eq!(clean(&f.dir(), &f.state(), true), Ok(0));
        assert!(!f.dir().exists());
        assert!(!f.state().exists());
    }

    #[test]
    fn clean_never_removes_a_dir_without_the_marker() {
        for all in [false, true] {
            let f = Fixture::new();
            std::fs::remove_file(f.dir().join(MARKER)).unwrap();
            let err = clean(&f.dir(), &f.state(), all).unwrap_err();
            assert!(err.contains("not made by the screenshot kit"), "{err}");
            assert!(f.dir().join("todo-app/package.json").is_file());
            assert!(f.state().join("profile").is_dir());
            assert!(f.login().is_file());
        }
    }

    #[test]
    fn clean_without_a_prepare_is_ok() {
        let tmp = tempfile::tempdir().unwrap();
        for all in [false, true] {
            let (dir, state) = (tmp.path().join("demo"), tmp.path().join("state"));
            assert_eq!(clean(&dir, &state, all), Ok(0));
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_clean_that_fails_halfway_can_be_run_again() {
        use std::os::windows::fs::OpenOptionsExt;
        let f = Fixture::new();
        // No sharing: the file cannot be deleted while it is open.
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(f.dir().join("todo-app/package.json"))
            .unwrap();
        let err = clean(&f.dir(), &f.state(), false).unwrap_err();
        assert!(err.contains("cannot remove"), "{err}");
        assert!(f.dir().join(MARKER).is_file());
        drop(held);
        assert_eq!(clean(&f.dir(), &f.state(), false), Ok(0));
        assert!(!f.dir().exists());
        assert!(!f.state().join("profile").exists());
    }

    #[test]
    fn clean_removes_an_empty_dir_without_the_marker() {
        let f = Fixture::new();
        std::fs::remove_dir_all(f.dir()).unwrap();
        std::fs::create_dir(f.dir()).unwrap();
        assert_eq!(clean(&f.dir(), &f.state(), false), Ok(0));
        assert!(!f.dir().exists());
    }

    #[test]
    fn clean_refuses_overlapping_folders() {
        let f = Fixture::new();
        write(&f.state().join(MARKER), "");
        let err = clean(&f.state(), &f.state(), false).unwrap_err();
        assert!(err.contains("overlap"), "{err}");
        assert!(f.login().is_file());
    }

    #[test]
    fn clean_refuses_a_linked_dir_or_state() {
        for linked_state in [false, true] {
            let f = Fixture::new();
            let link = f.tmp.path().join("link");
            let target = if linked_state { f.state() } else { f.dir() };
            if !symlink_dir(&target, &link) {
                return;
            }
            let (dir, state) = if linked_state {
                (f.dir(), link)
            } else {
                (link, f.state())
            };
            let err = clean(&dir, &state, true).unwrap_err();
            assert!(err.contains("link"), "{err}");
            assert!(f.dir().join(MARKER).is_file());
            assert!(f.login().is_file());
        }
    }

    #[test]
    fn the_todo_project_id_comes_from_the_workspace() {
        let f = Fixture::new();
        let workspace =
            std::fs::read_to_string(profile::config_dir(&f.state()).join("workspace.toml"))
                .unwrap();
        let id = todo_project_id(&f.state()).unwrap();
        assert!(workspace.contains(&id.to_string()));
        assert_eq!(todo_project_id(&f.tmp.path().join("none")), None);
    }

    #[test]
    fn the_hint_names_the_credential_and_no_passcode() {
        let id = Uuid::new_v4();
        let windows = credential_hint(id, true);
        assert!(
            windows.contains(&format!("cmdkey /delete:noriba-dev/passcode/{id}")),
            "{windows}"
        );
        let mac = credential_hint(id, false);
        assert!(
            mac.contains("noriba-dev") && !mac.contains("cmdkey"),
            "{mac}"
        );
    }
}
