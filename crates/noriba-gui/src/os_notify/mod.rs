//! v0.5.2: OS notifications (spec `2026-10-09-noriba-v0.5.2-os-notifications-design.md`).
//! What to show and when is decided here only (`planner`); the platform
//! layer shows, removes and reports clicks.

pub mod mismatch;
pub mod planner;
pub mod policy;
pub mod text;

pub use planner::{
    BROWSER_DATA_TID, CRASH_REPORT_TID, FrameInput, OsNotifyPlanner, PASSCODE_STORE_TID,
};

use crate::state::ids::{ProjectId, TerminalId};

/// What one notification replaces and what its click does (#357). A terminal's key is its bare id, as it
/// always was, so the notifications shown and the clicks routed before keep working; the project-scoped kinds
/// carry a short prefix that no terminal identifier can have, so no two kinds ever share an identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotifyKey {
    Terminal(TerminalId),
    /// Failed authentications seen by a project's messaging host (`messaging::guard::MismatchNotice`).
    PasscodeMismatch(ProjectId),
    /// A stored passcode that does not meet the passcode policy.
    PasscodePolicy(ProjectId),
}

/// Identifier prefixes of the project-scoped kinds. A UUID never contains a colon.
const MISMATCH_PREFIX: &str = "pm:";
const POLICY_PREFIX: &str = "pp:";

/// What a click on a notification does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickAction {
    /// Bring noriba forward and show this terminal.
    OpenTerminal(TerminalId),
    /// Bring noriba forward and nothing else: the notification names a project, not a terminal.
    BringForward,
}

impl NotifyKey {
    /// The identifier the platform layers use: the Windows toast `Tag` and launch argument (a `Tag` holds at most
    /// 64 characters; the longest here is 39) and, after the instance prefix, the macOS request identifier and
    /// `userInfo`.
    pub fn identifier(&self) -> String {
        match self {
            Self::Terminal(tid) => tid.into_uuid().to_string(),
            Self::PasscodeMismatch(pid) => format!("{MISMATCH_PREFIX}{}", pid.into_uuid()),
            Self::PasscodePolicy(pid) => format!("{POLICY_PREFIX}{}", pid.into_uuid()),
        }
    }

    /// The key an identifier of `identifier()` names; `None` for anything else.
    pub fn parse(identifier: &str) -> Option<Self> {
        let uuid = |s: &str| uuid::Uuid::parse_str(s).ok();
        if let Some(rest) = identifier.strip_prefix(MISMATCH_PREFIX) {
            return uuid(rest).map(|u| Self::PasscodeMismatch(ProjectId::from_uuid(u)));
        }
        if let Some(rest) = identifier.strip_prefix(POLICY_PREFIX) {
            return uuid(rest).map(|u| Self::PasscodePolicy(ProjectId::from_uuid(u)));
        }
        uuid(identifier).map(|u| Self::Terminal(TerminalId::from_uuid(u)))
    }

    /// What a click on this notification does. Only a terminal key may look a terminal up.
    pub fn click_action(&self) -> ClickAction {
        match self {
            Self::Terminal(tid) => ClickAction::OpenTerminal(*tid),
            Self::PasscodeMismatch(_) | Self::PasscodePolicy(_) => ClickAction::BringForward,
        }
    }
}

