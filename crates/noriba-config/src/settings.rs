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
    pub shell_integration: ShellIntegrationSettings,
    pub notification: NotificationSettings,
    /// v0.4.7: power-management settings.
    #[serde(default)]
    pub power: PowerSettings,
    /// v0.4.8: crash diagnostics settings.
    #[serde(default)]
    pub crash_diagnostics: CrashDiagnosticsSettings,
    /// v0.5.0-mac.4: keyboard settings (Option as Meta).
    #[serde(default)]
    pub keyboard: KeyboardSettings,
    /// v0.4.15: mouse clipboard settings (copy on select, right-click paste).
    #[serde(default)]
    pub clipboard: ClipboardSettings,
    /// v0.5.0: file viewer width and copy format (spec §3.6).
    #[serde(default)]
    pub viewer: ViewerSettings,
    /// v0.5.3: app theme (spec §2.2).
    #[serde(default)]
    pub appearance: crate::appearance::AppearanceSettings,
    /// v0.5.27: sidebar behavior (#140 sidebar motion).
    #[serde(default)]
    pub sidebar: SidebarSettings,
    /// #169: in-app web browser settings.
    #[serde(default)]
    pub browser: crate::browser::BrowserSettings,
    /// #375: named peers and the lookup port.
    #[serde(default)]
    pub network: crate::network::NetworkSettings,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SETTINGS_SCHEMA_VERSION,
            window: None,
            drag_drop: DragDropSettings::default(),
            last_spawned_shell: None,
            terminal: TerminalSettings::default(),
            shell_integration: ShellIntegrationSettings::default(),
            notification: NotificationSettings::default(),
            power: PowerSettings::default(),
            crash_diagnostics: CrashDiagnosticsSettings::default(),
            keyboard: KeyboardSettings::default(),
            clipboard: ClipboardSettings::default(),
            viewer: ViewerSettings::default(),
            appearance: crate::appearance::AppearanceSettings::default(),
            sidebar: SidebarSettings::default(),
            browser: Default::default(),
            network: Default::default(),
        }
    }
}

/// Sidebar settings (v0.5.27, #140). Persisted under `[sidebar]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SidebarSettings {
    /// When true, the sidebar animates its status indicators: the
    /// hop of the wait, error and done dots on rows, cards and tiles
    /// (#140, #158). When false, the dots stay still. Default true.
    pub motion: bool,
}

impl Default for SidebarSettings {
    fn default() -> Self {
        Self { motion: true }
    }
}

/// File viewer settings (v0.5.0). Persisted under `[viewer]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewerSettings {
    /// Viewer share of the main terminal area, 0.0..=1.0 (spec §4.1).
    pub width_ratio: f32,
    pub copy_format: PersistedCopyFormat,
}

impl Default for ViewerSettings {
    fn default() -> Self {
        Self {
            width_ratio: 0.5,
            copy_format: PersistedCopyFormat::Quote,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PersistedCopyFormat {
    #[default]
    Quote,
    Plain,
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

/// Platform default terminal font family. macOS uses Menlo rather than
/// SF Mono because loading SF Mono by name renders as Helvetica
/// (mac.0 spike-03); revisit once the mac.2 FontLoader loads it properly.
pub fn default_font_family() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Cascadia Mono"
    }
    #[cfg(target_os = "macos")]
    {
        "Menlo"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "monospace"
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
            family: default_font_family().into(),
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

/// Which Option key acts as Meta on macOS (v0.5.0-mac.4, spec §1-4 / Q4).
/// Meta keys send `ESC` + the unmodified character instead of the
/// Option-composed one. `Left` (default) keeps the right Option for
/// character input. Read only on macOS; the variants are never cfg-gated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OptionAsMeta {
    Off,
    #[default]
    Left,
    Both,
}

/// Keyboard behavior settings (v0.5.0-mac.4). Persisted under
/// `[keyboard]` in `settings.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyboardSettings {
    pub option_as_meta: OptionAsMeta,
}

/// v0.4.6: shell integration hook toggle (OSC 7 + OSC 133 unified).
/// `false` suppresses hook injection entirely — shells launch as
/// plain PowerShell / bash / zsh with only the v0.3.2 UTF-8
/// encoding assignment on PowerShell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShellIntegrationSettings {
    pub enabled: bool,
}

impl Default for ShellIntegrationSettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// v0.4.6: background command completion notification tuning.
/// `long_command_threshold_secs = 0` sends notifications for all
/// commands (no threshold); `u32::MAX` effectively disables all
/// completion notifications while leaving the failure badge
/// mechanism intact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationSettings {
    pub long_command_threshold_secs: u32,
    /// v0.5.2: show an OS notification when an agent waits for input.
    pub os_notifications: bool,
    /// v0.5.2: show `Waiting for input` instead of the agent's message.
    pub os_notifications_hide_body: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            long_command_threshold_secs: 5,
            os_notifications: true,
            os_notifications_hide_body: false,
        }
    }
}

