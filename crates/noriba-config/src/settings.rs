use serde::{Deserialize, Serialize};

use crate::schema::SerdeCursorStyle;
use crate::workspace::PersistedShellChoice;

pub const CURRENT_SETTINGS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SettingsState {
    pub schema_version: u32,
    pub window: Option<WindowGeometry>,
    pub drag_drop: DragDropSettings,
    pub last_spawned_shell: Option<PersistedShellChoice>,
    pub terminal: TerminalSettings,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SETTINGS_SCHEMA_VERSION,
            window: None,
            drag_drop: DragDropSettings::default(),
            last_spawned_shell: None,
            terminal: TerminalSettings::default(),
        }
    }
}

/// Terminal-specific appearance and behavior settings (v0.4.0+).
/// Persisted under `[terminal]` in `settings.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalSettings {
    pub font: FontSettings,
    pub cursor: CursorSettings,
    pub color_scheme: String,
    pub bell: BellStyle,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            font: FontSettings::default(),
            cursor: CursorSettings::default(),
            color_scheme: "noriba-dark".into(),
            bell: BellStyle::default(),
        }
    }
}

/// Font settings for the terminal grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FontSettings {
    pub family: String,
    pub size: f32,
}

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            family: "Cascadia Mono".into(),
            size: 14.0,
        }
    }
}

/// Cursor appearance settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CursorSettings {
    pub style: SerdeCursorStyle,
    pub blinking: bool,
}

impl Default for CursorSettings {
    fn default() -> Self {
        Self {
            style: SerdeCursorStyle::Block,
            blinking: true,
        }
    }
}

/// Sound and visual notification behavior when a terminal bell occurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BellStyle {
    #[default]
    All,
    Audible,
    Visual,
    Off,
}

