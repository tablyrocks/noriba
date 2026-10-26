//! Detection probe trait and test mock.

use std::collections::HashMap;

/// System probe abstraction for detecting shells and installed agents.
pub trait DetectionProbe: Send + Sync {
    /// Whether PowerShell 7 (`pwsh.exe` or `pwsh`) is available.
    fn has_powershell7(&self) -> bool;

    /// Whether Windows PowerShell 5.1 is available.
    fn has_powershell5(&self) -> bool;

    /// List of available WSL distributions.
    fn wsl_distros(&self) -> Vec<String>;

    /// Whether the agent executable is installed on the host OS.
    fn has_agent_on_host(&self, command: &str) -> bool;

    /// Whether the agent executable is installed inside the specified WSL distribution.
    fn has_agent_in_wsl(&self, distro: &str, command: &str) -> bool;

    /// Whether a unix login shell is available (primarily macOS).
    fn has_login_shell(&self) -> bool;
}

/// Hermetic mock probe for testing profile detection synthesis.
#[derive(Debug, Default, Clone)]
pub struct MockDetectionProbe {
    pub has_pwsh7: bool,
    pub has_pwsh5: bool,
    pub has_login_shell: bool,
    pub wsl_distros: Vec<String>,
    pub installed_agents_win: Vec<String>,
    pub installed_agents_mac: Vec<String>,
    pub installed_agents_wsl: HashMap<String, Vec<String>>,
}

impl DetectionProbe for MockDetectionProbe {
    fn has_powershell7(&self) -> bool {
        self.has_pwsh7
    }

    fn has_powershell5(&self) -> bool {
        self.has_pwsh5
    }

    fn wsl_distros(&self) -> Vec<String> {
        self.wsl_distros.clone()
    }

    fn has_agent_on_host(&self, command: &str) -> bool {
        self.installed_agents_win.iter().any(|c| c == command)
            || self.installed_agents_mac.iter().any(|c| c == command)
    }

    fn has_agent_in_wsl(&self, distro: &str, command: &str) -> bool {
        self.installed_agents_wsl
            .get(distro)
            .map(|agents| agents.iter().any(|c| c == command))
            .unwrap_or(false)
    }

    fn has_login_shell(&self) -> bool {
        self.has_login_shell
    }
}