/// v0.4.7: power-management settings. Only affects the background
/// ambient tick cadence (#148 / #158; it replaced the v0.4.6 spinner tick)
/// — cursor blink rate, foreground repaint, and PTY-driven wake are never
/// throttled.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PowerSettings {
    /// When true AND the machine is power-saving AND the window is not the
    /// foreground, slow the ambient tick from 100ms to 250ms (the Running
    /// label still advances once a second). "Power-saving"
    /// is on battery (DC) OR, on macOS, Low Power Mode (v0.5.0-mac.5a; the
    /// key name predates that and is kept for compatibility). Default true.
    /// Opt out to keep 100ms unconditionally.
    #[serde(default = "default_true")]
    pub battery_defer_background_ticks: bool,
}

fn default_true() -> bool {
    true
}

fn default_retention_count() -> u32 {
    20
}

impl Default for PowerSettings {
    fn default() -> Self {
        Self {
            battery_defer_background_ticks: true,
        }
    }
}

/// v0.4.8: crash diagnostics settings. Configures crash report generation,
/// retention, and notification behavior. Persisted under `[crash_diagnostics]`
/// in `settings.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrashDiagnosticsSettings {
    /// Enable crash report generation and persistence. Default true.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Maximum number of crash reports to retain before cleanup. Default 20.
    #[serde(default = "default_retention_count")]
    pub retention_count: u32,
    /// Include PTY session output in crash reports (privacy-sensitive).
    /// Default false.
    #[serde(default)]
    pub include_pty_output: bool,
    /// Include action history in crash reports (privacy-sensitive).
    /// Default false.
    #[serde(default)]
    pub include_action_history: bool,
    /// Generate minidump files (.dmp) for native debugging. Default true.
    #[serde(default = "default_true")]
    pub generate_minidump: bool,
    /// Notify user on startup if unprocessed crash reports exist. Default true.
    #[serde(default = "default_true")]
    pub notify_on_startup: bool,
}

impl Default for CrashDiagnosticsSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            retention_count: 20,
            include_pty_output: false,
            include_action_history: false,
            generate_minidump: true,
            notify_on_startup: true,
        }
    }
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

/// Mouse clipboard settings (v0.4.15). Persisted under `[clipboard]` in
/// `settings.toml`; both default to enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardSettings {
    /// Copy the selection to the clipboard when a mouse selection ends
    /// (drag, double-click word, triple-click line).
    pub copy_on_select: bool,
    /// Paste the clipboard on a right click in the terminal body.
    pub right_click_paste: bool,
}

impl Default for ClipboardSettings {
    fn default() -> Self {
        Self {
            copy_on_select: true,
            right_click_paste: true,
        }
    }
}

