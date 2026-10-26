//! Profile auto-detection engine and synthesis.

use noriba_config::{PersistedShellChoice, Profile};

#[cfg(target_os = "macos")]
pub mod macos;
pub mod probe;
#[cfg(target_os = "windows")]
pub mod windows;

pub use probe::{DetectionProbe, MockDetectionProbe};

#[cfg(target_os = "windows")]
pub use windows::WindowsDetectionProbe as SystemDetectionProbe;

#[cfg(target_os = "macos")]
pub use macos::MacosDetectionProbe as SystemDetectionProbe;

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub use probe::MockDetectionProbe as SystemDetectionProbe;

/// Known AI agents in canonical evaluation order: (command, display_name).
pub const KNOWN_AGENTS: &[(&str, &str)] = &[
    ("claude", "Claude Code"),
    ("agy", "Antigravity CLI"),
    ("codex", "Codex CLI"),
];

/// Synthesizes launch profiles using the provided detection probe.
pub fn detect_profiles_with_probe(probe: &impl DetectionProbe) -> Vec<Profile> {
    let mut profiles = Vec::new();
    let distros = probe.wsl_distros();

    // 1. Agent profiles first (canonical order)
    for &(cmd, display_name) in KNOWN_AGENTS {
        // If on PS7
        if probe.has_powershell7() && probe.has_agent_on_host(cmd) {
            profiles.push(Profile::new_agent(
                format!("{display_name} (PowerShell 7)"),
                PersistedShellChoice::PowerShell7,
                cmd,
            ));
        }

        // For each WSL distro with agent
        for distro in &distros {
            if probe.has_agent_in_wsl(distro, cmd) {
                profiles.push(Profile::new_agent(
                    format!("{display_name} (WSL: {distro})"),
                    PersistedShellChoice::Wsl {
                        distro: Some(distro.clone()),
                    },
                    cmd,
                ));
            }
        }

        // If on PS5
        if probe.has_powershell5() && probe.has_agent_on_host(cmd) {
            profiles.push(Profile::new_agent(
                format!("{display_name} (PowerShell 5)"),
                PersistedShellChoice::PowerShell5,
                cmd,
            ));
        }

        // If on macOS LoginShell
        if probe.has_login_shell() && probe.has_agent_on_host(cmd) {
            profiles.push(Profile::new_agent(
                format!("{display_name} (Shell)"),
                PersistedShellChoice::LoginShell,
                cmd,
            ));
        }
    }

    // 2. Plain shells second
    if probe.has_powershell7() {
        profiles.push(Profile::new_plain_shell(
            "PowerShell 7",
            PersistedShellChoice::PowerShell7,
        ));
    }

    for distro in &distros {
        profiles.push(Profile::new_plain_shell(
            format!("WSL: {distro}"),
            PersistedShellChoice::Wsl {
                distro: Some(distro.clone()),
            },
        ));
    }

    if probe.has_powershell5() {
        profiles.push(Profile::new_plain_shell(
            "PowerShell 5",
            PersistedShellChoice::PowerShell5,
        ));
    }

    if probe.has_login_shell() {
        profiles.push(Profile::new_plain_shell(
            "Shell",
            PersistedShellChoice::LoginShell,
        ));
    }

    profiles
}

/// Convenience function detecting profiles using the host system detection probe.
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub fn detect_profiles() -> Vec<Profile> {
    detect_profiles_with_probe(&SystemDetectionProbe)
}

/// Convenience function detecting profiles on non-supported platforms using a mock probe.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn detect_profiles() -> Vec<Profile> {
    detect_profiles_with_probe(&SystemDetectionProbe::default())
}

/// Merges newly detected profiles into existing profiles, appending only newly discovered combinations.
pub fn merge_detected_profiles(existing: &[Profile], detected: Vec<Profile>) -> Vec<Profile> {
    let mut result = existing.to_vec();
    for profile in detected {
        let exists = result
            .iter()
            .any(|p| p.shell == profile.shell && p.command == profile.command);
        if !exists {
            result.push(profile);
        }
    }
    result
}
