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
    /// v0.5.1: the sidebar is collapsed into the rail. Missing in older
    /// files (= expanded); the schema version is unchanged.
    #[serde(default)]
    pub sidebar_collapsed: bool,
    #[serde(default)]
    pub active_project: Option<Uuid>,
    #[serde(default)]
    pub active_terminal: Option<Uuid>,
    #[serde(default)]
    pub projects: Vec<PersistedProject>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedProject {
    pub id: Uuid,
    pub name: String,
    pub is_default: bool,
    /// v0.5.4: optional passcode for cross-machine terminal messaging isolation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passcode: Option<String>,
    /// #332: the passcode is kept in the OS credential store, not in this file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub passcode_in_store: bool,
    /// #139: the user hid this project's preview carousel. Missing in older files (= shown); keep it before the `terminals` table.
    #[serde(default)]
    pub previews_hidden: bool,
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
    /// v0.5.0: the file viewer this terminal had open (spec §3.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewer: Option<PersistedViewer>,
    /// Issue #65: terminal messaging join state persisted across noriba restarts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub messaging: Option<PersistedMessagingJoin>,
    /// #169: the in-app browser this terminal had open (origin + path only, never query or fragment).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser: Option<PersistedBrowser>,
    /// #169: which pane was in front. Missing in older files (= file).
    #[serde(default, skip_serializing_if = "PersistedFront::is_file")]
    pub front: PersistedFront,
}

/// #169: persisted in-app browser state; `url` is `WebUrl::persisted()` and is re-parsed on restore.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedBrowser {
    pub url: String,
}

/// #169: which pane of a terminal is in front.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PersistedFront {
    #[default]
    File,
    Web,
}

impl PersistedFront {
    pub fn is_file(&self) -> bool {
        matches!(self, Self::File)
    }
}

// Lenient string serde: an unknown value falls back to `File` with a warning
// instead of failing the whole workspace.toml.
impl Serialize for PersistedFront {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match self {
            Self::File => "file",
            Self::Web => "web",
        })
    }
}

impl<'de> Deserialize<'de> for PersistedFront {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        Ok(match raw.as_str() {
            "file" => Self::File,
            "web" => Self::Web,
            _ => {
                tracing::warn!(value = %raw, "unknown persisted front; using file");
                Self::File
            }
        })
    }
}

/// Issue #65 terminal messaging join state persisted per terminal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedMessagingJoin {
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desc: Option<String>,
    #[serde(default)]
    pub auto_enter: bool,
    #[serde(default)]
    pub raw: bool,
    #[serde(default = "default_true")]
    pub share_screen: bool,
}

fn default_true() -> bool {
    true
}

