//! Per-session attention state (spec §2.5). One `AttentionTracker` lives
//! in each `Session`; `App::sync_attention_events` feeds it one
//! `Observation` per frame and mirrors `Entered` / `Exited` into
//! `AppState::attention`. Time is passed in, never read here.

use std::time::Instant;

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Attention {
    #[default]
    None,
    Waiting {
        /// When the wait began; the jump order and the header use it.
        since: Instant,
        source: AttentionSource,
    },
}

impl Attention {
    pub fn waiting_since(&self) -> Option<Instant> {
        match self {
            Attention::Waiting { since, .. } => Some(*since),
            Attention::None => None,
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
}

#[derive(Debug, Clone, Default)]
pub struct AttentionTracker {
    last_title: Option<String>,
    last_class: TitleClass,
    /// A title matched the table at least once, so a BEL means "the agent
    /// calls", not a plain shell's completion beep.
    agent_seen: bool,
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

    /// Apply one frame, in the order title -> notifications -> bells ->
    /// command finished; the finish is applied last so a killed agent
    /// (prompt retitle + OSC 133 D in one frame) never enters.
    pub fn observe(&mut self, obs: &Observation<'_>) -> Option<AttentionChange> {
        let was_waiting = self.state.is_waiting();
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
                    self.enter(AttentionSource::Title, obs.now);
                }
                TitleClass::Unknown => {
                    if previous == TitleClass::Working {
                        self.enter(AttentionSource::Title, obs.now);
                    }
                }
            }
        }
        if obs.notifications > 0 {
            self.enter(AttentionSource::Notification, obs.now);
        }
        if obs.bells > 0 && self.agent_seen {
            self.enter(AttentionSource::Bell, obs.now);
        }
        if obs.shell_command_finished {
            self.state = Attention::None;
            self.agent_seen = false;
            self.last_class = TitleClass::Unknown;
        }
        change(was_waiting, self.state.is_waiting())
    }

    /// The user sent input to this terminal. Ends a wait of any source
    /// unless the current title class is `TitleClass::Waiting`: an agent
    /// whose title still says it waits keeps the terminal waiting, while a
    /// title that has moved on (an agent that exited without OSC 133 D, a
    /// Codex `Working -> Unknown` wait) no longer holds it.
    pub fn user_input(&mut self) -> Option<AttentionChange> {
        if !self.state.is_waiting() || self.last_class == TitleClass::Waiting {
            return None;
        }
        self.state = Attention::None;
        Some(AttentionChange::Exited)
    }

    /// The user looked at this terminal (it became active, or noriba's
    /// window came back with it active): the wait has been noticed, so it
    /// ends whatever its source, even while the title still says it
    /// waits. The title is only re-read when it changes, so the same title
    /// does not bring it back; a new notification or BEL does.
    pub fn acknowledge(&mut self) -> Option<AttentionChange> {
        if !self.state.is_waiting() {
            return None;
        }
        self.state = Attention::None;
        Some(AttentionChange::Exited)
    }

    fn enter(&mut self, source: AttentionSource, now: Instant) {
        if !self.state.is_waiting() {
            self.state = Attention::Waiting { since: now, source };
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
                source: AttentionSource::Title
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
                source: AttentionSource::Notification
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
                source: AttentionSource::Bell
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
                source: AttentionSource::Notification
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
}