/// The `[window]` section. Windows: physical pixels, virtual-screen
/// coordinates of the outer window rect (`WINDOWPLACEMENT`). macOS
/// (v0.5.0-mac.4): points of the `NSWindow` frame, top-left origin at the
/// primary screen's top edge (`y_top = primary_height − (y + h)`). A
/// Maximized window records its pre-maximize (pre-zoom) rect.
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
    #[test]
    fn viewer_section_defaults_and_round_trips() {
        let d = SettingsState::default();
        assert_eq!(d.viewer.width_ratio, 0.5);
        assert_eq!(d.viewer.copy_format, PersistedCopyFormat::Quote);
        let missing: SettingsState = toml::from_str(
            "schema_version = 1
",
        )
        .unwrap();
        assert_eq!(missing.viewer, ViewerSettings::default());
        let s = SettingsState {
            viewer: ViewerSettings {
                width_ratio: 0.4,
                copy_format: PersistedCopyFormat::Plain,
            },
            ..SettingsState::default()
        };
        let text = toml::to_string(&s).unwrap();
        assert!(
            text.contains("[viewer]") && text.contains("copy_format = \"plain\""),
            "{text}"
        );
        let parsed: SettingsState = toml::from_str(&text).unwrap();
        assert_eq!(parsed.viewer, s.viewer);
    }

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
            shell_integration: ShellIntegrationSettings::default(),
            notification: NotificationSettings::default(),
            power: PowerSettings::default(),
            crash_diagnostics: CrashDiagnosticsSettings::default(),
            keyboard: KeyboardSettings::default(),
            clipboard: ClipboardSettings::default(),
            viewer: ViewerSettings::default(),
            appearance: crate::appearance::AppearanceSettings::default(),
            sidebar: SidebarSettings::default(),
            browser: Default::default(),
            network: Default::default(),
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
            shell_integration: ShellIntegrationSettings::default(),
            notification: NotificationSettings::default(),
            power: PowerSettings::default(),
            crash_diagnostics: CrashDiagnosticsSettings::default(),
            keyboard: KeyboardSettings::default(),
            clipboard: ClipboardSettings::default(),
            viewer: ViewerSettings::default(),
            appearance: crate::appearance::AppearanceSettings::default(),
            sidebar: SidebarSettings::default(),
            browser: Default::default(),
            network: Default::default(),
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
        assert_eq!(s.terminal.font.family, crate::default_font_family());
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

    #[test]
    fn shell_integration_settings_default_is_enabled() {
        let s = ShellIntegrationSettings::default();
        assert!(s.enabled, "shell integration must be enabled by default");
    }

    #[test]
    fn notification_settings_default_threshold_is_five_seconds() {
        let s = NotificationSettings::default();
        assert_eq!(s.long_command_threshold_secs, 5);
    }

    #[test]
    fn settings_includes_shell_integration_and_notification_sections() {
        let s = SettingsState::default();
        assert!(s.shell_integration.enabled);
        assert_eq!(s.notification.long_command_threshold_secs, 5);
    }

    #[test]
    fn settings_deserializes_from_toml_without_new_sections_using_defaults() {
        // Simulates a v0.4.5 settings.toml with no [shell_integration] or [notification].
        let toml_str = r#"
            schema_version = 1
            [drag_drop]
            [terminal]
        "#;
        let s: SettingsState = toml::from_str(toml_str).expect("must deserialize with defaults");
        assert!(s.shell_integration.enabled);
        assert_eq!(s.notification.long_command_threshold_secs, 5);
    }

    #[test]
    fn shell_integration_settings_round_trips_when_disabled() {
        let s = SettingsState {
            shell_integration: ShellIntegrationSettings { enabled: false },
            ..SettingsState::default()
        };
        let toml_str = toml::to_string(&s).expect("serialize");
        let s2: SettingsState = toml::from_str(&toml_str).expect("deserialize");
        assert!(!s2.shell_integration.enabled);
    }

    #[test]
    fn notification_settings_round_trips_custom_threshold() {
        let s = SettingsState {
            notification: NotificationSettings {
                long_command_threshold_secs: 30,
                ..NotificationSettings::default()
            },
            ..SettingsState::default()
        };
        let toml_str = toml::to_string(&s).expect("serialize");
        let s2: SettingsState = toml::from_str(&toml_str).expect("deserialize");
        assert_eq!(s2.notification.long_command_threshold_secs, 30);
    }

    #[test]
    fn os_notification_settings_default_and_round_trip() {
        let d = NotificationSettings::default();
        assert!(d.os_notifications);
        assert!(!d.os_notifications_hide_body);
        let old: SettingsState = toml::from_str(concat!(
            "[notification]",
            "\n",
            "long_command_threshold_secs = 7",
            "\n"
        ))
        .unwrap();
        assert_eq!(old.notification.long_command_threshold_secs, 7);
        assert!(
            old.notification.os_notifications,
            "missing key -> default on"
        );
        let mut s = SettingsState::default();
        s.notification.os_notifications = false;
        s.notification.os_notifications_hide_body = true;
        let back: SettingsState = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        assert!(!back.notification.os_notifications);
        assert!(back.notification.os_notifications_hide_body);
    }

    mod crash_diagnostics {
        use super::*;

        #[test]
        fn crash_diagnostics_defaults() {
            let cfg = CrashDiagnosticsSettings::default();
            assert!(cfg.enabled);
            assert_eq!(cfg.retention_count, 20);
            assert!(!cfg.include_pty_output);
            assert!(!cfg.include_action_history);
            assert!(cfg.generate_minidump);
            assert!(cfg.notify_on_startup);
        }

        #[test]
        fn settings_state_missing_crash_section_uses_defaults() {
            let toml = "";
            let s: SettingsState = toml::from_str(toml).unwrap();
            assert_eq!(s.crash_diagnostics, CrashDiagnosticsSettings::default());
        }

        #[test]
        fn crash_diagnostics_partial_section_fills_defaults() {
            let toml = r#"
[crash_diagnostics]
retention_count = 5
"#;
            let s: SettingsState = toml::from_str(toml).unwrap();
            assert_eq!(s.crash_diagnostics.retention_count, 5);
            assert!(s.crash_diagnostics.enabled);
            assert!(!s.crash_diagnostics.include_pty_output);
        }

        #[test]
        fn crash_diagnostics_full_section_roundtrip() {
            let toml = r#"
[crash_diagnostics]
enabled = false
retention_count = 100
include_pty_output = true
include_action_history = true
generate_minidump = false
notify_on_startup = false
"#;
            let s: SettingsState = toml::from_str(toml).unwrap();
            assert!(!s.crash_diagnostics.enabled);
            assert_eq!(s.crash_diagnostics.retention_count, 100);
            assert!(s.crash_diagnostics.include_pty_output);
            assert!(s.crash_diagnostics.include_action_history);
            assert!(!s.crash_diagnostics.generate_minidump);
            assert!(!s.crash_diagnostics.notify_on_startup);
        }
    }

    #[test]
    fn v0_5_22_profiles_table_is_ignored() {
        // v0.5.22 wrote `[[profiles]]`; v0.5.24 has no such field and must still load the rest (#127).
        let text = r#"
[[profiles]]
id = "6d2c2c3e-8b7a-4c47-9a6e-0a3d1f2b5c7e"
name = "Claude Code (PowerShell 7)"
command = "claude"

[profiles.shell]
kind = "power_shell7"
"#;
        let s: SettingsState = toml::from_str(text).expect("a v0.5.22 settings file loads");
        assert_eq!(s, SettingsState::default());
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

    #[test]
    fn last_spawned_shell_login_shell_round_trips() {
        let toml_str = "[last_spawned_shell]\nkind = \"login_shell\"\n";
        let s: SettingsState = toml::from_str(toml_str).unwrap();
        assert_eq!(s.last_spawned_shell, Some(PersistedShellChoice::LoginShell));
        let back = toml::to_string(&s).unwrap();
        assert!(back.contains("kind = \"login_shell\""), "got: {back}");
    }
}

