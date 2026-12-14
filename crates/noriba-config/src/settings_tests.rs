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
    let parsed: SettingsState = toml::from_str("schema_version = 1\n").expect("parse schema-only");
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
