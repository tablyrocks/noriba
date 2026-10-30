//! Per-session attention state (spec §2.5). One `AttentionTracker` lives
//! in each `Session`; `App::sync_attention_events` feeds it one
//! `Observation` per frame and mirrors `Entered` / `Exited` into
//! `AppState::attention`. Time is passed in, never read here.

use std::time::Instant;

use noriba_gallery::widgets::WaitKind;
use noriba_terminal::ProgramStatusEvent;
use noriba_terminal::osc::{ProgramBlockedKind, ProgramState};

use super::classify::{TitleClass, classify_title};

/// What put a terminal into the waiting state. Every wait ends when the
/// title says the agent works again or the shell command finishes, and
/// input from the user ends a wait of any source unless the current title
/// still says the agent waits (`TitleClass::Waiting`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttentionSource {
    Title,
    Notification,
    Bell,
    Osc7501,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Attention {
    #[default]
    None,
    Waiting {
        /// When the wait began; the jump order and the header use it.
        since: Instant,
        source: AttentionSource,
        kind: WaitKind,
    },
}

impl Attention {
    pub fn waiting_since(&self) -> Option<Instant> {
        match self {
            Attention::Waiting { since, .. } => Some(*since),
            Attention::None => None,
        }
    }

    pub fn wait_kind(&self) -> Option<WaitKind> {
        match self {
            Attention::Waiting { kind, .. } => Some(*kind),
            Attention::None => None,
        }
    }

    /// The wait kind the main header words ("Question — 3s"): only an OSC
    /// 7501 wait reports one; a wait seen from a title, notification or bell
    /// reads "Waiting for input".
    pub fn header_wait_kind(&self) -> Option<WaitKind> {
        match self {
            Attention::Waiting {
                source: AttentionSource::Osc7501,
                kind,
                ..
            } => Some(*kind),
            _ => None,
        }
    }