/// What the planner asks the platform layer to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OsNotifyCommand {
    /// Show (or replace) the notification under `key`.
    Post {
        key: NotifyKey,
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

/// Whether a notification may be posted now: the setting is on and the OS will show it (a macOS permission
/// that is still to be asked for does not stop the post; it is what asks).
pub fn can_post(enabled: bool, availability: OsNotifyAvailability) -> bool {
    enabled && !matches!(availability, OsNotifyAvailability::Unavailable(_))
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

/// The longest identifier a forwarded click may carry: the toast `Tag` limit.
pub const MAX_FORWARDED_CLICK_BYTES: usize = 64;

/// The notification identifier when a packaged process was launched by a toast
/// click: Windows starts the packaged app again with the toast's `launch`
/// value as its only argument. Surrounding whitespace and one pair of quotes
/// are tolerated, nothing else. Unpackaged, or anything else: `None`.
pub fn toast_activation_identifier(args: &[String], packaged: bool) -> Option<String> {
    if !packaged {
        return None;
    }
    let [arg] = args else { return None };
    let arg = arg.trim();
    let arg = arg
        .strip_prefix('"')
        .and_then(|a| a.strip_suffix('"'))
        .unwrap_or(arg);
    NotifyKey::parse(arg).map(|k| k.identifier())
}

/// The identifier in a click forwarded by a relaunched process, or `None` for
/// anything that is not exactly one: bounded, UTF-8, and a `NotifyKey`. The
/// sender may be any process on the desktop.
pub fn decode_forwarded_click(bytes: &[u8]) -> Option<String> {
    if bytes.len() > MAX_FORWARDED_CLICK_BYTES {
        return None;
    }
    let s = std::str::from_utf8(bytes).ok()?;
    let key = NotifyKey::parse(s)?;
    // Only the canonical spelling is accepted.
    (key.identifier() == s).then(|| s.to_string())
}

/// Queue a forwarded click on `queue` when `bytes` decode; whether it did.
pub fn queue_forwarded_click(queue: &std::sync::Mutex<Vec<String>>, bytes: &[u8]) -> bool {
    match decode_forwarded_click(bytes) {
        Some(id) => {
            queue
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(id);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packaged_toast_launch_argument_is_recognised() {
        let t = uuid::Uuid::new_v4();
        let one = |a: &str| vec![a.to_string()];
        assert_eq!(
            toast_activation_identifier(&one(&t.to_string()), true).as_deref(),
            Some(t.to_string().as_str())
        );
        let pm = format!("pm:{t}");
        assert_eq!(
            toast_activation_identifier(&one(&pm), true).as_deref(),
            Some(pm.as_str())
        );
        // Windows may quote it or pad it; nothing else is tolerated.
        assert!(toast_activation_identifier(&one(&format!("\"{t}\"")), true).is_some());
        assert!(toast_activation_identifier(&one(&format!(" {t} ")), true).is_some());
        assert!(toast_activation_identifier(&one(&format!("\"\"{t}\"\"")), true).is_none());
        // Unpackaged, two arguments, none, junk: not an activation.
        assert!(toast_activation_identifier(&one(&t.to_string()), false).is_none());
        let two = vec![t.to_string(), t.to_string()];
        assert!(toast_activation_identifier(&two, true).is_none());
        assert!(toast_activation_identifier(&[], true).is_none());
        for junk in ["--bogus", "", "garbage", "pm:garbage", "C:\\x\\a.md"] {
            assert!(
                toast_activation_identifier(&one(junk), true).is_none(),
                "{junk:?}"
            );
        }
    }

    #[test]
    fn a_forwarded_click_payload_is_bounded_and_validated() {
        let t = uuid::Uuid::new_v4();
        let pm = format!("pm:{t}");
        assert_eq!(
            decode_forwarded_click(t.to_string().as_bytes()).as_deref(),
            Some(t.to_string().as_str())
        );
        assert_eq!(
            decode_forwarded_click(pm.as_bytes()).as_deref(),
            Some(pm.as_str())
        );
        assert_eq!(
            decode_forwarded_click(&[b'a'; MAX_FORWARDED_CLICK_BYTES + 1]),
            None
        );
        assert_eq!(decode_forwarded_click(&[0xff, 0xfe, 0xfd]), None);
        assert_eq!(decode_forwarded_click(b""), None);
        assert_eq!(decode_forwarded_click(format!("{t} ").as_bytes()), None);
        assert_eq!(decode_forwarded_click(format!("\"{t}\"").as_bytes()), None);
        assert_eq!(decode_forwarded_click(b"garbage"), None);
    }

    #[test]
    fn a_forwarded_click_reaches_the_queue_only_when_valid() {
        let q = std::sync::Mutex::new(Vec::new());
        let t = uuid::Uuid::new_v4().to_string();
        assert!(queue_forwarded_click(&q, t.as_bytes()));
        assert!(!queue_forwarded_click(&q, b"nope"));
        assert_eq!(*q.lock().unwrap(), vec![t]);
    }

    #[test]
    fn a_notification_is_possible_when_the_setting_is_on_and_the_os_does_not_refuse() {
        use OsNotifyAvailability::*;
        assert!(can_post(true, Available));
        assert!(can_post(true, NotDetermined), "the first post asks");
        assert!(!can_post(
            true,
            Unavailable(UnavailableReason::DeniedBySystem)
        ));
        assert!(!can_post(false, Available));
    }

    #[test]
    fn project_keys_never_equal_a_terminal_key_nor_each_other() {
        let u = uuid::Uuid::new_v4();
        let all = [
            NotifyKey::Terminal(TerminalId::from_uuid(u)),
            NotifyKey::PasscodeMismatch(ProjectId::from_uuid(u)),
            NotifyKey::PasscodePolicy(ProjectId::from_uuid(u)),
        ];
        let ids: Vec<String> = all.iter().map(NotifyKey::identifier).collect();
        // Even one UUID under the three kinds gives three identifiers.
        let distinct: std::collections::HashSet<&String> = ids.iter().collect();
        assert_eq!(distinct.len(), 3);
        for (key, id) in all.iter().zip(&ids) {
            assert!(
                id.len() <= 64,
                "a Windows toast Tag holds 64 characters: {id}"
            );
            assert_eq!(NotifyKey::parse(id), Some(*key), "{id} round trips");
        }
    }

    #[test]
    fn a_terminal_key_keeps_its_bare_uuid_identifier() {
        let t = TerminalId::new();
        assert_eq!(
            NotifyKey::Terminal(t).identifier(),
            t.into_uuid().to_string()
        );
    }

    #[test]
    fn parse_refuses_what_is_not_an_identifier() {
        let u = uuid::Uuid::new_v4();
        for bad in ["", "garbage", "pm:", "pm:garbage", "xx:garbage"] {
            assert_eq!(NotifyKey::parse(bad), None, "{bad:?}");
        }
        assert_eq!(NotifyKey::parse(&format!("pm {u}")), None);
    }

    #[test]
    fn a_click_on_a_project_key_only_brings_the_window_forward() {
        let t = TerminalId::new();
        assert_eq!(
            NotifyKey::Terminal(t).click_action(),
            ClickAction::OpenTerminal(t)
        );
        let p = ProjectId::new();
        for key in [NotifyKey::PasscodeMismatch(p), NotifyKey::PasscodePolicy(p)] {
            // The same click as it reaches a platform layer: identifier first.
            let parsed = NotifyKey::parse(&key.identifier()).unwrap();
            assert_eq!(parsed.click_action(), ClickAction::BringForward);
        }
    }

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