/// Drag-and-drop settings (v0.3.5+). Persisted under `[drag_drop]` in
/// `settings.toml`. Runtime-mutable from v0.4.0 Settings modal onward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DragDropSettings {
    /// When true, Windows-style paths dropped onto a WSL session are
    /// translated to `/mnt/<drive>/...` before being sent as input.
    /// Default false — most WSL topologies (Docker Desktop, custom bind
    /// mounts) don't map cleanly to `/mnt`, so verbatim is the safe
    /// default; users on standard WSL2 opt in.
    pub wsl_translate_paths: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub normal_x: i32,
    pub normal_y: i32,
    pub normal_width: i32,
    pub normal_height: i32,
    pub show_state: WindowShowState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowShowState {
    Normal,
    Maximized,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_round_trips_through_toml() {
        let s = SettingsState::default();
        let text = toml::to_string(&s).expect("serialize default");
        let parsed: SettingsState = toml::from_str(&text).expect("parse default");
        assert_eq!(s, parsed);
    }

    #[test]
    fn empty_toml_yields_defaults() {
        let parsed: SettingsState = toml::from_str("").expect("parse empty");
        assert_eq!(parsed, SettingsState::default());
        assert_eq!(parsed.window, None);
    }

    #[test]
    fn window_missing_yields_none() {
        let parsed: SettingsState =
            toml::from_str("schema_version = 1\n").expect("parse schema-only");
        assert_eq!(parsed.window, None);
    }

    #[test]
    fn window_full_round_trip() {
        let s = SettingsState {
            schema_version: 1,
            window: Some(WindowGeometry {
                normal_x: 100,
                normal_y: 200,
                normal_width: 1200,
                normal_height: 800,
                show_state: WindowShowState::Maximized,
            }),
            drag_drop: DragDropSettings::default(),
            last_spawned_shell: None,
            terminal: TerminalSettings::default(),
        };
        let text = toml::to_string(&s).expect("serialize");
        let parsed: SettingsState = toml::from_str(&text).expect("parse");
        assert_eq!(s, parsed);
    }

    #[test]
    fn show_state_variants_parse_lowercase() {
        let normal: SettingsState = toml::from_str(
            "schema_version = 1\n[window]\nnormal_x = 0\nnormal_y = 0\n\
             normal_width = 100\nnormal_height = 100\nshow_state = \"normal\"\n",
        )
        .expect("parse normal");
        assert_eq!(normal.window.unwrap().show_state, WindowShowState::Normal);

        let max: SettingsState = toml::from_str(
            "schema_version = 1\n[window]\nnormal_x = 0\nnormal_y = 0\n\
             normal_width = 100\nnormal_height = 100\nshow_state = \"maximized\"\n",
        )
        .expect("parse maximized");
        assert_eq!(max.window.unwrap().show_state, WindowShowState::Maximized);
    }

    #[test]
    fn show_state_unknown_string_yields_parse_error() {
        let err = toml::from_str::<SettingsState>(
            "schema_version = 1\n[window]\nnormal_x = 0\nnormal_y = 0\n\
             normal_width = 100\nnormal_height = 100\nshow_state = \"foo\"\n",
        );
        assert!(err.is_err(), "unknown show_state variant must not parse");
    }

    #[test]
    fn drag_drop_defaults_to_false() {
        let s = SettingsState::default();
        assert!(!s.drag_drop.wsl_translate_paths);
    }

    #[test]
    fn drag_drop_true_round_trips_through_toml() {
        let s = SettingsState {
            schema_version: 1,
            window: None,
            drag_drop: DragDropSettings {
                wsl_translate_paths: true,
            },
            last_spawned_shell: None,
            terminal: TerminalSettings::default(),
        };
        let text = toml::to_string(&s).expect("serialize");
        let parsed: SettingsState = toml::from_str(&text).expect("parse");
        assert_eq!(s, parsed);
    }

    #[test]
    fn missing_drag_drop_section_yields_default() {
        // v0.3.4 settings.toml has no [drag_drop] table.
        // #[serde(default)] must fill it with DragDropSettings::default().
        let text = "schema_version = 1\n";
        let parsed: SettingsState = toml::from_str(text).expect("parse");
        assert_eq!(parsed.drag_drop, DragDropSettings::default());
        assert!(!parsed.drag_drop.wsl_translate_paths);
    }

    #[test]
    fn terminal_settings_defaults_and_round_trip() {
        let s = SettingsState::default();
        assert_eq!(s.terminal.font.family, "Cascadia Mono");
        assert_eq!(s.terminal.font.size, 14.0);
        assert_eq!(
            s.terminal.cursor.style,
            crate::schema::SerdeCursorStyle::Block
        );
        assert!(s.terminal.cursor.blinking);
        assert_eq!(s.terminal.color_scheme, "noriba-dark");
        assert_eq!(s.terminal.bell, BellStyle::All);

        let text = toml::to_string(&s).expect("serialize");
        let parsed: SettingsState = toml::from_str(&text).expect("parse");
        assert_eq!(s.terminal, parsed.terminal);
    }

    #[test]
    fn bell_style_kebab_case_serde() {
        for (variant, expected) in [
            (BellStyle::All, "all"),
            (BellStyle::Audible, "audible"),
            (BellStyle::Visual, "visual"),
            (BellStyle::Off, "off"),
        ] {
            #[derive(Serialize, Deserialize, PartialEq, Debug)]
            struct Wrapper {
                bell: BellStyle,
            }
            let serialized = toml::to_string(&Wrapper { bell: variant }).expect("serialize");
            assert_eq!(serialized.trim(), format!("bell = \"{expected}\""));

            let parsed: Wrapper =
                toml::from_str(&format!("bell = \"{expected}\"\n")).expect("deserialize");
            assert_eq!(parsed.bell, variant);
        }
    }

    #[test]
    fn terminal_bell_deserializes_from_toml() {
        let text = "[terminal]\nbell = \"visual\"\n";
        let parsed: SettingsState = toml::from_str(text).expect("parse visual bell");
        assert_eq!(parsed.terminal.bell, BellStyle::Visual);
    }

    #[test]
    fn missing_bell_setting_defaults_to_all() {
        let text = "[terminal]\ncolor_scheme = \"noriba-dark\"\n";
        let parsed: SettingsState = toml::from_str(text).expect("parse without bell");
        assert_eq!(parsed.terminal.bell, BellStyle::All);

        let empty_parsed: SettingsState = toml::from_str("").expect("parse empty");
        assert_eq!(empty_parsed.terminal.bell, BellStyle::All);

        assert_eq!(TerminalSettings::default().bell, BellStyle::All);
    }

    #[test]
    fn missing_terminal_section_yields_defaults() {
        let text = "schema_version = 1\n";
        let parsed: SettingsState = toml::from_str(text).expect("parse");
        assert_eq!(parsed.terminal, TerminalSettings::default());
    }
}

#[cfg(test)]
mod last_spawned_shell_tests {
    use super::*;

    #[test]
    fn last_spawned_shell_defaults_to_none() {
        let s: SettingsState = toml::from_str("").expect("empty toml is valid");
        assert!(s.last_spawned_shell.is_none());
    }

    #[test]
    fn last_spawned_shell_round_trips_ps7() {
        // PersistedShellChoice is internally tagged (`kind`) with
        // snake_case variant names, so a unit variant serializes as a
        // one-key table, not a bare string.
        let toml_str = "[last_spawned_shell]\nkind = \"power_shell7\"\n";
        let s: SettingsState = toml::from_str(toml_str).unwrap();
        assert!(matches!(
            s.last_spawned_shell,
            Some(PersistedShellChoice::PowerShell7)
        ));

        let back = toml::to_string(&s).unwrap();
        assert!(back.contains("last_spawned_shell"));
    }

    #[test]
    fn last_spawned_shell_wsl_round_trips() {
        let toml_str = "[last_spawned_shell]\nkind = \"wsl\"\n";
        let s: SettingsState = toml::from_str(toml_str).unwrap();
        assert!(matches!(
            s.last_spawned_shell,
            Some(PersistedShellChoice::Wsl { .. })
        ));
    }
}
