use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::workspace::PersistedShellChoice;

/// A launch profile representing a shell or shell+agent command combination.
///
/// `command` is a whole command line (`"claude --resume"`): every launch
/// path hands it to a shell as one string (PowerShell `-Command`, `wsl.exe
/// -- …`, `$SHELL -l -c …`), so there is no separate argument list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub name: String,
    pub shell: PersistedShellChoice,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

impl Profile {
    /// Creates a new profile launching a plain shell without any inner command.
    pub fn new_plain_shell(name: impl Into<String>, shell: PersistedShellChoice) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            shell,
            command: None,
        }
    }

    /// Creates a new profile launching an agent command inside the specified shell.
    pub fn new_agent(
        name: impl Into<String>,
        shell: PersistedShellChoice,
        command: impl Into<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            shell,
            command: Some(command.into()),
        }
    }
}
