//! Workspace state persistence schema (spec §4).
//!
//! Serialized to `workspace.toml` under [`crate::paths::config_dir`]
//! (`%APPDATA%\noriba\` on Windows, `~/Library/Application Support/noriba/`
//! on macOS) with round-trip stability (HashSets sorted to Vec, Uuids as
//! strings, ShellChoice as internally-tagged enum). Types here are pure
//! data; I/O lives in [`crate::workspace_io`].

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const CURRENT_WORKSPACE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceState {
    pub schema_version: u32,
    pub sidebar_width: f32,
    #[serde(default)]
    pub active_project: Option<Uuid>,
    #[serde(default)]
    pub active_terminal: Option<Uuid>,
    #[serde(default)]
    pub expanded_projects: Vec<Uuid>,
    #[serde(default)]
    pub projects: Vec<PersistedProject>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedProject {
    pub id: Uuid,
    pub name: String,
    pub is_default: bool,
    #[serde(default)]
    pub terminals: Vec<PersistedTerminalSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedTerminalSpec {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    pub shell: PersistedShellChoice,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PersistedShellChoice {
    PowerShell5,
    PowerShell7,
    Wsl {
        #[serde(default)]
        distro: Option<String>,
    },
    /// unix login shell (`kind = "login_shell"`), see `ShellKind::Login`.
    LoginShell,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> WorkspaceState {
        WorkspaceState {
            schema_version: CURRENT_WORKSPACE_SCHEMA_VERSION,
            sidebar_width: 288.0,
            active_project: Some(uuid::uuid!("01937a1b-3fe2-7000-8000-abcdef012345")),
            active_terminal: Some(uuid::uuid!("01937a1b-3fe2-7001-8000-000000000001")),
            expanded_projects: vec![uuid::uuid!("01937a1b-3fe2-7000-8000-abcdef012345")],
            projects: vec![PersistedProject {
                id: uuid::uuid!("01937a1b-3fe2-7000-8000-abcdef012345"),
                name: "General".into(),
                is_default: true,
                terminals: vec![PersistedTerminalSpec {
                    id: uuid::uuid!("01937a1b-3fe2-7001-8000-000000000001"),
                    name: "wsl".into(),
                    cwd: None,
                    shell: PersistedShellChoice::Wsl {
                        distro: Some("Ubuntu".into()),
                    },
                }],
            }],
        }
    }

    #[test]
    fn serde_round_trip() {
        let original = sample();
        let text = toml::to_string_pretty(&original).unwrap();
        let parsed: WorkspaceState = toml::from_str(&text).unwrap();
        assert_eq!(original, parsed);
    }

    #[test]
    fn broken_toml_fails_parse() {
        let bad = "this is definitely not = valid ][ toml";
        let result: Result<WorkspaceState, _> = toml::from_str(bad);
        assert!(result.is_err());
    }

    #[test]
    fn shell_choice_all_variants_round_trip() {
        for shell in [
            PersistedShellChoice::PowerShell5,
            PersistedShellChoice::PowerShell7,
            PersistedShellChoice::Wsl { distro: None },
            PersistedShellChoice::Wsl {
                distro: Some("Ubuntu".into()),
            },
            PersistedShellChoice::LoginShell,
        ] {
            let text = toml::to_string(&shell).unwrap();
            let parsed: PersistedShellChoice = toml::from_str(&text).unwrap();
            assert_eq!(shell, parsed);
        }
    }

    #[test]
    fn expanded_projects_serializes_as_array_of_strings() {
        let ws = sample();
        let text = toml::to_string(&ws).unwrap();
        assert!(text.contains(r#"expanded_projects = ["01937a1b-3fe2-7000-8000-abcdef012345"]"#));
    }

    #[test]
    fn cwd_defaults_to_none_when_missing() {
        // Ensure `#[serde(default)]` on cwd works: TOML without cwd parses to None.
        let text = r#"
schema_version = 1
sidebar_width = 288.0
expanded_projects = []

[[projects]]
id = "01937a1b-3fe2-7000-8000-abcdef012345"
name = "General"
is_default = true

[[projects.terminals]]
id = "01937a1b-3fe2-7001-8000-000000000001"
name = "wsl"

[projects.terminals.shell]
kind = "wsl"
"#;
        let ws: WorkspaceState = toml::from_str(text).unwrap();
        assert_eq!(ws.projects[0].terminals[0].cwd, None);
        assert!(matches!(
            ws.projects[0].terminals[0].shell,
            PersistedShellChoice::Wsl { distro: None }
        ));
    }
}
