use noriba_config::{PersistedShellChoice, Profile};
use noriba_gui::detect::{MockDetectionProbe, detect_profiles_with_probe, merge_detected_profiles};

#[test]
fn test_detect_profiles_order_and_naming() {
    let mut probe = MockDetectionProbe {
        has_pwsh7: true,
        wsl_distros: vec!["Ubuntu".to_string()],
        installed_agents_win: vec!["claude".to_string(), "agy".to_string()],
        ..Default::default()
    };
    probe
        .installed_agents_wsl
        .insert("Ubuntu".to_string(), vec!["agy".to_string()]);

    let profiles = detect_profiles_with_probe(&probe);
    let names: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).collect();

    assert_eq!(
        names,
        vec![
            "Claude Code (PowerShell 7)",
            "Antigravity CLI (PowerShell 7)",
            "Antigravity CLI (WSL: Ubuntu)",
            "PowerShell 7",
            "WSL: Ubuntu",
        ]
    );

    // Verify fields of synthesized profiles
    assert_eq!(profiles[0].shell, PersistedShellChoice::PowerShell7);
    assert_eq!(profiles[0].command, Some("claude".to_string()));

    assert_eq!(
        profiles[2].shell,
        PersistedShellChoice::Wsl {
            distro: Some("Ubuntu".to_string())
        }
    );
    assert_eq!(profiles[2].command, Some("agy".to_string()));

    assert_eq!(profiles[3].shell, PersistedShellChoice::PowerShell7);
    assert_eq!(profiles[3].command, None);
}

#[test]
fn test_detect_profiles_macos() {
    let probe = MockDetectionProbe {
        has_login_shell: true,
        installed_agents_mac: vec!["claude".to_string(), "codex".to_string()],
        ..Default::default()
    };

    let profiles = detect_profiles_with_probe(&probe);
    let names: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).collect();

    assert_eq!(
        names,
        vec!["Claude Code (Shell)", "Codex CLI (Shell)", "Shell",]
    );

    assert_eq!(profiles[0].shell, PersistedShellChoice::LoginShell);
    assert_eq!(profiles[0].command, Some("claude".to_string()));
    assert_eq!(profiles[2].shell, PersistedShellChoice::LoginShell);
    assert_eq!(profiles[2].command, None);
}

#[test]
fn test_detect_profiles_powershell5() {
    let probe = MockDetectionProbe {
        has_pwsh5: true,
        installed_agents_win: vec!["claude".to_string()],
        ..Default::default()
    };

    let profiles = detect_profiles_with_probe(&probe);
    let names: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).collect();

    assert_eq!(names, vec!["Claude Code (PowerShell 5)", "PowerShell 5",]);
    assert_eq!(profiles[0].shell, PersistedShellChoice::PowerShell5);
}

#[test]
fn test_merge_detected_profiles_preserves_custom_and_appends_new() {
    let custom = Profile::new_agent(
        "My Custom Agent",
        PersistedShellChoice::PowerShell7,
        "my-agent",
    );
    let existing = vec![custom.clone()];
    let detected = vec![Profile::new_agent(
        "Claude Code (PowerShell 7)",
        PersistedShellChoice::PowerShell7,
        "claude",
    )];

    let merged = merge_detected_profiles(&existing, detected);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].name, "My Custom Agent");
    assert_eq!(merged[1].name, "Claude Code (PowerShell 7)");
}

#[test]
fn test_merge_detected_profiles_deduplicates_by_shell_and_command() {
    let custom_claude = Profile::new_agent(
        "My Custom Claude",
        PersistedShellChoice::PowerShell7,
        "claude",
    );
    let existing = vec![custom_claude.clone()];
    let detected = vec![
        Profile::new_agent(
            "Claude Code (PowerShell 7)",
            PersistedShellChoice::PowerShell7,
            "claude",
        ),
        Profile::new_plain_shell("PowerShell 7", PersistedShellChoice::PowerShell7),
    ];

    let merged = merge_detected_profiles(&existing, detected);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].name, "My Custom Claude");
    assert_eq!(merged[1].name, "PowerShell 7");
}
