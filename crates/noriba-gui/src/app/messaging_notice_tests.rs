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
    let taken1 = c1.now();
    let _ = plan(p1, &g1, Some("one"), true);
    c1.advance(Duration::from_secs(5));
    assert!(g1.on_responder_end(0, SRC, bad_tag()));
    assert!(g2.on_responder_end(0, SRC, bad_tag()));
    let _ = plan(p2, &g2, Some("two"), true);
    c2.advance(Duration::from_secs(60));
    assert!(g2.on_responder_end(0, SRC, bad_tag()));
    let due1 = taken1 + NOTICE_INTERVAL;
    assert_eq!(g1.notice_ready_at(), Some(due1));
    assert!(
        g2.notice_ready_at().unwrap() > due1,
        "the second was taken later"
    );
    // Both are held back: nothing is posted and the earlier moment is reported.
    let (cmds, next) = plan_notices(
        [(p1, Some("one"), &g1), (p2, Some("two"), &g2)].into_iter(),
        true,
    );
    assert!(cmds.is_empty());
    assert_eq!(next, Some(due1));
    // Past the interval both are due: one post under each project's key.
    c1.advance(NOTICE_INTERVAL);
    c2.advance(NOTICE_INTERVAL);
    let (cmds, next) = plan_notices(
        [(p1, Some("one"), &g1), (p2, Some("two"), &g2)].into_iter(),
        true,
    );
    let mut keys: Vec<_> = cmds.iter().map(posted_key).collect();
    keys.sort_by_key(|k| format!("{k:?}"));
    let mut want = vec![
        NotifyKey::PasscodeMismatch(p1),
        NotifyKey::PasscodeMismatch(p2),
    ];
    want.sort_by_key(|k| format!("{k:?}"));
    assert_eq!(keys, want);
    assert_eq!(next, None);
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

/// The post decision the App makes from the setting and the OS availability (not just the pure helper).
fn posted_by_phase_a(setting: bool, availability: OsNotifyAvailability) -> Vec<OsNotifyCommand> {
    let (mut app, pid, _) = app_with_fake_clock();
    app.settings.notification.os_notifications = setting;
    app.window().test_set_os_notify_availability(availability);
    let _ = app.window().test_os_notify_commands();
    assert!(
        app.messaging_nets[&pid]
            .guard
            .on_responder_end(0, SRC, bad_tag())
    );
    app.sync_messaging_notices(Instant::now());
    app.window().test_os_notify_commands()
}

#[test]
fn phase_a_posts_nothing_while_the_setting_is_off() {
    assert!(posted_by_phase_a(false, OsNotifyAvailability::Available).is_empty());
}

#[test]
fn phase_a_posts_one_mismatch_notice_when_the_setting_is_on_and_the_os_allows_it() {
    let (mut app, pid, _) = app_with_fake_clock();
    app.settings.notification.os_notifications = true;
    app.window()
        .test_set_os_notify_availability(OsNotifyAvailability::Available);
    let _ = app.window().test_os_notify_commands();
    assert!(
        app.messaging_nets[&pid]
            .guard
            .on_responder_end(0, SRC, bad_tag())
    );
    app.sync_messaging_notices(Instant::now());
    let cmds = app.window().test_os_notify_commands();
    assert_eq!(cmds.len(), 1, "{cmds:?}");
    assert_eq!(posted_key(&cmds[0]), NotifyKey::PasscodeMismatch(pid));
}

#[test]
fn phase_a_posts_nothing_when_the_os_refuses_notifications() {
    let cmds = posted_by_phase_a(
        true,
        OsNotifyAvailability::Unavailable(UnavailableReason::DeniedBySystem),
    );
    assert!(cmds.is_empty(), "{cmds:?}");
}

/// A minimized window gets no paint, so `wake_hidden_for_phase_a_deadlines` serves the notice deadline.
#[test]
fn a_due_notice_deadline_wakes_phase_a_on_a_hidden_window() {
    let (mut app, _, _) = app_with_fake_clock();
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).expect("clock");
    app.frame_deadlines
        .arm(DeadlineKind::MessagingNotice, past, now);
    assert!(app.wake_hidden_for_phase_a_deadlines(now));
    assert_eq!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::MessagingNotice),
        None,
        "the hidden wake-up took the deadline"
    );
}

#[test]
fn a_pending_notice_deadline_is_kept_on_a_hidden_window() {
    let (mut app, _, _) = app_with_fake_clock();
    let now = Instant::now();
    let later = now + Duration::from_secs(30);
    app.frame_deadlines
        .arm(DeadlineKind::MessagingNotice, later, now);
    assert!(!app.wake_hidden_for_phase_a_deadlines(now));
    assert_eq!(
        app.frame_deadlines
            .deadline_of(DeadlineKind::MessagingNotice),
        Some(later)
    );
}

/// A stale deadline of another kind fires the minimized wake-up first; the notice deadline not due yet must
/// still be asked for.
#[cfg(target_os = "windows")]
#[test]
fn a_pending_notice_deadline_is_asked_for_behind_a_stale_one_while_minimized() {
    let (mut app, _, _) = app_with_fake_clock();
    app.state_mut().window_state.minimized = true;
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).expect("clock");
    let later = now + Duration::from_secs(30);
    app.frame_deadlines
        .arm(DeadlineKind::PreviewRefresh, past, now);
    app.frame_deadlines
        .arm(DeadlineKind::MessagingNotice, later, now);
    crate::app::InputRouter::new().on_deadline(&mut app);
    assert_eq!(app.window().test_pending_frame_at(), Some(later));
}
