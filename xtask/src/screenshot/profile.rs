//! The noriba dev profile the README screenshot runs with (spec §5.2).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use noriba_config::passcode_policy::{self, PolicyVerdict};
use noriba_config::settings::{SettingsState, WindowGeometry, WindowShowState};
use noriba_config::workspace::{
    CURRENT_WORKSPACE_SCHEMA_VERSION, PersistedFront, PersistedProject, PersistedShellChoice,
    PersistedTerminalSpec, PersistedViewMode, PersistedViewer, WorkspaceState,
};
use noriba_config::workspace_io::{self, WorkspacePath};
use noriba_config::{ThemeConcept, ThemeMode, settings_io};
use uuid::Uuid;

/// The project the captured scene runs in; the only one with a passcode.
pub const PROJECT: &str = "todo-app";

/// The settings of the captured window: Dark Pro, 1600 x 1000.
pub fn settings() -> SettingsState {
    let mut s = SettingsState::default();
    s.appearance.theme = ThemeConcept::Pro;
    s.appearance.mode = ThemeMode::Dark;
    s.window = Some(WindowGeometry {
        normal_x: 80,
        normal_y: 60,
        normal_width: 1600,
        normal_height: 1000,
        show_state: WindowShowState::Normal,
    });
    s
}

/// The projects and terminals of the scene (spec §5.2), with fresh ids and a fresh passcode.
pub fn workspace(demo_dir: &Path, shell: PersistedShellChoice) -> WorkspaceState {
    let terminal = |name: &str, cwd: &Path| PersistedTerminalSpec {
        id: Uuid::new_v4(),
        name: name.into(),
        cwd: Some(cwd.to_path_buf()),
        shell: shell.clone(),
        viewer: None,
        messaging: None,
        browser: None,
        front: PersistedFront::File,
    };
    let project = |name: &str, terminals: Vec<PersistedTerminalSpec>| PersistedProject {
        id: Uuid::new_v4(),
        name: name.into(),
        is_default: false,
        passcode: None,
        passcode_in_store: false,
        previews_hidden: false,
        terminals,
    };
    // `is_default` marks General; the other projects only fill the project rail besides `todo-app`.
    let general = PersistedProject {
        is_default: true,
        ..project("General", vec![terminal("shell", demo_dir)])
    };
    let repo = demo_dir.join(PROJECT);
    let mut controller = terminal("controller", &repo);
    controller.viewer = Some(PersistedViewer {
        path: repo.join("docs").join("plan").join("tags.md"),
        mode: PersistedViewMode::Preview,
        scroll: 0.0,
        pdf_page: None,
        pdf_zoom: None,
    });
    let active_terminal = controller.id;
    let mut todo = project(PROJECT, vec![controller, terminal("tests", &repo)]);
    todo.passcode = Some(new_passcode());
    WorkspaceState {
        schema_version: CURRENT_WORKSPACE_SCHEMA_VERSION,
        sidebar_width: 288.0,
        sidebar_collapsed: false,
        active_project: Some(todo.id),
        active_terminal: Some(active_terminal),
        projects: vec![
            general,
            todo,
            project("blog", vec![terminal("shell", demo_dir)]),
            project("api-server", vec![terminal("shell", demo_dir)]),
        ],
    }
}

/// A random passcode the policy accepts for [`PROJECT`]. Never print or log it.
fn new_passcode() -> String {
    loop {
        let p = passcode_policy::generate_passcode();
        if matches!(passcode_policy::check(&p, PROJECT), Ok(PolicyVerdict::Ok)) {
            return p.to_string();
        }
    }
}

/// The shell the scene's terminals start on this OS.
pub fn native_shell() -> PersistedShellChoice {
    if !cfg!(windows) {
        PersistedShellChoice::LoginShell
    } else if std::env::var_os("PATH").is_some_and(|path| on_path("pwsh.exe", &path)) {
        PersistedShellChoice::PowerShell7
    } else {
        PersistedShellChoice::PowerShell5
    }
}

/// Whether a directory listed in `path` (a `PATH` value) holds the file `name`.
fn on_path(name: &str, path: &OsStr) -> bool {
    std::env::split_paths(path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .any(|dir| dir.join(name).is_file())
}

/// The config folder of the dev profile under the state folder.
pub fn config_dir(state_dir: &Path) -> PathBuf {
    noriba_config::paths::config_dir_in(Some(state_dir.join("profile")), None)
}

/// Writes `settings.toml` and `workspace.toml` of the dev profile.
pub fn write_profile(state_dir: &Path, demo_dir: &Path) -> Result<(), String> {
    let dir = config_dir(state_dir);
    let file = dir.join("settings.toml");
    settings_io::save_atomic(&file, &settings())
        .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    let file = dir.join("workspace.toml");
    workspace_io::save_atomic(
        &WorkspacePath { file: file.clone() },
        &workspace(demo_dir, native_shell()),
    )
    .map_err(|e| format!("cannot write {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_reads_back_through_noriba_config() {
        let state = tempfile::tempdir().unwrap();
        let demo = tempfile::tempdir().unwrap();
        write_profile(state.path(), demo.path()).unwrap();
        let dir = config_dir(state.path());
        let s = settings_io::load(&dir.join("settings.toml")).unwrap();
        assert_eq!(
            (s.appearance.theme, s.appearance.mode),
            (ThemeConcept::Pro, ThemeMode::Dark)
        );
        let window = s.window.unwrap();
        assert_eq!((window.normal_x, window.normal_y), (80, 60));
        assert_eq!((window.normal_width, window.normal_height), (1600, 1000));
        assert_eq!(window.show_state, WindowShowState::Normal);
        let w = workspace_io::load(&WorkspacePath {
            file: dir.join("workspace.toml"),
        })
        .unwrap();
        let p = w.projects.iter().find(|p| p.name == PROJECT).unwrap();
        assert_eq!(w.active_project, Some(p.id));
        assert_eq!(w.active_terminal, Some(p.terminals[0].id));
        // Not `assert_eq!` on the passcode itself: it must never be printed.
        assert!(matches!(
            passcode_policy::check(p.passcode.as_deref().unwrap(), PROJECT),
            Ok(PolicyVerdict::Ok)
        ));
        assert_eq!(p.terminals.len(), 2);
        assert!(
            p.terminals[0]
                .viewer
                .as_ref()
                .unwrap()
                .path
                .ends_with("docs/plan/tags.md")
        );
        assert_eq!(w.projects.iter().filter(|p| p.is_default).count(), 1);
        let names: Vec<_> = w.projects.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["General", "todo-app", "blog", "api-server"]);
        assert!(
            w.projects
                .iter()
                .all(|other| other.name == PROJECT || other.passcode.is_none())
        );
    }

    #[test]
    fn every_run_gets_a_new_passcode() {
        let passcode = || {
            workspace(Path::new("demo"), PersistedShellChoice::LoginShell).projects[1]
                .passcode
                .clone()
        };
        let (a, b) = (passcode(), passcode());
        assert!(a.is_some() && a != b);
    }

    #[test]
    fn finds_pwsh_only_in_a_listed_directory() {
        let empty = tempfile::tempdir().unwrap();
        let with = tempfile::tempdir().unwrap();
        std::fs::write(with.path().join("pwsh.exe"), b"").unwrap();
        let path = std::env::join_paths([empty.path(), with.path()]).unwrap();
        assert!(on_path("pwsh.exe", &path));
        let path = std::env::join_paths([empty.path()]).unwrap();
        assert!(!on_path("pwsh.exe", &path));
        assert!(!on_path("pwsh.exe", OsStr::new("")));
    }
}
