use noriba_config::{PersistedShellChoice, Profile, SettingsState};
use uuid::Uuid;

#[test]
fn test_profile_deserialization_generates_uuid_if_missing() {
    let toml_str = r#"
        name = "Claude Code (PowerShell 7)"
        shell = { kind = "power_shell7" }
        command = "claude"
    "#;
    let profile: Profile = toml::from_str(toml_str).expect("should deserialize profile");
    assert_eq!(profile.name, "Claude Code (PowerShell 7)");
    assert_eq!(profile.shell, PersistedShellChoice::PowerShell7);
    assert_eq!(profile.command.as_deref(), Some("claude"));
    assert!(!profile.id.is_nil());
}

#[test]
fn a_command_line_with_arguments_is_one_command_string() {
    let toml_str = r#"
        name = "Claude Code (resume)"
        shell = { kind = "power_shell7" }
        command = "claude --resume"
    "#;
    let profile: Profile = toml::from_str(toml_str).expect("should deserialize profile");
    assert_eq!(profile.command.as_deref(), Some("claude --resume"));
}

#[test]
fn test_profile_helpers() {
    let plain = Profile::new_plain_shell("PowerShell 7", PersistedShellChoice::PowerShell7);
    assert_eq!(plain.name, "PowerShell 7");
    assert_eq!(plain.shell, PersistedShellChoice::PowerShell7);
    assert_eq!(plain.command, None);
    assert!(!plain.id.is_nil());

    let agent = Profile::new_agent(
        "Claude Code (PowerShell 7)",
        PersistedShellChoice::PowerShell7,
        "claude",
    );
    assert_eq!(agent.name, "Claude Code (PowerShell 7)");
    assert_eq!(agent.shell, PersistedShellChoice::PowerShell7);
    assert_eq!(agent.command.as_deref(), Some("claude"));
    assert!(!agent.id.is_nil());
}

#[test]
fn test_settings_state_with_profiles_roundtrip() {
    let mut settings = SettingsState::default();
    let profile = Profile {
        id: Uuid::new_v4(),
        name: "Antigravity CLI (WSL: Ubuntu)".to_string(),
        shell: PersistedShellChoice::Wsl {
            distro: Some("Ubuntu".to_string()),
        },
        command: Some("agy".to_string()),
    };
    settings.profiles.push(profile);

    let serialized = toml::to_string(&settings).expect("serialize settings");
    let deserialized: SettingsState = toml::from_str(&serialized).expect("deserialize settings");
    assert_eq!(deserialized.profiles.len(), 1);
    assert_eq!(
        deserialized.profiles[0].name,
        "Antigravity CLI (WSL: Ubuntu)"
    );
    assert_eq!(
        deserialized.profiles[0].shell,
        PersistedShellChoice::Wsl {
            distro: Some("Ubuntu".to_string())
        }
    );
    assert_eq!(deserialized.profiles[0].command.as_deref(), Some("agy"));
}

#[test]
fn test_persisted_terminal_spec_profile_fields_roundtrip() {
    use noriba_config::workspace::PersistedTerminalSpec;

    let profile_id = Uuid::new_v4();
    let spec = PersistedTerminalSpec {
        id: Uuid::new_v4(),
        name: "agent-session".into(),
        cwd: None,
        shell: PersistedShellChoice::PowerShell7,
        profile_id: Some(profile_id),
        command: Some("claude".into()),
        viewer: None,
    };

    let serialized = toml::to_string(&spec).expect("serialize terminal spec");
    assert!(serialized.contains(&profile_id.to_string()));
    assert!(serialized.contains("command = \"claude\""));

    let deserialized: PersistedTerminalSpec =
        toml::from_str(&serialized).expect("deserialize terminal spec");
    assert_eq!(deserialized.profile_id, Some(profile_id));
    assert_eq!(deserialized.command.as_deref(), Some("claude"));
}

#[test]
fn test_persisted_terminal_spec_backward_compatible() {
    use noriba_config::workspace::PersistedTerminalSpec;

    let toml_str = r#"
        id = "01937a1b-3fe2-7001-8000-000000000001"
        name = "pwsh"
        [shell]
        kind = "power_shell7"
    "#;
    let spec: PersistedTerminalSpec = toml::from_str(toml_str).expect("deserialize legacy spec");
    assert_eq!(spec.profile_id, None);
    assert_eq!(spec.command, None);
}