    pub fn is_waiting(&self) -> bool {
        matches!(self, Attention::Waiting { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttentionChange {
    Entered,
    Exited,
}

/// What one frame saw for a session.
#[derive(Debug, Clone, Copy)]
pub struct Observation<'a> {
    /// The terminal's current OSC 0 / 2 title (`Terminal::title`).
    pub title: Option<&'a str>,
    /// Desktop notifications drained this frame.
    pub notifications: usize,
    /// BELs drained this frame.
    pub bells: u64,
    /// OSC 133 D arrived this frame (the agent returned to the shell).
    pub shell_command_finished: bool,
    pub now: Instant,
    /// OSC 7501 program status events drained this frame.
    pub program_status_events: &'a [ProgramStatusEvent],
}

#[derive(Debug, Clone, Default)]
pub struct AttentionTracker {
    last_title: Option<String>,
    last_class: TitleClass,
    /// A title matched the table at least once, so a BEL means "the agent
    /// calls", not a plain shell's completion beep.
    agent_seen: bool,
    /// Whether OSC 7501 is active on this session, making it the single source
    /// of truth for attention and bypassing legacy title classifications and BEL.
    osc7501_active: bool,
    state: Attention,
}

impl AttentionTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// A tracker that treats `title` as already seen (Reconnect: the old
    /// agent's title is still in the terminal and must not count again).
    pub fn with_seen_title(title: Option<&str>) -> Self {
        Self {
            last_title: title.map(str::to_owned),
            ..Self::default()
        }
    }

    pub fn state(&self) -> Attention {
        self.state
    }

    pub fn is_osc7501_active(&self) -> bool {
        self.osc7501_active
    }

    /// Apply one frame, in the order OSC 7501 -> title -> notifications -> bells ->
    /// command finished; the finish is applied last so a killed agent
    /// (prompt retitle + OSC 133 D in one frame) never enters.
    pub fn observe(&mut self, obs: &Observation<'_>) -> Option<AttentionChange> {
        let was_waiting = self.state.is_waiting();

        for event in obs.program_status_events {
            self.apply_program_status(event, obs.now);
        }

        if !self.osc7501_active {
            if let Some(title) = obs.title
                && self.last_title.as_deref() != Some(title)
            {
                let class = classify_title(title);
                let previous = self.last_class;
                self.last_title = Some(title.to_owned());
                self.last_class = class;
                match class {
                    TitleClass::Working => {
                        self.agent_seen = true;
                        self.state = Attention::None;
                    }
                    TitleClass::Waiting => {
                        self.agent_seen = true;
                        self.enter(AttentionSource::Title, WaitKind::Permission, obs.now);
                    }
                    TitleClass::Unknown => {
                        if previous == TitleClass::Working {
                            self.enter(AttentionSource::Title, WaitKind::Permission, obs.now);
                        }
                    }
                }
            }
            if obs.notifications > 0 {
                self.enter(AttentionSource::Notification, WaitKind::Permission, obs.now);
            }
            if obs.bells > 0 && self.agent_seen {
                self.enter(AttentionSource::Bell, WaitKind::Permission, obs.now);
            }
        } else if let Some(title) = obs.title {
            self.last_title = Some(title.to_owned());
        }

        if obs.shell_command_finished {
            self.state = Attention::None;
            self.agent_seen = false;
            self.last_class = TitleClass::Unknown;
            self.osc7501_active = false;
        }

        change(was_waiting, self.state.is_waiting())
    }

    /// Apply an OSC 7501 ProgramStatusEvent directly.
    pub fn observe_program_status(
        &mut self,
        event: &ProgramStatusEvent,
        now: Instant,
    ) -> Option<AttentionChange> {
        let was_waiting = self.state.is_waiting();
        self.apply_program_status(event, now);
        change(was_waiting, self.state.is_waiting())
    }

    /// The user sent input to this terminal. Ends a wait of any source
    /// unless the current title class is `TitleClass::Waiting` (and OSC 7501 is
    /// not active): an agent whose title still says it waits keeps the terminal
    /// waiting, while a title that has moved on (an agent that exited without
    /// OSC 133 D, a Codex `Working -> Unknown` wait) no longer holds it.
    pub fn user_input(&mut self) -> Option<AttentionChange> {
        if !self.state.is_waiting() {
            return None;
        }
        if !self.osc7501_active && self.last_class == TitleClass::Waiting {
            return None;
        }
        self.state = Attention::None;
        Some(AttentionChange::Exited)
    }

    /// The user looked at this terminal (it became active, or noriba's
    /// window came back with it active): for legacy title/notification/bell waits
    /// and for OSC 7501 Done (✅) / Error (❌) (D5), the wait has been noticed
    /// and is cleared to `None`.
    ///
    /// For OSC 7501 interactive waits (Permission ✋, Question ❓, Auth 🔑),
    /// looking at the terminal does NOT clear attention — it remains waiting
    /// until the user actually sends keyboard input (`user_input`).
    pub fn acknowledge(&mut self) -> Option<AttentionChange> {
        let Attention::Waiting { kind, source, .. } = self.state else {
            return None;
        };
        if self.osc7501_active || source == AttentionSource::Osc7501 {
            match kind {
                WaitKind::Permission | WaitKind::Question | WaitKind::Auth => return None,
                WaitKind::Done | WaitKind::Error => {}
            }
        }
        self.state = Attention::None;
        Some(AttentionChange::Exited)
    }

    fn enter(&mut self, source: AttentionSource, kind: WaitKind, now: Instant) {
        if !self.state.is_waiting() {
            self.state = Attention::Waiting {
                since: now,
                source,
                kind,
            };
        }
    }

    fn apply_program_status(&mut self, event: &ProgramStatusEvent, now: Instant) {
        match event.state {
            ProgramState::Working | ProgramState::Idle => {
                self.osc7501_active = true;
                self.state = Attention::None;
            }
            ProgramState::Clear => {
                self.osc7501_active = false;
                self.state = Attention::None;
            }
            ProgramState::Blocked => {
                self.osc7501_active = true;
                let kind = match event.kind {
                    Some(ProgramBlockedKind::Question) => WaitKind::Question,
                    Some(ProgramBlockedKind::Auth) => WaitKind::Auth,
                    Some(ProgramBlockedKind::Permission) | None => WaitKind::Permission,
                };
                let since = self.state.waiting_since().unwrap_or(now);
                self.state = Attention::Waiting {
                    since,
                    source: AttentionSource::Osc7501,
                    kind,
                };
            }
            ProgramState::Done => {
                self.osc7501_active = true;
                let since = self.state.waiting_since().unwrap_or(now);
                self.state = Attention::Waiting {
                    since,
                    source: AttentionSource::Osc7501,
                    kind: WaitKind::Done,
                };
            }
            ProgramState::Error => {
                self.osc7501_active = true;
                let since = self.state.waiting_since().unwrap_or(now);
                self.state = Attention::Waiting {
                    since,
                    source: AttentionSource::Osc7501,
                    kind: WaitKind::Error,
                };
            }
        }
    }
}

fn change(before: bool, after: bool) -> Option<AttentionChange> {
    match (before, after) {
        (false, true) => Some(AttentionChange::Entered),
        (true, false) => Some(AttentionChange::Exited),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn obs<'a>(now: Instant, title: Option<&'a str>) -> Observation<'a> {
        Observation {
            title,
            notifications: 0,
            bells: 0,
            shell_command_finished: false,
            now,
            program_status_events: &[],
        }
    }

    /// Unlike `user_input`, acknowledging ends a title wait too, and the
    /// unchanged title does not re-enter; a new notification does.
    #[test]
    fn acknowledging_ends_a_title_wait_until_a_new_cue() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        tr.observe(&obs(t0, Some("✳ Claude Code")));
        assert_eq!(tr.user_input(), None, "typing keeps a title wait");
        assert_eq!(tr.acknowledge(), Some(AttentionChange::Exited));
        assert_eq!(tr.acknowledge(), None, "nothing left to acknowledge");
        assert_eq!(tr.observe(&obs(t0, Some("✳ Claude Code"))), None);
        assert_eq!(tr.state(), Attention::None);
        let mut cue = obs(t0, Some("✳ Claude Code"));
        cue.notifications = 1;
        assert_eq!(tr.observe(&cue), Some(AttentionChange::Entered));
    }