#[cfg(test)]
mod v0_4_7_tests {
    use super::*;

    #[test]
    fn power_settings_default_defers_battery_ticks() {
        let ps = PowerSettings::default();
        assert!(ps.battery_defer_background_ticks);
    }

    #[test]
    fn settings_state_default_includes_power_defaults() {
        let ss = SettingsState::default();
        assert!(ss.power.battery_defer_background_ticks);
    }

    #[test]
    fn settings_toml_without_power_section_loads_with_defaults() {
        // A settings.toml written before v0.4.7 will have no [power] table.
        // #[serde(default)] must fall back to PowerSettings::default().
        let toml_src = r#"
[terminal]
color_scheme = "noriba-dark"
[terminal.font]
family = "Cascadia Mono"
size = 14.0
[terminal.cursor]
style = "block"
blinking = true
[drag_drop]
wsl_translate_paths = false
[shell_integration]
enabled = true
[notification]
long_command_threshold_secs = 5
"#;
        let parsed: SettingsState = toml::from_str(toml_src).expect("parse");
        assert!(parsed.power.battery_defer_background_ticks);
    }

    #[test]
    fn settings_toml_with_explicit_power_false_loads_verbatim() {
        let toml_src = r#"
[terminal]
color_scheme = "noriba-dark"
[terminal.font]
family = "Cascadia Mono"
size = 14.0
[terminal.cursor]
style = "block"
blinking = true
[drag_drop]
wsl_translate_paths = false
[shell_integration]
enabled = true
[notification]
long_command_threshold_secs = 5
[power]
battery_defer_background_ticks = false
"#;
        let parsed: SettingsState = toml::from_str(toml_src).expect("parse");
        assert!(!parsed.power.battery_defer_background_ticks);
    }

    #[test]
    fn power_settings_roundtrips_through_toml() {
        let ss = SettingsState::default();
        let toml_out = toml::to_string(&ss).expect("serialize");
        let ss2: SettingsState = toml::from_str(&toml_out).expect("re-parse");
        assert_eq!(ss.power, ss2.power);
    }
}

#[cfg(test)]
mod keyboard_tests {
    use super::*;

    fn parse(src: &str) -> Result<SettingsState, toml::de::Error> {
        toml::from_str(src)
    }

    #[test]
    fn option_as_meta_defaults_to_left() {
        assert_eq!(OptionAsMeta::default(), OptionAsMeta::Left);
        assert_eq!(
            SettingsState::default().keyboard.option_as_meta,
            OptionAsMeta::Left
        );
    }

