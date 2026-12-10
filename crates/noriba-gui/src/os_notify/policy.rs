//! The OS notification of a project whose messaging is off because of its own settings (#357, spec 5.8): today a
//! name that collides with another project's. Posted under `NotifyKey::PasscodePolicy(project)`, so a click only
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
