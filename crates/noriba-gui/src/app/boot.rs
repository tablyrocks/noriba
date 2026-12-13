//! Shared startup loading (v0.5.0-mac.4 D1, spec §3-1): everything the
//! Windows and macOS entry points do between `Config::load_or_default`
//! and building the `App` — reading `workspace.toml` / `settings.toml`,
//! validating `--shell`, the "a restored workspace wins over `--shell`"
//! rule (v0.3.1 spec §6.3), and the crash-diagnostics config derived from
//! the loaded settings.
//!
//! The decision logic is the pure [`plan_boot`] (loaded values in, a
//! [`BootPlan`] out), unit-tested on both OSes; [`load_boot`] is the thin
//! I/O wrapper the entry points call. OS-specific steps stay in each
//! entry point: the native crash handler (SEH filter on Windows, signal
//! handler on macOS), `detect_previous_crash` (both OSes since
//! v0.5.0-mac.5a) and the window geometry restore. `restore_last_spawned_shell` and the per-terminal
//! `or_platform_default()` fallback already run inside the shared
//! `App::from_parts` / `AppState::from_workspace`, so they are not
//! repeated here.

use std::path::PathBuf;

use noriba_config::settings::SettingsState;
use noriba_config::workspace::WorkspaceState;
use noriba_config::{settings_io, workspace_io};

use super::Persistence;
use crate::cli::{Cli, validate_cli_shell};
use crate::crash::CrashConfig;
use crate::state::shell_choice::ShellChoice;

/// Where the persisted startup state lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootPaths {
    pub workspace: PathBuf,
    pub settings: PathBuf,
}

impl BootPaths {
    /// The user's real files under `noriba_config::paths::config_dir()`
    /// (`%APPDATA%\noriba\` on Windows, `~/Library/Application
    /// Support/noriba/` on macOS). Production entry points only — tests
    /// must point `BootPaths` at a temporary directory.
    pub fn user_default() -> Self {
        Self {
            workspace: workspace_io::default_workspace_path(),
            settings: settings_io::default_settings_path(),
        }
    }

    /// `Persistence::Enabled` writing back to these same files.
    pub fn persistence(&self) -> Persistence {
        Persistence::Enabled {
            workspace: self.workspace.clone(),
            settings: self.settings.clone(),
        }
    }
}

/// A non-fatal startup finding; [`load_boot`] logs each one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootWarning {
    /// `--shell` was given but a workspace was restored: the workspace's
    /// per-terminal shells are authoritative (v0.3.1 spec §6.3).
    CliShellIgnored { workspace_file: PathBuf },
}

impl BootWarning {
    pub fn message(&self) -> String {
        match self {
            Self::CliShellIgnored { workspace_file } => format!(
                "workspace restored from {}; --shell ignored",
                workspace_file.display()
            ),
        }
    }
}

/// Everything the entry points hand on to the `App` constructor.
#[derive(Debug)]
pub struct BootPlan {
    pub workspace: Option<WorkspaceState>,
    pub cli_shell: Option<ShellChoice>,
    pub settings: SettingsState,
    pub crash_config: CrashConfig,
    pub warnings: Vec<BootWarning>,
}

impl BootPlan {
    /// Second phase of the v0.4.8 two-phase crash-diagnostics install:
    /// swap the panic hook's runtime config from
    /// `CrashConfig::early_default()` to the loaded settings. Returns the
    /// applied config (both entry points read its `reports_dir` for
    /// `detect_previous_crash`).
    pub fn apply_crash_settings(&self) -> CrashConfig {
        crate::crash::apply_settings(self.crash_config.clone());
        self.crash_config.clone()
    }
}

/// Validate `--shell` (with `-d <distro>`) against this OS. `Ok(None)`
/// when no `--shell` was given; the `Err` string is the exact message the
/// entry points print to stderr before exiting with status 2.
pub fn resolve_cli_shell(cli: &Cli) -> Result<Option<ShellChoice>, String> {
    cli.overrides
        .shell_kind
        .map(|kind| validate_cli_shell(kind, cli.overrides.distribution.clone()))
        .transpose()
}

