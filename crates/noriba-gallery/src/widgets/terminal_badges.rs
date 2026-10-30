//! The status badges one terminal shows (sidebar row and preview card header).

use crate::widgets::status_badges::BadgeKind;

/// The kind of attention/waiting state reported by a terminal or process (OSC 7501).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitKind {
    Permission, // ✋
    Question,   // ❓
    Auth,       // 🔑
    Done,       // ✅
    Error,      // ❌
}

/// Which status badges a terminal shows, at the right edge of a
/// `TerminalListItem` and in a `PreviewCard` header. Since v0.4.23 they
/// are color emoji drawn right to left: 👻 (dead), 🔺 (failed), ✋ (waiting for input),
/// 🔊 (unread bell), ⏳ (running), ⚙️ (a plain process, in the ⏳ slot). OSC 7501 expands ✋ to ✋ / ❓ / 🔑 / ✅ / ❌.
/// While a terminal waits, ⏳, ⚙️ and 🔊 are hidden (spec §3.2).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TerminalBadges {
    pub running: bool,
    /// #144: a plain running process (⚙️), shown only when nothing else runs or waits.
    pub process: bool,
    pub attention: Option<WaitKind>,
    pub bell: bool,
    pub failed: bool,
    pub dead: bool,
    /// A viewer was opened in this (inactive) terminal and not yet seen.
    pub viewer_unseen: bool,
    /// v0.5.4: LAN messaging status badge (⚡ auto-enter or ⏸️ manual).
    pub messaging_badge: Option<BadgeKind>,
    /// #87: the OS icon of a remote terminal (`BadgeKind::Remote*`).
    pub remote: Option<BadgeKind>,
    /// #87: the remote terminal's connection is stale (🔌).
    pub stale: bool,
}

impl TerminalBadges {
    /// Whether this terminal has any waiting / attention state.
    pub fn has_attention(&self) -> bool {
        self.attention.is_some()
    }

    /// The badges to draw, right to left. An attention badge hides ⏳ and 🔊
    /// (spec §3.2: a waiting terminal gets no bell badge, even for a bell that rang
    /// before the wait began).
    pub fn stack(&self) -> Vec<BadgeKind> {
        let mut out = Vec::with_capacity(9);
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
        if self.failed {
            out.push(BadgeKind::Failed);
        }
        if let Some(kind) = self.attention {
            out.push(BadgeKind::for_wait(kind));
        }
        if self.bell && self.attention.is_none() {
            out.push(BadgeKind::Bell);
        }
        if self.running && self.attention.is_none() {
            out.push(BadgeKind::Running);
        }
        if self.process && self.attention.is_none() && !self.running {
            out.push(BadgeKind::Process);
        }
        if self.viewer_unseen {
            out.push(BadgeKind::ViewerOpened);
        }
        out
    }
}

/// Width the badge stack takes from the row's text area: 20px per visible
/// badge (16px slot + 4px gap).
pub fn elision_margin_for(b: TerminalBadges) -> u32 {
    const PER_BADGE: u32 = 20;
    b.stack().len() as u32 * PER_BADGE
}
