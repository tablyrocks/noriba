//! The status badges one terminal shows (sidebar row and preview card header).

use crate::widgets::status_badges::{BadgeKind, StatusDot};

/// The kind of attention/waiting state reported by a terminal or process (OSC 7501).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitKind {
    Permission, // ✋
    Question,   // ❓
    Auth,       // 🔑
    Done,       // ✅
    Error,      // ❌
}

/// What one terminal shows (sidebar row and preview card header, #158): one status dot (`status_dot`)
/// and, right to left, monochrome glyph marks (`stack`): remote OS, stale link, messaging, dead,
/// unread bell (hidden while waiting), unseen viewer.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TerminalBadges {
    pub running: bool,
    /// #177: an agent in standby / ready state.
    pub agent_idle: bool,
    /// #144: a plain running process, shown as the grey dot only when nothing else runs or waits.
    pub process: bool,
    pub attention: Option<WaitKind>,
    pub bell: bool,
    pub failed: bool,
    pub dead: bool,
    /// A viewer was opened in this (inactive) terminal and not yet seen.
    pub viewer_unseen: bool,
    /// v0.5.4: LAN messaging status mark (bolt for auto-enter, pause for manual);
    /// #438: the hourglass while deliveries are held for the person's input.
    pub messaging_badge: Option<BadgeKind>,
    /// #87: the OS mark of a remote terminal (`BadgeKind::Remote*`).
    pub remote: Option<BadgeKind>,
    /// #87: the remote terminal's connection is stale.
    pub stale: bool,
}

impl TerminalBadges {
    /// Whether this terminal has any waiting / attention state.
    pub fn has_attention(&self) -> bool {
        self.attention.is_some()
    }

    /// The one status dot, with the rail's priority: a wait, else a failure, else an agent at
    /// work, else an idle agent, else a plain process, else nothing (#177).
    pub fn status_dot(&self) -> Option<StatusDot> {
        if let Some(kind) = self.attention {
            return Some(StatusDot::for_wait(kind));
        }
        if self.failed {
            Some(StatusDot::Failed)
        } else if self.running {
            Some(StatusDot::Running)
        } else if self.agent_idle {
            Some(StatusDot::AgentIdle)
        } else if self.process {
            Some(StatusDot::Process)
        } else {
            None
        }
    }

    /// The glyph marks to draw, right to left. A waiting terminal gets no bell mark (spec §3.2:
    /// even for a bell that rang before the wait began).
    pub fn stack(&self) -> Vec<BadgeKind> {
        let mut out = Vec::with_capacity(6);
        if let Some(remote) = self.remote {
            out.push(remote);
        }
        if self.stale {
            out.push(BadgeKind::RemoteStale);
        }
        if let Some(msg_badge) = self.messaging_badge {
            out.push(msg_badge);
        }
        if self.dead {
            out.push(BadgeKind::Dead);
        }
        if self.bell && self.attention.is_none() {
            out.push(BadgeKind::Bell);
        }
        if self.viewer_unseen {
            out.push(BadgeKind::ViewerOpened);
        }
        out
    }
}

/// Width the mark stack takes from the row's text area: 20px per visible
/// mark (16px slot + 4px gap).
pub fn elision_margin_for(b: TerminalBadges) -> u32 {
    const PER_BADGE: u32 = 20;
    b.stack().len() as u32 * PER_BADGE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_dot_priority_follows_the_rail() {
        let b = TerminalBadges {
            failed: true,
            running: true,
            process: true,
            ..Default::default()
        };
        assert_eq!(b.status_dot(), Some(StatusDot::Failed));
        let w = TerminalBadges {
            attention: Some(WaitKind::Done),
            failed: true,
            ..Default::default()
        };
        assert_eq!(w.status_dot(), Some(StatusDot::Done));
        let r = TerminalBadges {
            running: true,
            process: true,
            ..Default::default()
        };
        assert_eq!(r.status_dot(), Some(StatusDot::Running));
        let p = TerminalBadges {
            process: true,
            ..Default::default()
        };
        assert_eq!(p.status_dot(), Some(StatusDot::Process));
        assert_eq!(TerminalBadges::default().status_dot(), None);
    }

    #[test]
    fn stack_holds_only_glyph_marks() {
        let b = TerminalBadges {
            attention: Some(WaitKind::Question),
            running: true,
            failed: true,
            bell: true,
            dead: true,
            viewer_unseen: true,
            messaging_badge: Some(BadgeKind::MsgAutoEnter),
            ..Default::default()
        };
        assert_eq!(
            b.stack(),
            vec![
                BadgeKind::MsgAutoEnter,
                BadgeKind::Dead,
                BadgeKind::ViewerOpened
            ]
        );
    }

    #[test]
    fn agent_idle_dot_ranks_between_running_and_process() {
        let mut b = TerminalBadges {
            agent_idle: true,
            ..Default::default()
        };
        assert_eq!(b.status_dot(), Some(StatusDot::AgentIdle));

        b.process = true;
        assert_eq!(b.status_dot(), Some(StatusDot::AgentIdle));

        b.running = true;
        assert_eq!(b.status_dot(), Some(StatusDot::Running));
    }

    #[test]
    fn running_spins_and_agent_idle_stays_still() {
        assert!(StatusDot::Running.spins());
        assert!(!StatusDot::Running.bounces());
        assert!(!StatusDot::AgentIdle.spins());
        assert!(!StatusDot::AgentIdle.bounces());
    }
}
