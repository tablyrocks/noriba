//! v0.5.2: which OS notifications to show, replace and remove (spec §3).
//! Pure: fed `AppState::attention` after each frame's syncs, it diffs that
//! state against what it saw and posted, so every way a wait can end
//! (input, acknowledge, reap, Reconnect, close, delete) removes the
//! notification without a hook of its own.

use std::collections::HashMap;
use std::time::Instant;

use super::text::{body_for, completion_body, title_for};
use super::{
    CommandCompletion, Label, NotificationText, NotifyKey, OsNotifyAvailability, OsNotifyCommand,
};
use crate::attention::Attention;
use crate::state::ids::TerminalId;
use noriba_gallery::widgets::WaitKind;

/// #213: the notification slot of the startup crash report; no terminal
/// ever has the nil id, so it cannot collide with a terminal's slot.
pub const CRASH_REPORT_TID: TerminalId = TerminalId::from_uuid(uuid::Uuid::nil());
/// The notification slot of "Couldn't clear browser data" (no terminal).
pub const BROWSER_DATA_TID: TerminalId = TerminalId::from_uuid(uuid::Uuid::from_u128(1));
/// #332: the notification slot of "Couldn't move project passcodes" (no terminal).
pub const PASSCODE_STORE_TID: TerminalId = TerminalId::from_uuid(uuid::Uuid::from_u128(2));

/// One frame's view of the world (spec §2.1).
pub struct FrameInput<'a> {
    /// `AppState::attention` after this frame's syncs.
    pub waiting: &'a HashMap<TerminalId, Attention>,
    /// Notification texts drained this frame (several per terminal allowed;
    /// the last one wins).
    pub texts: &'a [(TerminalId, NotificationText)],
    /// #213: long commands that finished this frame in a terminal the user
    /// is not looking at (the App already applied the threshold / context).
    pub completions: &'a [(TerminalId, CommandCompletion)],
    /// #213: terminals that started a new command this frame; their old
    /// completion notification is stale.
    pub started: &'a [TerminalId],
    /// #213: a crash report from a previous session is waiting to be announced.
    pub startup_crash: bool,
    /// The main window is the active (foreground) window.
    pub window_active: bool,
    /// The terminal shown in the main pane.
    pub active_terminal: Option<TerminalId>,
    /// The `os_notifications` setting.
    pub enabled: bool,
    /// The `os_notifications_hide_body` setting.
    pub hide_body: bool,
    /// What the OS currently allows.
    pub availability: OsNotifyAvailability,
    /// Project / terminal names of a terminal; `None` when it is gone.
    pub label: &'a dyn Fn(TerminalId) -> Option<Label>,
}

#[derive(Debug, Default)]
pub struct OsNotifyPlanner {
    /// Waits seen last frame: terminal -> when the wait began and its kind;
    /// a change of either is a new wait.
    seen: HashMap<TerminalId, (Instant, Option<WaitKind>)>,
    /// Notifications on screen: terminal -> the body last posted.
    posted: HashMap<TerminalId, String>,
    /// #213: command-completion notifications on screen. Kept apart from
    /// `posted` because no wait backs them: they stay until the terminal is
    /// looked at.
    completed: HashMap<TerminalId, String>,
    /// #213: the startup crash notification was posted (once per launch).
    crash_posted: bool,
}

