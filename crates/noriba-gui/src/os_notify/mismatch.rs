//! The OS notification of failed authentications (#357, spec 5.7 "通知"): its two texts and the command that
//! posts it under the project's own key.
//!
//! Only the project name and the IP are shown, both through `text::sanitize`. The TXT `host` of a peer is chosen
//! by whoever sent the record, so it never reaches a notification: nothing here takes one.

use super::text::{sanitize, truncate_graphemes};
use super::{NotifyKey, OsNotifyCommand};
use crate::messaging::guard::MismatchNotice;
use crate::state::ids::ProjectId;

/// Title of both texts.
pub const MISMATCH_TITLE: &str = "noriba: messaging";
/// A project name longer than this is cut, so the rest of the text always fits `text::MAX_GRAPHEMES`.
const PROJECT_MAX_GRAPHEMES: usize = 40;

fn times(n: u32) -> String {
    if n == 1 {
        "1 time".to_owned()
    } else {
        format!("{n} times")
    }
}

/// `(title, body)` of `notice` for the project called `project`. The two kinds say different things: a
/// `Verified` notice had at least one failed tag check, an `Unverified` one only connections that never got
/// that far, which is a weaker statement.
pub fn mismatch_text(project: &str, notice: &MismatchNotice) -> (String, String) {
    let project = truncate_graphemes(&sanitize(project), PROJECT_MAX_GRAPHEMES);
    let body = match notice {
        MismatchNotice::Verified { ip, count } => format!(
            "{project}: connections failed authentication ({ip} and others, {}). \
             Another noriba with a different passcode, or tampering on the network, is possible",
            times(*count)
        ),
        MismatchNotice::Unverified { ip, count } => format!(
            "{project}: {} could not be verified to the end ({ip} and others). \
             Someone may be guessing the passcode",
            if *count == 1 {
                "1 connection".to_owned()
            } else {
                format!("{count} connections")
            }
        ),
    };
    (MISMATCH_TITLE.to_owned(), sanitize(&body))
}

/// The command that posts `notice` for the project `pid`: under `NotifyKey::PasscodeMismatch(pid)` (a new notice
/// replaces the last one of the project and a click only brings the window forward), grouped by the project like
/// the notifications of its terminals. The caller posts it on the UI thread, in Phase A, when `os_notifications`
/// is on and `OsNotifyAvailability` says the OS will show it.
pub fn mismatch_command(pid: ProjectId, project: &str, notice: &MismatchNotice) -> OsNotifyCommand {
    let (title, body) = mismatch_text(project, notice);
    OsNotifyCommand::Post {
        key: NotifyKey::PasscodeMismatch(pid),
        title,
        body,
        group: pid.into_uuid().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os_notify::text::MAX_GRAPHEMES;
    use std::net::Ipv4Addr;

    const IP: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 7);

    #[test]
    fn a_verified_notice_names_the_project_the_ip_and_the_count_and_does_not_claim_guessing() {
        let (title, body) = mismatch_text("demo", &MismatchNotice::Verified { ip: IP, count: 2 });
        assert_eq!(title, "noriba: messaging");
        assert_eq!(
            body,
            "demo: connections failed authentication (192.168.1.7 and others, 2 times). Another \
             noriba with a different passcode, or tampering on the network, is possible"
        );
        assert!(!body.contains("guess"));
    }

    #[test]
    fn an_unverified_notice_says_less_and_names_guessing() {
        let (_, body) = mismatch_text("demo", &MismatchNotice::Unverified { ip: IP, count: 3 });
        assert_eq!(
            body,
            "demo: 3 connections could not be verified to the end (192.168.1.7 and others). \
             Someone may be guessing the passcode"
        );
        assert!(!body.contains("tamper"));
    }

    #[test]
    fn the_two_kinds_read_differently_and_a_count_of_one_is_singular() {
        let v = mismatch_text("p", &MismatchNotice::Verified { ip: IP, count: 1 }).1;
        let u = mismatch_text("p", &MismatchNotice::Unverified { ip: IP, count: 1 }).1;
        assert_ne!(v, u);
        assert!(v.contains("others, 1 time)"), "{v}");
        assert!(u.contains(": 1 connection could"), "{u}");
    }

    #[test]
    fn the_project_name_is_sanitized_and_cut() {
        let hostile = format!("a\nb\u{0007}c\u{FFFE}{}", "x".repeat(500));
        for notice in [
            MismatchNotice::Verified { ip: IP, count: 9 },
            MismatchNotice::Unverified { ip: IP, count: 9 },
        ] {
            let (title, body) = mismatch_text(&hostile, &notice);
            for text in [&title, &body] {
                assert!(
                    !text.chars().any(|c| c.is_control() || c == '\u{FFFE}'),
                    "{text:?}"
                );
            }
            assert!(body.starts_with("a b c "), "{body}");
            assert!(body.contains('…'), "the long name is cut: {body}");
            assert!(
                body.chars().count() <= MAX_GRAPHEMES,
                "the IP and the advice still fit: {body}"
            );
            assert!(body.contains("192.168.1.7"), "{body}");
        }
    }

    #[test]
    fn no_text_can_carry_a_peers_txt_host() {
        // The texts are a function of the project name, the IP and the count only: a peer's TXT `host` has no
        // way in, so the exact text is the whole proof.
        let a = mismatch_text("demo", &MismatchNotice::Verified { ip: IP, count: 1 });
        let b = mismatch_text("demo", &MismatchNotice::Verified { ip: IP, count: 1 });
        assert_eq!(a, b);
        assert!(!a.1.contains("evil-host"));
    }

    #[test]
    fn the_command_posts_under_the_projects_mismatch_key_and_group() {
        let pid = ProjectId::new();
        let notice = MismatchNotice::Verified { ip: IP, count: 1 };
        let cmd = mismatch_command(pid, "demo", &notice);
        let (title, body) = mismatch_text("demo", &notice);
        assert_eq!(
            cmd,
            OsNotifyCommand::Post {
                key: NotifyKey::PasscodeMismatch(pid),
                title,
                body,
                group: pid.into_uuid().to_string(),
            }
        );
    }

    #[test]
    fn two_projects_post_under_two_keys() {
        let notice = MismatchNotice::Verified { ip: IP, count: 1 };
        let key = |pid| match mismatch_command(pid, "demo", &notice) {
            OsNotifyCommand::Post { key, .. } => key,
            other => panic!("{other:?}"),
        };
        assert_ne!(key(ProjectId::new()), key(ProjectId::new()));
    }
}