    #[test]
    fn option_as_meta_values_parse_kebab_case() {
        for (text, want) in [
            ("off", OptionAsMeta::Off),
            ("left", OptionAsMeta::Left),
            ("both", OptionAsMeta::Both),
        ] {
            let s = parse(&format!("[keyboard]\noption_as_meta = \"{text}\"\n")).expect(text);
            assert_eq!(s.keyboard.option_as_meta, want, "{text}");
        }
    }

    #[test]
    fn missing_keyboard_section_or_key_yields_left() {
        assert_eq!(
            parse("schema_version = 1\n")
                .unwrap()
                .keyboard
                .option_as_meta,
            OptionAsMeta::Left
        );
        assert_eq!(
            parse("[keyboard]\n").unwrap().keyboard.option_as_meta,
            OptionAsMeta::Left
        );
    }

    #[test]
    fn unknown_option_as_meta_is_a_parse_error() {
        assert!(parse("[keyboard]\noption_as_meta = \"right\"\n").is_err());
    }

    #[test]
    fn keyboard_settings_round_trip_and_serialize_under_keyboard() {
        let s = SettingsState {
            keyboard: KeyboardSettings {
                option_as_meta: OptionAsMeta::Both,
            },
            ..SettingsState::default()
        };
        let text = toml::to_string(&s).expect("serialize");
        assert!(text.contains("[keyboard]"), "{text}");
        assert!(text.contains("option_as_meta = \"both\""), "{text}");
        assert_eq!(parse(&text).expect("re-parse"), s);
    }
}

#[cfg(test)]
mod font_default_tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn default_font_family_is_cascadia_mono_on_windows() {
        assert_eq!(default_font_family(), "Cascadia Mono");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn default_font_family_is_menlo_on_macos() {
        assert_eq!(default_font_family(), "Menlo");
    }

    #[test]
    fn font_settings_and_font_config_share_the_platform_default() {
        assert_eq!(FontSettings::default().family, default_font_family());
        assert_eq!(crate::FontConfig::default().family, default_font_family());
    }

    #[test]
    fn clipboard_section_missing_defaults_to_both_enabled() {
        let parsed: SettingsState = toml::from_str(
            "schema_version = 1
",
        )
        .expect("parse schema-only");
        assert_eq!(
            parsed.clipboard,
            ClipboardSettings {
                copy_on_select: true,
                right_click_paste: true,
            }
        );
    }

    #[test]
    fn clipboard_partial_section_keeps_the_other_default() {
        let parsed: SettingsState = toml::from_str(
            "[clipboard]
copy_on_select = false
",
        )
        .expect("parse partial");
        assert!(!parsed.clipboard.copy_on_select);
        assert!(parsed.clipboard.right_click_paste);
    }

    #[test]
    fn clipboard_round_trips_through_toml() {
        let s = SettingsState {
            clipboard: ClipboardSettings {
                copy_on_select: false,
                right_click_paste: false,
            },
            ..SettingsState::default()
        };
        let text = toml::to_string(&s).expect("serialize");
        assert!(text.contains("[clipboard]"), "{text}");
        let parsed: SettingsState = toml::from_str(&text).expect("parse");
        assert_eq!(parsed.clipboard, s.clipboard);
    }
}

#[cfg(test)]
mod v0_5_27_tests {
    use super::*;

    #[test]
    fn sidebar_settings_default_enables_motion() {
        assert!(SidebarSettings::default().motion);
        assert!(SettingsState::default().sidebar.motion);
    }

    #[test]
    fn settings_toml_without_sidebar_section_loads_with_motion_on() {
        let parsed: SettingsState = toml::from_str("[terminal]\ncolor_scheme = \"noriba-dark\"\n[terminal.font]\nfamily = \"Cascadia Mono\"\nsize = 14.0\n[terminal.cursor]\nstyle = \"block\"\nblinking = true\n[drag_drop]\nwsl_translate_paths = false\n[shell_integration]\nenabled = true\n[notification]\nlong_command_threshold_secs = 5\n").expect("parse");
        assert!(parsed.sidebar.motion);
    }

    #[test]
    fn sidebar_motion_false_round_trips() {
        let mut s = SettingsState::default();
        s.sidebar.motion = false;
        let text = toml::to_string(&s).expect("serialize");
        assert!(text.contains("[sidebar]") && text.contains("motion = false"));
        let back: SettingsState = toml::from_str(&text).expect("parse");
        assert!(!back.sidebar.motion);
    }
}