impl OsNotifyPlanner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_posted(&self, tid: TerminalId) -> bool {
        (tid == CRASH_REPORT_TID && self.crash_posted)
            || self.posted.contains_key(&tid)
            || self.completed.contains_key(&tid)
    }

    pub fn on_frame(&mut self, input: &FrameInput<'_>) -> Vec<OsNotifyCommand> {
        let mut out = Vec::new();

        // #213: looking at the terminal answers its completion notification.
        let mut seen_done: Vec<TerminalId> = self
            .completed
            .keys()
            .filter(|t| {
                (input.window_active && input.active_terminal == Some(**t))
                    || input.started.contains(t)
                    || (input.label)(**t).is_none()
            })
            .copied()
            .collect();
        seen_done.sort();
        for tid in seen_done {
            self.completed.remove(&tid);
            out.push(OsNotifyCommand::Remove { tid });
        }

        let mut ended: Vec<TerminalId> = self
            .posted
            .keys()
            .filter(|t| !input.waiting.contains_key(t))
            .copied()
            .collect();
        ended.sort();
        for tid in ended {
            self.posted.remove(&tid);
            out.push(OsNotifyCommand::Remove { tid });
        }

        let now_seen: HashMap<TerminalId, (Instant, Option<WaitKind>)> = input
            .waiting
            .iter()
            .filter_map(|(t, a)| a.waiting_since().map(|s| (*t, (s, a.wait_kind()))))
            .collect();
        let mut new_waits: Vec<(Instant, TerminalId)> = now_seen
            .iter()
            .filter(|(t, s)| self.seen.get(t) != Some(s))
            .map(|(t, (since, _))| (*since, *t))
            .collect();
        new_waits.sort();
        self.seen = now_seen;

        let can_post =
            input.enabled && !matches!(input.availability, OsNotifyAvailability::Unavailable(_));
        let eligible = |tid: TerminalId| {
            can_post && (!input.window_active || input.active_terminal != Some(tid))
        };
        let last_text = |tid: TerminalId| {
            input
                .texts
                .iter()
                .rev()
                .find(|(t, _)| *t == tid)
                .map(|(_, x)| x)
        };

        for (_, tid) in &new_waits {
            let tid = *tid;
            if !eligible(tid) {
                continue;
            }
            let kind = input.waiting.get(&tid).and_then(Attention::wait_kind);
            let body = body_for(last_text(tid), kind, input.hide_body);
            self.post(&mut out, input, tid, body);
        }

        let mut updated: Vec<TerminalId> = input
            .texts
            .iter()
            .map(|(t, _)| *t)
            .filter(|t| input.waiting.contains_key(t))
            .filter(|t| !new_waits.iter().any(|(_, n)| n == t))
            .collect();
        updated.sort();
        updated.dedup();
        for tid in updated {
            if !eligible(tid) {
                continue;
            }
            let kind = input.waiting.get(&tid).and_then(Attention::wait_kind);
            let body = body_for(last_text(tid), kind, input.hide_body);
            if self.posted.get(&tid) == Some(&body) {
                continue;
            }
            self.post(&mut out, input, tid, body);
        }

        if can_post {
            for (tid, done) in input.completions {
                let body = completion_body(done, input.hide_body);
                if !Self::push_post(&mut out, input, *tid, body.clone()) {
                    continue;
                }
                // The OS replaces by terminal: this one now owns the slot.
                self.posted.remove(tid);
                self.completed.insert(*tid, body);
            }
        }
        if input.startup_crash && can_post && !self.crash_posted {
            self.crash_posted = true;
            out.push(OsNotifyCommand::Post {
                key: NotifyKey::Terminal(CRASH_REPORT_TID),
                title: "noriba: Crash report detected".to_string(),
                body: "A crash report from a previous session was saved.".to_string(),
                group: "crash_report".to_string(),
            });
        }
        out
    }

    fn post(
        &mut self,
        out: &mut Vec<OsNotifyCommand>,
        input: &FrameInput<'_>,
        tid: TerminalId,
        body: String,
    ) {
        if !Self::push_post(out, input, tid, body.clone()) {
            return;
        }
        self.completed.remove(&tid);
        self.posted.insert(tid, body);
    }

    /// Queue a `Post` titled by the terminal's label; `false` when the
    /// terminal is gone.
    fn push_post(
        out: &mut Vec<OsNotifyCommand>,
        input: &FrameInput<'_>,
        tid: TerminalId,
        body: String,
    ) -> bool {
        let Some(label) = (input.label)(tid) else {
            return false;
        };
        out.push(OsNotifyCommand::Post {
            key: NotifyKey::Terminal(tid),
            title: title_for(&label.project, &label.terminal),
            body,
            group: label.group,
        });
        true
    }

    /// The setting was turned off: remove everything this instance shows.
    pub fn disable(&mut self) -> Option<OsNotifyCommand> {
        if self.posted.is_empty() && self.completed.is_empty() && !self.crash_posted {
            return None;
        }
        self.crash_posted = false;
        self.posted.clear();
        self.completed.clear();
        Some(OsNotifyCommand::RemoveAll)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::attention::{Attention, AttentionSource};
    use crate::os_notify::{
        Label, NotificationText, OsNotifyAvailability, OsNotifyCommand as C, UnavailableReason,
    };
    use crate::state::ids::TerminalId;
    use noriba_gallery::widgets::WaitKind;

    struct World {
        waiting: HashMap<TerminalId, Attention>,
        texts: Vec<(TerminalId, NotificationText)>,
        completions: Vec<(TerminalId, CommandCompletion)>,
        started: Vec<TerminalId>,
        startup_crash: bool,
        window_active: bool,
        active: Option<TerminalId>,
        enabled: bool,
        hide_body: bool,
        availability: OsNotifyAvailability,
    }

    impl World {
        fn new() -> Self {
            Self {
                waiting: HashMap::new(),
                texts: Vec::new(),
                completions: Vec::new(),
                started: Vec::new(),
                startup_crash: false,
                window_active: false,
                active: None,
                enabled: true,
                hide_body: false,
                availability: OsNotifyAvailability::Available,
            }
        }
        fn wait(&mut self, tid: TerminalId, since: Instant) {
            self.waiting.insert(
                tid,
                Attention::Waiting {
                    since,
                    source: AttentionSource::Title,
                    kind: noriba_gallery::widgets::WaitKind::Permission,
                },
            );
        }
        fn wait_kind(&mut self, tid: TerminalId, since: Instant, kind: WaitKind) {
            self.waiting.insert(
                tid,
                Attention::Waiting {
                    since,
                    source: AttentionSource::Osc7501,
                    kind,
                },
            );
        }
        fn text(&mut self, tid: TerminalId, body: &str) {
            self.texts.push((
                tid,
                NotificationText {
                    title: None,
                    body: Some(body.into()),
                },
            ));
        }
        fn frame(&mut self, p: &mut OsNotifyPlanner) -> Vec<C> {
            let label = |_t: TerminalId| {
                Some(Label {
                    project: "demo".into(),
                    terminal: "claude".into(),
                    group: "g".into(),
                })
            };
            let input = FrameInput {
                waiting: &self.waiting,
                texts: &self.texts,
                completions: &self.completions,
                started: &self.started,
                startup_crash: self.startup_crash,
                window_active: self.window_active,
                active_terminal: self.active,
                enabled: self.enabled,
                hide_body: self.hide_body,
                availability: self.availability,
                label: &label,
            };
            let out = p.on_frame(&input);
            self.texts.clear();
            self.completions.clear();
            self.started.clear();
            out
        }
    }

    fn post(tid: TerminalId, body: &str) -> C {
        C::Post {
            key: NotifyKey::Terminal(tid),
            title: "demo / claude".into(),
            body: body.into(),
            group: "g".into(),
        }
    }

    #[test]
    fn a_new_wait_in_the_background_posts_the_fallback() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.wait(t, Instant::now());
        assert_eq!(w.frame(&mut p), vec![post(t, "Waiting for input")]);
        assert!(w.frame(&mut p).is_empty(), "nothing new, nothing posted");
    }

    #[test]
    fn a_new_wait_with_a_text_in_the_same_frame_posts_once_with_the_body() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.wait(t, Instant::now());
        w.text(t, "Claude needs your permission to use Bash");
        assert_eq!(
            w.frame(&mut p),
            vec![post(t, "Claude needs your permission to use Bash")]
        );
    }

    #[test]
    fn an_inactive_terminal_posts_even_when_the_window_is_active() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.window_active = true;
        w.active = Some(TerminalId::new());
        w.wait(t, Instant::now());
        assert_eq!(w.frame(&mut p).len(), 1);
    }

    #[test]
    fn the_active_terminal_in_a_focused_window_does_not_post() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.window_active = true;
        w.active = Some(t);
        w.wait(t, Instant::now());
        assert!(w.frame(&mut p).is_empty());
        // Switching away later does not post afterwards (event-time rule).
        w.window_active = false;
        assert!(w.frame(&mut p).is_empty());
    }

    #[test]
    fn a_later_body_replaces_and_the_same_body_does_not() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.wait(t, Instant::now());
        w.frame(&mut p);
        w.text(t, "Claude needs your permission to use Bash");
        assert_eq!(
            w.frame(&mut p),
            vec![post(t, "Claude needs your permission to use Bash")]
        );
        w.text(t, "Claude needs your permission to use Bash");
        assert!(w.frame(&mut p).is_empty());
    }

    #[test]
    fn a_later_body_posts_when_the_first_was_not_posted_but_now_qualifies() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.window_active = true;
        w.active = Some(t);
        w.wait(t, Instant::now());
        assert!(w.frame(&mut p).is_empty());
        w.window_active = false;
        w.text(t, "now in the background");
        assert_eq!(w.frame(&mut p), vec![post(t, "now in the background")]);
    }

    #[test]
    fn a_wait_leaving_attention_removes_only_posted_ones() {
        let (mut w, mut p) = (World::new(), OsNotifyPlanner::new());
        let (posted, front) = (TerminalId::new(), TerminalId::new());
        w.window_active = true;
        w.active = Some(front);
        w.wait(posted, Instant::now());
        w.wait(front, Instant::now());
        assert_eq!(w.frame(&mut p).len(), 1);
        w.waiting.clear();
        assert_eq!(w.frame(&mut p), vec![C::Remove { tid: posted }]);
        assert!(!p.is_posted(posted));
    }

    #[test]
    fn a_re_entered_wait_with_a_new_since_posts_again() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        let t0 = Instant::now();
        w.wait(t, t0);
        w.frame(&mut p);
        w.wait(t, t0 + Duration::from_secs(5));
        assert_eq!(w.frame(&mut p), vec![post(t, "Waiting for input")]);
    }

    #[test]
    fn disabled_or_unavailable_posts_nothing_but_not_determined_posts() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.enabled = false;
        w.wait(t, Instant::now());
        assert!(w.frame(&mut p).is_empty());
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.availability = OsNotifyAvailability::Unavailable(UnavailableReason::DeniedBySystem);
        w.wait(t, Instant::now());
        assert!(w.frame(&mut p).is_empty());
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.availability = OsNotifyAvailability::NotDetermined;
        w.wait(t, Instant::now());
        assert_eq!(w.frame(&mut p).len(), 1);
    }

    #[test]
    fn hide_body_posts_the_fallback_and_ignores_later_texts() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.hide_body = true;
        w.wait(t, Instant::now());
        w.text(t, "secret");
        assert_eq!(w.frame(&mut p), vec![post(t, "Waiting for input")]);
        w.text(t, "another secret");
        assert!(w.frame(&mut p).is_empty());
    }

    #[test]
    fn a_kind_change_in_the_same_wait_posts_again_with_the_kinds_fallback() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        let since = Instant::now();
        w.wait_kind(t, since, WaitKind::Permission);
        assert_eq!(w.frame(&mut p), vec![post(t, "Waiting for input")]);
        w.wait_kind(t, since, WaitKind::Done);
        assert_eq!(w.frame(&mut p), vec![post(t, "Turn complete")]);
        assert!(
            w.frame(&mut p).is_empty(),
            "same since, kind and body: nothing"
        );
    }

    #[test]
    fn a_kind_change_with_a_text_in_the_same_frame_posts_the_text() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        let since = Instant::now();
        w.wait_kind(t, since, WaitKind::Permission);
        assert_eq!(w.frame(&mut p), vec![post(t, "Waiting for input")]);
        w.wait_kind(t, since, WaitKind::Done);
        w.text(t, "Edited main.rs");
        assert_eq!(w.frame(&mut p), vec![post(t, "Edited main.rs")]);
    }

    #[test]
    fn hide_body_posts_the_kinds_fallback_never_the_text() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.hide_body = true;
        let since = Instant::now();
        w.wait_kind(t, since, WaitKind::Question);
        w.text(t, "secret");
        assert_eq!(w.frame(&mut p), vec![post(t, "Question")]);
        w.wait_kind(t, since, WaitKind::Error);
        w.text(t, "secret2");
        assert_eq!(w.frame(&mut p), vec![post(t, "Error")]);
    }

    #[test]
    fn disable_removes_all_once() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        assert_eq!(p.disable(), None);
        w.wait(t, Instant::now());
        w.frame(&mut p);
        assert_eq!(p.disable(), Some(C::RemoveAll));
        assert_eq!(p.disable(), None);
    }

    #[test]
    fn a_terminal_without_a_label_is_skipped() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.wait(t, Instant::now());
        let input = FrameInput {
            waiting: &w.waiting,
            texts: &[],
            completions: &[],
            started: &[],
            startup_crash: false,
            window_active: false,
            active_terminal: None,
            enabled: true,
            hide_body: false,
            availability: OsNotifyAvailability::Available,
            label: &|_| None,
        };
        assert!(p.on_frame(&input).is_empty());
    }

    #[test]
    fn startup_crash_posts_once_and_is_reported_as_posted() {
        let (mut w, mut p) = (World::new(), OsNotifyPlanner::new());
        w.startup_crash = true;
        let out = w.frame(&mut p);
        assert_eq!(
            out,
            vec![C::Post {
                key: NotifyKey::Terminal(CRASH_REPORT_TID),
                title: "noriba: Crash report detected".into(),
                body: "A crash report from a previous session was saved.".into(),
                group: "crash_report".into(),
            }]
        );
        assert!(p.is_posted(CRASH_REPORT_TID));
        assert!(w.frame(&mut p).is_empty());
    }

    #[test]
    fn startup_crash_posts_while_the_window_is_active() {
        let (mut w, mut p) = (World::new(), OsNotifyPlanner::new());
        w.startup_crash = true;
        w.window_active = true;
        let out = w.frame(&mut p);
        assert_eq!(out.len(), 1);
        assert!(matches!(
            &out[0],
            C::Post { key, .. } if *key == NotifyKey::Terminal(CRASH_REPORT_TID)
        ));
    }

    #[test]
    fn disable_removes_a_posted_startup_crash() {
        let (mut w, mut p) = (World::new(), OsNotifyPlanner::new());
        w.startup_crash = true;
        assert_eq!(w.frame(&mut p).len(), 1);
        assert!(p.is_posted(CRASH_REPORT_TID));
        assert_eq!(p.disable(), Some(C::RemoveAll));
        assert!(!p.is_posted(CRASH_REPORT_TID));
    }

    #[test]
    fn startup_crash_waits_while_notifications_cannot_be_posted() {
        let (mut w, mut p) = (World::new(), OsNotifyPlanner::new());
        w.startup_crash = true;
        w.enabled = false;
        assert!(w.frame(&mut p).is_empty());
        assert!(!p.is_posted(CRASH_REPORT_TID));
        w.enabled = true;
        assert_eq!(w.frame(&mut p).len(), 1);
    }

    fn done(tid: TerminalId) -> (TerminalId, CommandCompletion) {
        (
            tid,
            CommandCompletion {
                command: Some("make".into()),
                exit_code: Some(0),
                duration_secs: 12,
            },
        )
    }

    impl World {
        fn complete(&mut self, tid: TerminalId) {
            self.completions.push(done(tid));
        }
    }

    #[test]
    fn test_command_completion_posts_os_notification() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.complete(t);
        assert_eq!(w.frame(&mut p), vec![post(t, "make finished (0) in 12s")]);
        assert!(p.is_posted(t));
        // Nothing new next frame: the notification stays without a repost.
        assert!(w.frame(&mut p).is_empty());
    }

    #[test]
    fn a_completion_notification_is_removed_once_the_terminal_is_looked_at() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.complete(t);
        w.frame(&mut p);
        w.window_active = true;
        w.active = Some(t);
        assert_eq!(w.frame(&mut p), vec![C::Remove { tid: t }]);
        assert!(w.frame(&mut p).is_empty());
    }

    #[test]
    fn a_completion_respects_hide_body_and_disabled() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.hide_body = true;
        w.complete(t);
        assert_eq!(w.frame(&mut p), vec![post(t, "Command finished")]);
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.enabled = false;
        w.complete(t);
        assert!(w.frame(&mut p).is_empty());
    }

    #[test]
    fn a_new_command_start_removes_the_stale_completion() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.complete(t);
        w.frame(&mut p);
        w.started.push(t);
        assert_eq!(w.frame(&mut p), vec![C::Remove { tid: t }]);
        assert!(!p.is_posted(t));
        // A start for a terminal without a completion does nothing.
        w.started.push(TerminalId::new());
        assert!(w.frame(&mut p).is_empty());
    }

    #[test]
    fn start_and_finish_in_one_frame_leaves_only_the_new_post() {
        let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
        w.complete(t);
        w.frame(&mut p);
        w.complete(t);
        w.started.push(t);
        assert_eq!(
            w.frame(&mut p),
            vec![C::Remove { tid: t }, post(t, "make finished (0) in 12s")]
        );
        assert!(p.is_posted(t));
    }

    #[test]
    fn new_waits_post_oldest_first() {
        let (mut w, mut p) = (World::new(), OsNotifyPlanner::new());
        let (a, b) = (TerminalId::new(), TerminalId::new());
        let t0 = Instant::now();
        w.wait(b, t0 + Duration::from_secs(1));
        w.wait(a, t0);
        let tids: Vec<_> = w
            .frame(&mut p)
            .into_iter()
            .map(|c| match c {
                C::Post {
                    key: NotifyKey::Terminal(tid),
                    ..
                } => tid,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(tids, vec![a, b]);
    }
}