/// v0.5.0 file viewer state persisted per terminal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedViewer {
    pub path: PathBuf,
    #[serde(default)]
    pub mode: PersistedViewMode,
    #[serde(default)]
    pub scroll: f32,
    /// v0.5.8: the PDF page (1-based) and zoom (absent = fit-width) the
    /// terminal was looking at; absent for Markdown and in older files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf_page: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf_zoom: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PersistedViewMode {
    #[default]
    Preview,
    Raw,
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
            sidebar_collapsed: false,
            active_project: Some(uuid::uuid!("01937a1b-3fe2-7000-8000-abcdef012345")),
            active_terminal: Some(uuid::uuid!("01937a1b-3fe2-7001-8000-000000000001")),
            projects: vec![PersistedProject {
                id: uuid::uuid!("01937a1b-3fe2-7000-8000-abcdef012345"),
                name: "General".into(),
                is_default: true,
                passcode: None,
                passcode_in_store: false,
                previews_hidden: false,
                terminals: vec![PersistedTerminalSpec {
                    id: uuid::uuid!("01937a1b-3fe2-7001-8000-000000000001"),
                    name: "wsl".into(),
                    cwd: None,
                    shell: PersistedShellChoice::Wsl {
                        distro: Some("Ubuntu".into()),
                    },
                    viewer: None,
                    messaging: None,
                    browser: None,
                    front: PersistedFront::File,
                }],
            }],
        }
    }

    #[test]
    fn viewer_round_trips_and_is_optional() {
        let mut ws = sample();
        ws.projects[0].terminals[0].viewer = Some(PersistedViewer {
            path: PathBuf::from("/w/README.md"),
            mode: PersistedViewMode::Raw,
            scroll: 0.25,
            pdf_page: None,
            pdf_zoom: None,
        });
        let text = toml::to_string_pretty(&ws).unwrap();
        assert!(text.contains("mode = \"raw\""), "{text}");
        let parsed: WorkspaceState = toml::from_str(&text).unwrap();
        assert_eq!(parsed, ws);
        // A v0.4.x file has no `viewer` and must still load.
        let old = toml::to_string_pretty(&sample()).unwrap();
        assert!(!old.contains("viewer"), "{old}");
        let parsed_old: WorkspaceState = toml::from_str(&old).unwrap();
        assert!(parsed_old.projects[0].terminals[0].viewer.is_none());
    }

    #[test]
    fn messaging_join_round_trips_and_is_optional() {
        let mut ws = sample();
        ws.projects[0].terminals[0].messaging = Some(PersistedMessagingJoin {
            role: "dev".into(),
            desc: Some("builder terminal".into()),
            auto_enter: true,
            raw: false,
            share_screen: true,
        });
        let text = toml::to_string_pretty(&ws).unwrap();
        assert!(text.contains("role = \"dev\""), "{text}");
        assert!(text.contains("desc = \"builder terminal\""), "{text}");
        assert!(text.contains("auto_enter = true"), "{text}");
        let parsed: WorkspaceState = toml::from_str(&text).unwrap();
        assert_eq!(parsed, ws);

        let old = toml::to_string_pretty(&sample()).unwrap();
        assert!(!old.contains("messaging"), "{old}");
        let parsed_old: WorkspaceState = toml::from_str(&old).unwrap();
        assert!(parsed_old.projects[0].terminals[0].messaging.is_none());
    }

    #[test]
    fn pdf_fields_round_trip_and_are_optional() {
        let v = PersistedViewer {
            path: PathBuf::from("/w/r.pdf"),
            mode: PersistedViewMode::Preview,
            scroll: 0.0,
            pdf_page: Some(3),
            pdf_zoom: Some(1.5),
        };
        let toml = toml::to_string(&v).unwrap();
        assert!(
            toml.contains("pdf_page = 3") && toml.contains("pdf_zoom = 1.5"),
            "{toml}"
        );
        assert_eq!(toml::from_str::<PersistedViewer>(&toml).unwrap(), v);
        let old: PersistedViewer =
            toml::from_str("path = \"/w/a.md\"\nmode = \"raw\"\nscroll = 0.25\n").unwrap();
        assert_eq!((old.pdf_page, old.pdf_zoom), (None, None));
        let md = PersistedViewer {
            pdf_page: None,
            pdf_zoom: None,
            ..old
        };
        assert!(
            !toml::to_string(&md).unwrap().contains("pdf_"),
            "absent fields are not written"
        );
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
    fn an_old_file_with_expanded_projects_still_loads() {
        let text = r#"
schema_version = 1
sidebar_width = 288.0
expanded_projects = ["01937a1b-3fe2-7000-8000-abcdef012345"]

[[projects]]
id = "01937a1b-3fe2-7000-8000-abcdef012345"
name = "General"
is_default = true
"#;
        let ws = toml::from_str::<WorkspaceState>(text).expect("an old file loads");
        assert_eq!(ws.projects.len(), 1);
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

    #[test]
    fn sidebar_collapsed_round_trips_and_defaults_to_false() {
        let mut ws = sample();
        ws.sidebar_collapsed = true;
        let text = toml::to_string_pretty(&ws).unwrap();
        assert!(text.contains("sidebar_collapsed = true"), "{text}");
        let parsed: WorkspaceState = toml::from_str(&text).unwrap();
        assert_eq!(parsed, ws);
        // A v0.5.0 file has no `sidebar_collapsed` and opens expanded.
        let old = "schema_version = 1
sidebar_width = 288.0
";
        let parsed_old: WorkspaceState = toml::from_str(old).unwrap();
        assert!(!parsed_old.sidebar_collapsed);
    }

    #[test]
    fn previews_hidden_round_trips_before_the_terminals_table() {
        let mut ws = sample();
        ws.projects[0].previews_hidden = true;
        let text = toml::to_string(&ws).unwrap();
        let flag = text.find("previews_hidden = true").expect(&text);
        let table = text.find("[[projects.terminals]]").expect(&text);
        assert!(flag < table, "{text}");
        let parsed: WorkspaceState = toml::from_str(&text).unwrap();
        assert!(parsed.projects[0].previews_hidden);
    }

    #[test]
    fn a_file_without_previews_hidden_shows_previews() {
        // A v0.5.29 file: the key is absent.
        let text = toml::to_string(&sample())
            .unwrap()
            .replace("previews_hidden = false\n", "");
        let parsed: WorkspaceState = toml::from_str(&text).unwrap();
        assert!(!parsed.projects[0].previews_hidden);
    }

    #[test]
    fn passcode_round_trips_through_toml() {
        let mut ws = sample();
        ws.projects[0].passcode = Some("secret123".into());
        let text = toml::to_string_pretty(&ws).unwrap();
        assert!(text.contains(r#"passcode = "secret123""#), "{text}");
        let parsed: WorkspaceState = toml::from_str(&text).unwrap();
        assert_eq!(parsed.projects[0].passcode.as_deref(), Some("secret123"));
        assert_eq!(parsed, ws);
    }

    #[test]
    fn missing_passcode_defaults_to_none_backward_compatible() {
        let old = r#"
schema_version = 1
sidebar_width = 288.0
expanded_projects = []

[[projects]]
id = "01937a1b-3fe2-7000-8000-abcdef012345"
name = "General"
is_default = true
"#;
        let ws: WorkspaceState = toml::from_str(old).unwrap();
        assert_eq!(ws.projects[0].passcode, None);
        assert!(!ws.projects[0].passcode_in_store);
    }

    #[test]
    fn passcode_in_store_marker_round_trips_without_plain_text() {
        let mut ws = sample();
        ws.projects[0].passcode = None;
        ws.projects[0].passcode_in_store = true;
        let text = toml::to_string_pretty(&ws).unwrap();
        assert!(text.contains("passcode_in_store = true"), "{text}");
        assert!(!text.contains("passcode ="), "{text}");
        let parsed: WorkspaceState = toml::from_str(&text).unwrap();
        assert!(parsed.projects[0].passcode_in_store);
        assert_eq!(parsed.projects[0].passcode, None);
        assert_eq!(parsed, ws);
    }

    #[test]
    fn missing_passcode_in_store_defaults_to_false_and_is_not_written() {
        let ws = sample();
        let text = toml::to_string_pretty(&ws).unwrap();
        assert!(!text.contains("passcode_in_store"), "{text}");
        let parsed: WorkspaceState = toml::from_str(&text).unwrap();
        assert!(!parsed.projects[0].passcode_in_store);
    }

    #[test]
    fn v0_5_22_profile_terminal_loads_as_a_plain_shell_keeping_name_and_cwd() {
        // v0.5.22 / v0.5.23 wrote `profile_id` and `command`; v0.5.24 ignores them (#127).
        let text = r#"
schema_version = 1
sidebar_width = 288.0
expanded_projects = []

[[projects]]
id = "01937a1b-3fe2-7000-8000-abcdef012345"
name = "Remap"
is_default = true

[[projects.terminals]]
id = "01937a1b-3fe2-7001-8000-000000000001"
name = "Claude Code (PowerShell 7)"
cwd = 'C:\work\remap\frontend'
profile_id = "6d2c2c3e-8b7a-4c47-9a6e-0a3d1f2b5c7e"
command = "claude --resume"

[projects.terminals.shell]
kind = "power_shell7"
"#;
        let ws: WorkspaceState = toml::from_str(text).expect("a v0.5.22 file loads");
        let t = &ws.projects[0].terminals[0];
        assert_eq!(t.name, "Claude Code (PowerShell 7)");
        assert_eq!(
            t.cwd.as_deref(),
            Some(std::path::Path::new(r"C:\work\remap\frontend"))
        );
        assert!(matches!(t.shell, PersistedShellChoice::PowerShell7));
    }

    const SPEC_TOML: &str = "id = \"01937a1b-3fe2-7001-8000-000000000001\"
name = \"wsl\"
[shell]
kind = \"power_shell7\"
";

    #[test]
    fn browser_and_front_are_optional_and_round_trip() {
        let t: PersistedTerminalSpec = toml::from_str(SPEC_TOML).unwrap();
        assert_eq!((t.browser.clone(), t.front), (None, PersistedFront::File));
        let mut t2 = t.clone();
        t2.browser = Some(PersistedBrowser {
            url: "https://a.example/p".into(),
        });
        t2.front = PersistedFront::Web;
        let s = toml::to_string(&t2).unwrap();
        assert!(s.contains("front = \"web\""), "{s}");
        assert_eq!(toml::from_str::<PersistedTerminalSpec>(&s).unwrap(), t2);
        assert!(
            !toml::to_string(&t).unwrap().contains("front"),
            "File is not written"
        );
    }

    #[test]
    fn unknown_front_falls_back_to_file() {
        // `front` is a top-level key, so it goes before the [shell] table.
        let hand_edited = format!(
            "front = \"sideways\"
{SPEC_TOML}"
        );
        let t: PersistedTerminalSpec = toml::from_str(&hand_edited).unwrap();
        assert_eq!(t.front, PersistedFront::File);
        assert_eq!(t.name, "wsl", "the rest of the spec still applies");
    }

    #[test]
    fn long_browser_url_round_trips_unchanged() {
        let url = format!("https://a.example/{}", "p/".repeat(2000));
        let mut t: PersistedTerminalSpec = toml::from_str(SPEC_TOML).unwrap();
        t.browser = Some(PersistedBrowser { url: url.clone() });
        let back: PersistedTerminalSpec = toml::from_str(&toml::to_string(&t).unwrap()).unwrap();
        assert_eq!(back.browser.unwrap().url, url);
    }

    #[test]
    fn front_web_without_browser_loads_as_is() {
        // Hand-edited: the restore layer decides what to do; the parser must not fail.
        let text = format!(
            "front = \"web\"
{SPEC_TOML}"
        );
        let t: PersistedTerminalSpec = toml::from_str(&text).unwrap();
        assert_eq!((t.front, t.browser), (PersistedFront::Web, None));
    }
}