/// Pure startup decision: `settings = None` (missing / quarantined file)
/// becomes the defaults, and a restored workspace drops `--shell` with a
/// [`BootWarning::CliShellIgnored`].
pub fn plan_boot(
    workspace: Option<WorkspaceState>,
    settings: Option<SettingsState>,
    cli_shell: Option<ShellChoice>,
    paths: &BootPaths,
) -> BootPlan {
    let mut warnings = Vec::new();
    let cli_shell = if workspace.is_some() && cli_shell.is_some() {
        warnings.push(BootWarning::CliShellIgnored {
            workspace_file: paths.workspace.clone(),
        });
        None
    } else {
        cli_shell
    };
    let mut settings = settings.unwrap_or_default();
    // #375 (spec 5.1): invalid names never reach the Network tab or the resolver threads.
    settings.network = settings.network.sanitized();
    let crash_config = CrashConfig::from_settings(&settings.crash_diagnostics);
    BootPlan {
        workspace,
        cli_shell,
        settings,
        crash_config,
        warnings,
    }
}

/// Validate `--shell` first, then load `workspace.toml` and `settings.toml`
/// from `paths` and decide via [`plan_boot`]. An invalid `--shell` returns
/// `Err` before any file is read, so a broken workspace is never quarantined
/// by a run that is going to exit anyway. A missing or broken file is
/// silent / quarantined inside the `noriba-config` loaders and comes back
/// as `None` (first-run mode / default settings).
pub fn load_boot(paths: &BootPaths, cli: &Cli) -> Result<BootPlan, String> {
    let cli_shell = resolve_cli_shell(cli)?;
    let workspace = workspace_io::load(&workspace_io::WorkspacePath {
        file: paths.workspace.clone(),
    });
    let settings = settings_io::load(&paths.settings);
    let plan = plan_boot(workspace, settings, cli_shell, paths);
    for warning in &plan.warnings {
        tracing::warn!("{}", warning.message());
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use noriba_config::settings::{CrashDiagnosticsSettings, SettingsState};
    use noriba_config::workspace::{
        CURRENT_WORKSPACE_SCHEMA_VERSION, PersistedProject, PersistedShellChoice,
        PersistedTerminalSpec, WorkspaceState,
    };
    use noriba_config::{settings_io, workspace_io};

    use super::*;
    use crate::cli::Cli;
    use crate::state::app_state::AppState;
    use crate::state::shell_choice::ShellChoice;

    fn paths_in(dir: &Path) -> BootPaths {
        BootPaths {
            workspace: dir.join("workspace.toml"),
            settings: dir.join("settings.toml"),
        }
    }

    /// Paths for the pure `plan_boot` tests — never touched on disk.
    fn fixed_paths() -> BootPaths {
        paths_in(Path::new("boot-test"))
    }

    fn empty_workspace() -> WorkspaceState {
        WorkspaceState {
            schema_version: CURRENT_WORKSPACE_SCHEMA_VERSION,
            sidebar_width: 288.0,
            sidebar_collapsed: false,
            active_project: None,
            active_terminal: None,
            projects: Vec::new(),
        }
    }

    /// A `--shell` value this OS can run.
    fn available_shell_flag() -> &'static str {
        if cfg!(target_os = "windows") {
            "powershell7"
        } else {
            "login"
        }
    }

    /// A `--shell` value this OS cannot run.
    fn unavailable_shell_flag() -> &'static str {
        if cfg!(target_os = "windows") {
            "login"
        } else {
            "powershell5"
        }
    }

    /// A persisted shell this OS cannot run (a workspace.toml written on
    /// the other OS).
    fn unavailable_persisted_shell() -> PersistedShellChoice {
        if cfg!(target_os = "windows") {
            PersistedShellChoice::LoginShell
        } else {
            PersistedShellChoice::PowerShell5
        }
    }

    #[test]
    fn restored_workspace_ignores_cli_shell_with_a_warning() {
        let paths = fixed_paths();
        let plan = plan_boot(
            Some(empty_workspace()),
            None,
            Some(ShellChoice::platform_default()),
            &paths,
        );
        assert!(plan.cli_shell.is_none(), "--shell must be dropped");
        assert!(plan.workspace.is_some());
        assert_eq!(
            plan.warnings,
            vec![BootWarning::CliShellIgnored {
                workspace_file: paths.workspace.clone()
            }]
        );
        let message = plan.warnings[0].message();
        assert!(message.contains("workspace.toml"), "got: {message}");
        assert!(message.ends_with("; --shell ignored"), "got: {message}");
    }

    #[test]
    fn first_run_keeps_cli_shell_without_warnings() {
        let plan = plan_boot(
            None,
            None,
            Some(ShellChoice::platform_default()),
            &fixed_paths(),
        );
        assert!(plan.cli_shell.is_some());
        assert!(plan.workspace.is_none());
        assert!(plan.warnings.is_empty());
    }

    #[test]
    fn restored_workspace_without_cli_shell_has_no_warning() {
        let plan = plan_boot(Some(empty_workspace()), None, None, &fixed_paths());
        assert!(plan.cli_shell.is_none());
        assert!(plan.warnings.is_empty());
    }

    #[test]
    fn missing_settings_fall_back_to_defaults() {
        let plan = plan_boot(None, None, None, &fixed_paths());
        assert_eq!(plan.settings, SettingsState::default());
        let defaults = CrashDiagnosticsSettings::default();
        assert_eq!(plan.crash_config.enabled, defaults.enabled);
        assert_eq!(
            plan.crash_config.retention_count,
            defaults.retention_count as usize
        );
        assert!(!plan.crash_config.include_pty_output);
        assert!(!plan.crash_config.include_action_history);
    }

    #[test]
    fn crash_config_follows_the_loaded_settings() {
        let settings = SettingsState {
            crash_diagnostics: CrashDiagnosticsSettings {
                retention_count: 5,
                include_action_history: true,
                ..CrashDiagnosticsSettings::default()
            },
            ..SettingsState::default()
        };
        let plan = plan_boot(None, Some(settings.clone()), None, &fixed_paths());
        assert_eq!(plan.settings, settings);
        assert_eq!(plan.crash_config.retention_count, 5);
        assert!(plan.crash_config.include_action_history);
    }

    #[test]
    fn resolve_cli_shell_is_none_without_the_flag() {
        let cli = Cli::parse_from(["noriba"]);
        assert!(matches!(resolve_cli_shell(&cli), Ok(None)));
    }

    #[test]
    fn resolve_cli_shell_accepts_a_shell_this_os_runs() {
        let cli = Cli::parse_from(["noriba", "--shell", available_shell_flag()]);
        assert!(matches!(resolve_cli_shell(&cli), Ok(Some(_))));
    }

    #[test]
    fn resolve_cli_shell_rejects_a_shell_this_os_cannot_run() {
        let flag = unavailable_shell_flag();
        let cli = Cli::parse_from(["noriba", "--shell", flag]);
        let err = resolve_cli_shell(&cli).expect_err("unavailable shell must be rejected");
        assert_eq!(
            err,
            format!("noriba: --shell {flag} is not available on this platform")
        );
    }

    #[test]
    fn load_boot_reads_workspace_and_settings_from_the_given_paths() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let paths = paths_in(dir.path());
        let settings = SettingsState {
            crash_diagnostics: CrashDiagnosticsSettings {
                include_pty_output: true,
                ..CrashDiagnosticsSettings::default()
            },
            ..SettingsState::default()
        };
        workspace_io::save_atomic(
            &workspace_io::WorkspacePath {
                file: paths.workspace.clone(),
            },
            &empty_workspace(),
        )
        .expect("write workspace.toml");
        settings_io::save_atomic(&paths.settings, &settings).expect("write settings.toml");

        let cli = Cli::parse_from(["noriba", "--shell", available_shell_flag()]);
        let plan = load_boot(&paths, &cli).expect("load_boot");

        assert_eq!(plan.workspace, Some(empty_workspace()));
        assert_eq!(plan.settings, settings);
        assert!(plan.crash_config.include_pty_output);
        // The restored workspace wins over --shell (v0.3.1 spec §6.3).
        assert!(plan.cli_shell.is_none());
        assert_eq!(plan.warnings.len(), 1);
    }

    #[test]
    fn load_boot_without_files_is_first_run_with_default_settings() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let paths = paths_in(dir.path());
        let plan = load_boot(&paths, &Cli::parse_from(["noriba"])).expect("load_boot");
        assert!(plan.workspace.is_none());
        assert_eq!(plan.settings, SettingsState::default());
        assert!(plan.warnings.is_empty());
        assert!(!paths.workspace.exists(), "loading must not create files");
        assert!(!paths.settings.exists(), "loading must not create files");
    }

    #[test]
    fn load_boot_sanitizes_the_network_peers() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let paths = paths_in(dir.path());
        std::fs::write(
            &paths.settings,
            "[network]\npeers = [\"Box.Example\", \"bad name\", \"box.example\", \"100.64.0.9\"]\nlookup_port = 80\n",
        )
        .unwrap();
        let plan = load_boot(&paths, &Cli::parse_from(["noriba"])).expect("load_boot");
        assert_eq!(plan.settings.network.peers, ["box.example", "100.64.0.9"]);
        assert_eq!(
            plan.settings.network.lookup_port,
            noriba_config::network::DEFAULT_LOOKUP_PORT
        );
    }

    /// Content of the broken TOML written to both files. If either loader
    /// ran, it would quarantine the file (rename it to `<name>.broken.<ts>`).
    const BROKEN_TOML: &[u8] = b"invalid toml {{{";

    #[test]
    fn load_boot_rejects_unavailable_cli_shell_without_touching_workspace_on_disk() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let paths = paths_in(dir.path());
        write_broken_files(&paths);

        let cli = Cli::parse_from(["noriba", "--shell", unavailable_shell_flag()]);
        let err = load_boot(&paths, &cli).expect_err("unavailable shell must fail");
        assert!(err.contains("--shell"), "got: {err}");

        assert_broken_files_untouched(dir.path(), &paths);
    }

    /// Write the broken TOML to both `workspace.toml` and `settings.toml`.
    fn write_broken_files(paths: &BootPaths) {
        std::fs::write(&paths.workspace, BROKEN_TOML).expect("write broken workspace");
        std::fs::write(&paths.settings, BROKEN_TOML).expect("write broken settings");
    }

    /// Assert both broken files survived byte-for-byte and that no quarantine
    /// sibling was created: the directory holds exactly the two originals.
    fn assert_broken_files_untouched(dir: &Path, paths: &BootPaths) {
        for file in [&paths.workspace, &paths.settings] {
            assert_eq!(
                std::fs::read(file).expect("read broken file"),
                BROKEN_TOML,
                "{} must NOT be quarantined on invalid CLI arguments",
                file.display()
            );
        }
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("read_dir")
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["settings.toml", "workspace.toml"],
            "no quarantine file may appear next to the originals"
        );
    }

    #[test]
    fn restored_terminal_with_a_shell_unavailable_here_falls_back_to_the_platform_default() {
        let project_id = uuid::Uuid::new_v4();
        let terminal_id = uuid::Uuid::new_v4();
        let ws = WorkspaceState {
            active_project: Some(project_id),
            active_terminal: Some(terminal_id),
            projects: vec![PersistedProject {
                id: project_id,
                name: "General".into(),
                is_default: true,
                passcode: None,
                passcode_in_store: false,
                previews_hidden: false,
                terminals: vec![PersistedTerminalSpec {
                    id: terminal_id,
                    name: "shell".into(),
                    cwd: None,
                    shell: unavailable_persisted_shell(),
                    viewer: None,
                    messaging: None,
                    browser: None,
                    front: noriba_config::workspace::PersistedFront::File,
                }],
            }],
            ..empty_workspace()
        };
        let plan = plan_boot(Some(ws), None, None, &fixed_paths());

        let state = AppState::from_workspace(plan.workspace.as_ref().expect("workspace"));
        let restored = &state.projects[0].terminals[0].shell;
        assert!(restored.is_available());
        assert_eq!(
            std::mem::discriminant(restored),
            std::mem::discriminant(&ShellChoice::platform_default())
        );
    }

    #[test]
    fn boot_paths_persistence_points_at_the_same_files() {
        let paths = fixed_paths();
        assert_eq!(
            paths.persistence(),
            crate::app::Persistence::Enabled {
                workspace: paths.workspace.clone(),
                settings: paths.settings.clone(),
            }
        );
    }
}
