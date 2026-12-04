//! v0.5.2: OS notifications (spec `2026-10-09-noriba-v0.5.2-os-notifications-design.md`).
//! What to show and when is decided here only (`planner`); the platform
//! layer shows, removes and reports clicks.

pub mod planner;
pub mod text;

pub use planner::{
    BROWSER_DATA_TID, CRASH_REPORT_TID, FrameInput, OsNotifyPlanner, PASSCODE_STORE_TID,
};

use crate::state::ids::TerminalId;

/// What the planner asks the platform layer to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OsNotifyCommand {
    /// Show (or replace) the notification of one terminal.
    Post {
        tid: TerminalId,
        title: String,
        body: String,
        group: String,
    },
    /// Remove the notification of one terminal.
    Remove { tid: TerminalId },
    /// Remove every notification this instance shows.
    RemoveAll,
}

/// Why OS notifications cannot be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnavailableReason {
    /// macOS: not running from a signed `.app` bundle.
    NotBundled,
    /// The user turned notifications off for noriba in the OS settings.
    DeniedBySystem,
    /// Windows: the notifier could not be registered.
    RegistrationFailed,
}

/// Whether the OS will show noriba's notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsNotifyAvailability {
    Available,
    /// Permission has not been asked for yet (macOS first post asks).
    NotDetermined,
    Unavailable(UnavailableReason),
}

/// Notification text sent by the agent (OSC 9 / 777 / 99), both optional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotificationText {
    pub title: Option<String>,
    pub body: Option<String>,
}

/// Names a terminal shows in its notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub project: String,
    pub terminal: String,
    /// Grouping key (the project id) for the OS notification center.
    pub group: String,
}

/// A long-running command that just finished in a terminal the user is not
/// looking at (#213: replaces the in-app completion toast).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandCompletion {
    pub command: Option<String>,
    pub exit_code: Option<i32>,
    pub duration_secs: u64,
}

/// The one-line Terminal Settings hint for `availability` (spec §7.2).
pub fn hint_for(availability: OsNotifyAvailability) -> Option<&'static str> {
    match availability {
        OsNotifyAvailability::Available | OsNotifyAvailability::NotDetermined => None,
        OsNotifyAvailability::Unavailable(UnavailableReason::DeniedBySystem) => {
            Some(if cfg!(target_os = "macos") {
                "Turned off in System Settings › Notifications"
            } else {
                "Turned off in Windows Settings › Notifications"
            })
        }
        OsNotifyAvailability::Unavailable(UnavailableReason::NotBundled) => {
            Some("Available only in noriba.app")
        }
        OsNotifyAvailability::Unavailable(UnavailableReason::RegistrationFailed) => {
            Some("Could not register with Windows")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_only_when_unavailable() {
        assert_eq!(hint_for(OsNotifyAvailability::Available), None);
        assert_eq!(hint_for(OsNotifyAvailability::NotDetermined), None);
        assert_eq!(
            hint_for(OsNotifyAvailability::Unavailable(
                UnavailableReason::NotBundled
            )),
            Some("Available only in noriba.app")
        );
        assert!(
            hint_for(OsNotifyAvailability::Unavailable(
                UnavailableReason::DeniedBySystem
            ))
            .unwrap()
            .starts_with("Turned off in")
        );
    }
}