    #[test]
    fn waiting_title_enters_and_working_title_exits() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        assert_eq!(
            tr.observe(&obs(t0, Some("✳ Claude Code"))),
            Some(AttentionChange::Entered)
        );
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Title,
                kind: WaitKind::Permission,
            }
        );
        assert_eq!(
            tr.observe(&obs(t0, Some("◐ Fix"))),
            Some(AttentionChange::Exited)
        );
        assert_eq!(tr.state(), Attention::None);
    }

    #[test]
    fn working_then_unknown_enters_for_codex() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        assert_eq!(tr.observe(&obs(t0, Some("⠋ thread | noriba"))), None);
        assert_eq!(
            tr.observe(&obs(t0, Some("thread | noriba"))),
            Some(AttentionChange::Entered)
        );
    }

    #[test]
    fn unknown_to_unknown_does_nothing() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        assert_eq!(tr.observe(&obs(t0, Some("pwsh"))), None);
        assert_eq!(tr.observe(&obs(t0, Some("noriba"))), None);
        assert_eq!(tr.state(), Attention::None);
    }

    #[test]
    fn an_unchanged_title_is_not_reclassified() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        tr.observe(&obs(t0, Some("⠋ thread")));
        tr.observe(&obs(t0, Some("thread"))); // entered
        tr.observe(&obs(t0, Some("◐ x"))); // exited, last title "◐ x"
        // Same title again: nothing changes.
        assert_eq!(tr.observe(&obs(t0, Some("◐ x"))), None);
    }

    #[test]
    fn a_notification_enters_without_an_agent_title() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        let o = Observation {
            notifications: 1,
            ..obs(t0, None)
        };
        assert_eq!(tr.observe(&o), Some(AttentionChange::Entered));
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Notification,
                kind: WaitKind::Permission,
            }
        );
    }

    #[test]
    fn a_bell_enters_only_after_an_agent_title() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        let bell = Observation {
            bells: 1,
            ..obs(t0, None)
        };
        assert_eq!(tr.observe(&bell), None, "plain shell BEL");
        tr.observe(&obs(t0, Some("◐ x"))); // agent seen, working
        assert_eq!(tr.observe(&bell), Some(AttentionChange::Entered));
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Bell,
                kind: WaitKind::Permission,
            }
        );
    }

    #[test]
    fn user_input_ends_a_title_wait_once_the_title_moved_on() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        tr.observe(&obs(t0, Some("✳ Claude Code")));
        // The agent exited without OSC 133 D; the shell retitled.
        assert_eq!(tr.observe(&obs(t0, Some("pwsh"))), None);
        assert!(tr.state().is_waiting());
        assert_eq!(tr.user_input(), Some(AttentionChange::Exited));
        assert_eq!(tr.state(), Attention::None);
    }

    #[test]
    fn user_input_ends_a_codex_working_to_unknown_wait() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        tr.observe(&obs(t0, Some("⠋ thread | noriba")));
        tr.observe(&obs(t0, Some("thread | noriba"))); // entered
        assert_eq!(tr.user_input(), Some(AttentionChange::Exited));
        assert_eq!(tr.state(), Attention::None);
    }

    #[test]
    fn user_input_keeps_a_notification_wait_while_the_title_says_waiting() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        tr.observe(&Observation {
            notifications: 1,
            ..obs(t0, None)
        });
        tr.observe(&obs(t0, Some("✳ Claude Code")));
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Notification,
                kind: WaitKind::Permission,
            }
        );
        assert_eq!(tr.user_input(), None);
        assert!(tr.state().is_waiting());
    }

    #[test]
    fn user_input_ends_a_notification_wait_but_not_a_waiting_title() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        tr.observe(&Observation {
            notifications: 1,
            ..obs(t0, None)
        });
        assert_eq!(tr.user_input(), Some(AttentionChange::Exited));
        assert_eq!(tr.user_input(), None);

        let mut tr = AttentionTracker::new();
        tr.observe(&obs(t0, Some("✳ Claude Code")));
        assert_eq!(tr.user_input(), None, "a title wait waits for the title");
        assert!(tr.state().is_waiting());
    }

    #[test]
    fn command_finished_exits_and_forgets_the_agent() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        tr.observe(&obs(t0, Some("✳ Claude Code")));
        let done = Observation {
            shell_command_finished: true,
            ..obs(t0, None)
        };
        assert_eq!(tr.observe(&done), Some(AttentionChange::Exited));
        let bell = Observation {
            bells: 1,
            ..obs(t0, None)
        };
        assert_eq!(tr.observe(&bell), None, "agent_seen was reset");
    }

    #[test]
    fn finish_in_the_same_observation_wins_over_a_title_entry() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        tr.observe(&obs(t0, Some("◐ working")));
        // Agent killed: the shell's prompt hook retitles and D arrives in the same frame.
        let o = Observation {
            shell_command_finished: true,
            ..obs(t0, Some("pwsh"))
        };
        assert_eq!(tr.observe(&o), None);
        assert_eq!(tr.state(), Attention::None);
    }

    #[test]
    fn since_is_kept_while_more_waiting_cues_arrive() {
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_secs(30);
        let mut tr = AttentionTracker::new();
        tr.observe(&obs(t0, Some("[ ! ] Action Required | a")));
        assert_eq!(
            tr.observe(&obs(t1, Some("[ . ] Action Required | a"))),
            None
        );
        assert_eq!(
            tr.observe(&Observation {
                notifications: 1,
                ..obs(t1, None)
            }),
            None
        );
        assert_eq!(tr.state().waiting_since(), Some(t0));
    }

    #[test]
    fn with_seen_title_does_not_reenter_from_a_stale_title() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::with_seen_title(Some("✳ Claude Code"));
        assert_eq!(tr.observe(&obs(t0, Some("✳ Claude Code"))), None);
        assert_eq!(tr.state(), Attention::None);
    }

    #[test]
    fn osc_7501_blocked_permission_sets_waiting_with_permission_kind() {
        use noriba_gallery::widgets::WaitKind;
        use noriba_terminal::osc::{ProgramBlockedKind, ProgramState, ProgramStatusEvent};

        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        let event = ProgramStatusEvent {
            state: ProgramState::Blocked,
            kind: Some(ProgramBlockedKind::Permission),
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        let change = tr.observe_program_status(&event, t0);
        assert_eq!(change, Some(AttentionChange::Entered));
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Permission,
            }
        );
    }

    #[test]
    fn active_osc7501_locks_out_legacy_title_and_bell() {
        use noriba_gallery::widgets::WaitKind;
        use noriba_terminal::osc::{ProgramBlockedKind, ProgramState, ProgramStatusEvent};

        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        let blocked = ProgramStatusEvent {
            state: ProgramState::Blocked,
            kind: Some(ProgramBlockedKind::Question),
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        tr.observe_program_status(&blocked, t0);
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Question,
            }
        );

        // Title changes (working title or legacy waiting title) must not change the state or kind.
        let o_working = obs(t0, Some("◐ Fix"));
        assert_eq!(tr.observe(&o_working), None);
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Question,
            }
        );

        // BEL must not enter or change state.
        let mut o_bell = obs(t0, None);
        o_bell.bells = 1;
        assert_eq!(tr.observe(&o_bell), None);
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Question,
            }
        );

        // Legacy waiting title must also not overwrite kind to Permission.
        let o_waiting = obs(t0, Some("✳ Claude Code"));
        assert_eq!(tr.observe(&o_waiting), None);
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Question,
            }
        );
    }

    #[test]
    fn osc_7501_done_sets_done_kind() {
        use noriba_gallery::widgets::WaitKind;
        use noriba_terminal::osc::{ProgramState, ProgramStatusEvent};

        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        let done = ProgramStatusEvent {
            state: ProgramState::Done,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        assert_eq!(
            tr.observe_program_status(&done, t0),
            Some(AttentionChange::Entered)
        );
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Done,
            }
        );
    }

    #[test]
    fn osc_7501_blocked_question_and_auth_set_corresponding_wait_kinds() {
        use noriba_terminal::osc::ProgramBlockedKind;

        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        let q = ProgramStatusEvent {
            state: ProgramState::Blocked,
            kind: Some(ProgramBlockedKind::Question),
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        assert_eq!(
            tr.observe_program_status(&q, t0),
            Some(AttentionChange::Entered)
        );
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Question,
            }
        );

        let auth = ProgramStatusEvent {
            state: ProgramState::Blocked,
            kind: Some(ProgramBlockedKind::Auth),
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        assert_eq!(tr.observe_program_status(&auth, t0), None);
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Auth,
            }
        );
    }

    #[test]
    fn osc_7501_error_sets_error_kind() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        let err = ProgramStatusEvent {
            state: ProgramState::Error,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        assert_eq!(
            tr.observe_program_status(&err, t0),
            Some(AttentionChange::Entered)
        );
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Error,
            }
        );
    }

    #[test]
    fn osc_7501_working_idle_clear_clears_attention() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        let blocked = ProgramStatusEvent {
            state: ProgramState::Blocked,
            kind: Some(ProgramBlockedKind::Permission),
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        tr.observe_program_status(&blocked, t0);
        assert!(tr.state().is_waiting());

        let working = ProgramStatusEvent {
            state: ProgramState::Working,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        assert_eq!(
            tr.observe_program_status(&working, t0),
            Some(AttentionChange::Exited)
        );
        assert_eq!(tr.state(), Attention::None);
        assert!(tr.is_osc7501_active());

        tr.observe_program_status(&blocked, t0);
        assert!(tr.state().is_waiting());
        let idle = ProgramStatusEvent {
            state: ProgramState::Idle,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        assert_eq!(
            tr.observe_program_status(&idle, t0),
            Some(AttentionChange::Exited)
        );
        assert_eq!(tr.state(), Attention::None);
        assert!(tr.is_osc7501_active());

        tr.observe_program_status(&blocked, t0);
        assert!(tr.state().is_waiting());
        let clear = ProgramStatusEvent {
            state: ProgramState::Clear,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        assert_eq!(
            tr.observe_program_status(&clear, t0),
            Some(AttentionChange::Exited)
        );
        assert_eq!(tr.state(), Attention::None);
        assert!(!tr.is_osc7501_active());
    }

    #[test]
    fn osc_7501_in_observation_frame_is_processed() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();
        let events = [ProgramStatusEvent {
            state: ProgramState::Blocked,
            kind: Some(ProgramBlockedKind::Permission),
            title: None,
            message: None,
            progress: None,
            id: None,
        }];
        let o = Observation {
            title: None,
            notifications: 0,
            bells: 0,
            shell_command_finished: false,
            now: t0,
            program_status_events: &events,
        };
        assert_eq!(tr.observe(&o), Some(AttentionChange::Entered));
        assert_eq!(
            tr.state(),
            Attention::Waiting {
                since: t0,
                source: AttentionSource::Osc7501,
                kind: WaitKind::Permission,
            }
        );
    }

    #[test]
    fn osc_7501_selective_acknowledgment() {
        let t0 = Instant::now();
        let mut tr = AttentionTracker::new();

        // 1. Permission: acknowledge() does NOT clear; user_input() clears.
        let perm = ProgramStatusEvent {
            state: ProgramState::Blocked,
            kind: Some(ProgramBlockedKind::Permission),
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        tr.observe_program_status(&perm, t0);
        assert_eq!(tr.acknowledge(), None);
        assert!(tr.state().is_waiting());
        assert_eq!(tr.user_input(), Some(AttentionChange::Exited));
        assert_eq!(tr.state(), Attention::None);

        // 2. Question: acknowledge() does NOT clear; user_input() clears.
        let quest = ProgramStatusEvent {
            state: ProgramState::Blocked,
            kind: Some(ProgramBlockedKind::Question),
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        tr.observe_program_status(&quest, t0);
        assert_eq!(tr.acknowledge(), None);
        assert!(tr.state().is_waiting());
        assert_eq!(tr.user_input(), Some(AttentionChange::Exited));
        assert_eq!(tr.state(), Attention::None);

        // 3. Auth: acknowledge() does NOT clear; user_input() clears.
        let auth = ProgramStatusEvent {
            state: ProgramState::Blocked,
            kind: Some(ProgramBlockedKind::Auth),
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        tr.observe_program_status(&auth, t0);
        assert_eq!(tr.acknowledge(), None);
        assert!(tr.state().is_waiting());
        assert_eq!(tr.user_input(), Some(AttentionChange::Exited));
        assert_eq!(tr.state(), Attention::None);

        // 4. Done: acknowledge() clears.
        let done = ProgramStatusEvent {
            state: ProgramState::Done,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        tr.observe_program_status(&done, t0);
        assert_eq!(tr.acknowledge(), Some(AttentionChange::Exited));
        assert_eq!(tr.state(), Attention::None);

        // 5. Error: acknowledge() clears.
        let err = ProgramStatusEvent {
            state: ProgramState::Error,
            kind: None,
            title: None,
            message: None,
            progress: None,
            id: None,
        };
        tr.observe_program_status(&err, t0);
        assert_eq!(tr.acknowledge(), Some(AttentionChange::Exited));
        assert_eq!(tr.state(), Attention::None);
    }
}
