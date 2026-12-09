use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use noriba_messaging::handshake::{HandshakeError, HandshakeFailure, Stage};

use super::*;
use crate::app::frame_deadlines::DeadlineKind;
use crate::messaging::ProjectNet;
use crate::messaging::guard::{Clock, FakeClock, NOTICE_INTERVAL};
use crate::os_notify::{NotifyKey, OsNotifyAvailability, UnavailableReason};

const SRC: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 7);

fn guard() -> (ProjectGuard, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new());
    (ProjectGuard::new(clock.clone()), clock)
}

/// A bare connection that failed its confirmation tag: counted, and a notice is due at once.
fn bad_tag() -> Result<(), HandshakeFailure> {
    Err(HandshakeFailure {
        error: HandshakeError::BadTag,
        ticketed: false,
        stage: Stage::AfterMsg1,
        tags_verified: false,
    })
}

fn plan(
    pid: ProjectId,
    g: &ProjectGuard,
    name: Option<&str>,
    post: bool,
) -> (Vec<OsNotifyCommand>, Option<Instant>) {
    plan_notices(std::iter::once((pid, name, g)), post)
}

fn posted_key(cmd: &OsNotifyCommand) -> NotifyKey {
    match cmd {
        OsNotifyCommand::Post { key, .. } => *key,
        other => panic!("not a post: {other:?}"),
    }
}

#[test]
fn a_due_notice_is_posted_under_the_projects_mismatch_key() {
    let (g, _) = guard();
    let pid = ProjectId::new();
    assert!(g.on_responder_end(0, SRC, bad_tag()));
    let (cmds, next) = plan(pid, &g, Some("demo"), true);
    assert_eq!(cmds.len(), 1);
    assert_eq!(posted_key(&cmds[0]), NotifyKey::PasscodeMismatch(pid));
    assert_eq!(next, None, "nothing is held back");
    assert!(!g.has_notice(), "taken");
}

#[test]
fn a_notice_is_dropped_not_posted_later_while_os_notifications_are_off() {
    let (g, clock) = guard();
    let pid = ProjectId::new();
    assert!(g.on_responder_end(0, SRC, bad_tag()));
    let (cmds, _) = plan(pid, &g, Some("demo"), false);
    assert!(cmds.is_empty(), "nothing is posted while posting is off");
    assert!(!g.has_notice(), "the notice was taken and dropped");
    // The setting comes back on: the stale notice is gone, and the 30 minute interval still applies.
    let (cmds, next) = plan(pid, &g, Some("demo"), true);
    assert!(cmds.is_empty(), "no stale post later");
    assert_eq!(next, None);
    assert!(g.on_responder_end(0, SRC, bad_tag()));
    let (cmds, next) = plan(pid, &g, Some("demo"), true);
    assert!(cmds.is_empty(), "held back by the interval");
    assert_eq!(next, g.notice_ready_at());
    clock.advance(NOTICE_INTERVAL);
    let (cmds, _) = plan(pid, &g, Some("demo"), true);
    assert_eq!(cmds.len(), 1, "after the interval a new notice shows");
}

#[test]
fn a_held_back_notice_reports_the_moment_it_is_due_and_is_posted_then() {
    let (g, clock) = guard();
    let pid = ProjectId::new();
    assert!(g.on_responder_end(0, SRC, bad_tag()));
    let taken_at = clock.now();
    assert_eq!(plan(pid, &g, Some("demo"), true).0.len(), 1);
    clock.advance(Duration::from_secs(10));
    assert!(g.on_responder_end(0, SRC, bad_tag()), "due, but held");
    let (cmds, next) = plan(pid, &g, Some("demo"), true);
    assert!(cmds.is_empty());
    assert_eq!(next, Some(taken_at + NOTICE_INTERVAL));
    clock.advance(NOTICE_INTERVAL);
    let (cmds, next) = plan(pid, &g, Some("demo"), true);
    assert_eq!(cmds.len(), 1, "posted once due");
    assert_eq!(next, None);
}

#[test]
fn a_notice_of_a_project_that_is_gone_is_dropped() {
    let (g, _) = guard();
    assert!(g.on_responder_end(0, SRC, bad_tag()));
    let (cmds, _) = plan(ProjectId::new(), &g, None, true);
    assert!(cmds.is_empty());
    assert!(!g.has_notice());
}

#[test]
fn two_projects_notify_under_two_keys_and_the_earliest_deadline_wins() {
    let ((g1, c1), (g2, c2)) = (guard(), guard());
    let (p1, p2) = (ProjectId::new(), ProjectId::new());
    assert!(g1.on_responder_end(0, SRC, bad_tag()));
    let _ = plan(p1, &g1, Some("one"), true);
    c1.advance(Duration::from_secs(5));
    assert!(g1.on_responder_end(0, SRC, bad_tag()));
    assert!(g2.on_responder_end(0, SRC, bad_tag()));
    let _ = plan(p2, &g2, Some("two"), true);
    c2.advance(Duration::from_secs(60));
    assert!(g2.on_responder_end(0, SRC, bad_tag()));
    let (cmds, next) = plan_notices(
        [(p1, Some("one"), &g1), (p2, Some("two"), &g2)].into_iter(),
        true,
    );
    assert!(cmds.is_empty());
    assert_eq!(
        next,
        [g1.notice_ready_at(), g2.notice_ready_at()]
            .into_iter()
            .flatten()
            .min()
    );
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

/// A project of a test app whose messaging state runs on a fake clock.
fn app_with_fake_clock() -> (crate::app::App, ProjectId, Arc<FakeClock>) {
    let mut app = crate::app::App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    let clock = Arc::new(FakeClock::new());
    app.messaging_nets
        .insert(pid, ProjectNet::with_clock(clock.clone()));
    (app, pid, clock)
}

#[test]
fn phase_a_arms_a_deadline_at_the_moment_a_held_back_notice_is_due() {
    let (mut app, pid, clock) = app_with_fake_clock();
    let guard = app.messaging_nets[&pid].guard.clone();
    assert!(guard.on_responder_end(0, SRC, bad_tag()));
    app.sync_messaging_notices(Instant::now());
    assert!(!guard.has_notice(), "taken in Phase A");
    assert_eq!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::MessagingNotice),
        None,
        "nothing held back yet"
    );
    clock.advance(Duration::from_secs(10));
    assert!(guard.on_responder_end(0, SRC, bad_tag()));
    app.sync_messaging_notices(Instant::now());
    assert!(!guard.has_notice(), "held back by the 30 minutes");
    assert_eq!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::MessagingNotice),
        guard.notice_ready_at(),
        "the frame deadline is the moment the notice is due"
    );
}

#[test]
fn phase_a_drops_the_notice_while_notifications_are_off_and_disarms_with_no_project_state() {
    let (mut app, pid, _) = app_with_fake_clock();
    app.settings.notification.os_notifications = false;
    let guard = app.messaging_nets[&pid].guard.clone();
    assert!(guard.on_responder_end(0, SRC, bad_tag()));
    app.sync_messaging_notices(Instant::now());
    assert!(
        !guard.has_notice(),
        "taken and dropped, never kept for later"
    );
    app.messaging_nets.clear();
    app.sync_messaging_notices(Instant::now());
    assert_eq!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::MessagingNotice),
        None
    );
}
