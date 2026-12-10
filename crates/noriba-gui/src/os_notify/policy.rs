//! The OS notification of a project whose messaging is off because of its own settings (#357, spec 5.8): a
//! name that collides with another project's, or a stored passcode that fails the passcode policy. Posted under
//! `NotifyKey::PasscodePolicy(project)`, so a click only
//! brings the window forward and the notification of the project replaces its last one.
//!
//! Only the project name is shown, through `text::sanitize`.

use super::mismatch::MISMATCH_TITLE;
use super::text::{sanitize, truncate_graphemes};
use super::{NotifyKey, OsNotifyCommand};
use crate::state::ids::ProjectId;

/// A project name longer than this is cut, as in the mismatch notice.
const PROJECT_MAX_GRAPHEMES: usize = 32;

/// `(title, body)` of the notice that `project` runs no messaging because its name matches another project's.
pub fn name_collision_text(project: &str) -> (String, String) {
    let project = truncate_graphemes(&sanitize(project), PROJECT_MAX_GRAPHEMES);
    let body = format!(
        "{project}: messaging is off because another project has the same name once case and Unicode \
         forms are ignored. Rename one of them in the project settings"
    );
    (MISMATCH_TITLE.to_owned(), sanitize(&body))
}

/// The command that posts the notice for the project `pid`. The caller posts it on the UI thread, in Phase A,
/// when `os_notifications` is on and `OsNotifyAvailability` says the OS will show it.
pub fn name_collision_command(pid: ProjectId, project: &str) -> OsNotifyCommand {
    let (title, body) = name_collision_text(project);
    OsNotifyCommand::Post {
        key: NotifyKey::PasscodePolicy(pid),
        title,
        body,
        group: pid.into_uuid().to_string(),
    }
}

/// `(title, body)` of the notice that `project` runs no messaging because its stored passcode fails the policy.
/// The passcode itself is never shown.
pub fn stored_passcode_text(project: &str) -> (String, String) {
    let project = truncate_graphemes(&sanitize(project), PROJECT_MAX_GRAPHEMES);
    let body = format!(
        "{project}: messaging is off because the project passcode does not meet the requirements. \
         Change it in the project settings"
    );
    (MISMATCH_TITLE.to_owned(), sanitize(&body))
}

/// The command that posts the stored-passcode notice for the project `pid`, under the same policy key as the name
/// collision notice. The caller posts it on the UI thread, in Phase A, when `os_notifications` is on and
/// `OsNotifyAvailability` says the OS will show it.
pub fn stored_passcode_command(pid: ProjectId, project: &str) -> OsNotifyCommand {
    let (title, body) = stored_passcode_text(project);
    OsNotifyCommand::Post {
        key: NotifyKey::PasscodePolicy(pid),
        title,
        body,
        group: pid.into_uuid().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os_notify::text::MAX_GRAPHEMES;

    #[test]
    fn the_text_names_the_project_and_the_way_out() {
        let (title, body) = name_collision_text("Café");
        assert_eq!(title, "noriba: messaging");
        assert!(body.starts_with("Café: messaging is off"), "{body}");
        assert!(body.ends_with("Rename one of them in the project settings"));
    }

    #[test]
    fn a_hostile_or_long_name_is_sanitized_and_cut_to_fit() {
        let hostile = format!("a\nb\u{0007}c\u{FFFE}{}", "x".repeat(500));
        let (_, body) = name_collision_text(&hostile);
        assert!(!body.contains('\n') && !body.contains('\u{0007}'));
        assert!(
            body.chars().count() <= MAX_GRAPHEMES,
            "{}",
            body.chars().count()
        );
        // The name itself is cut to PROJECT_MAX_GRAPHEMES (32), well inside the 200 of the whole text, so the
        // whole-text bound above cannot catch a missing name cut.
        let shown = body.split(": messaging is off").next().unwrap();
        assert!(
            shown.chars().count() <= PROJECT_MAX_GRAPHEMES,
            "the project name is cut to {PROJECT_MAX_GRAPHEMES}: {shown:?}"
        );
        assert!(
            body.ends_with("Rename one of them in the project settings"),
            "the way out stays whole: {body}"
        );
    }

    #[test]
    fn a_long_stored_passcode_notice_name_is_cut_to_the_name_limit() {
        let (_, body) = stored_passcode_text(&"w".repeat(500));
        let shown = body.split(": messaging is off").next().unwrap();
        assert!(
            shown.chars().count() <= PROJECT_MAX_GRAPHEMES,
            "the project name is cut to {PROJECT_MAX_GRAPHEMES}: {shown:?}"
        );
    }

    #[test]
    fn the_stored_passcode_command_uses_the_projects_policy_key_and_group() {
        let pid = ProjectId::new();
        match stored_passcode_command(pid, "demo") {
            OsNotifyCommand::Post { key, group, .. } => {
                assert_eq!(key, NotifyKey::PasscodePolicy(pid));
                assert_eq!(group, pid.into_uuid().to_string());
            }
            other => panic!("not a post: {other:?}"),
        }
    }

    #[test]
    fn the_stored_passcode_text_names_the_project_and_the_way_out() {
        let (title, body) = stored_passcode_text("Café");
        assert_eq!(title, "noriba: messaging");
        assert!(body.starts_with("Café: messaging is off"), "{body}");
        assert!(
            body.ends_with("Change it in the project settings"),
            "{body}"
        );
        let hostile = format!("a\nb\u{0007}c{}", "x".repeat(500));
        let (_, body) = stored_passcode_text(&hostile);
        assert!(!body.contains('\n') && !body.contains('\u{0007}'));
        assert!(body.chars().count() <= MAX_GRAPHEMES);
        // A name of exactly the cut length and a very long one both keep the way out whole.
        for name in ["y".repeat(PROJECT_MAX_GRAPHEMES), "z".repeat(500)] {
            let (_, body) = stored_passcode_text(&name);
            assert!(
                body.ends_with("Change it in the project settings"),
                "{body}"
            );
            assert!(body.chars().count() <= MAX_GRAPHEMES, "{body}");
        }
    }

    #[test]
    fn the_command_uses_the_projects_policy_key_and_group() {
        let pid = ProjectId::new();
        match name_collision_command(pid, "demo") {
            OsNotifyCommand::Post { key, group, .. } => {
                assert_eq!(key, NotifyKey::PasscodePolicy(pid));
                assert_eq!(group, pid.into_uuid().to_string());
            }
            other => panic!("not a post: {other:?}"),
        }
    }
}
