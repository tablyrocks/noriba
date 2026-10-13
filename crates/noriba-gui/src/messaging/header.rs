//! What the main terminal header and the badges say about a joined terminal.

use noriba_gallery::widgets::{BadgeKind, StatusLabel, StatusTone};

use super::TerminalMessagingInfo;

impl TerminalMessagingInfo {
    /// The badge every surface (sidebar row, preview card, header) shows
    /// for a joined terminal: ⚡ when deliveries execute, ⏸️ when they only
    /// paste.
    pub fn badge_kind(&self) -> BadgeKind {
        if self.auto_enter {
            BadgeKind::MsgAutoEnter
        } else {
            BadgeKind::MsgManual
        }
    }
}

/// The header status label of a terminal. The session / attention label
/// (`main_terminal_status_label`: "✋ Waiting for input — 3m", the Running
/// timer, the residual exit line) comes first and keeps its tone, so a join
/// never hides what v0.5.2 shows for an agent terminal; the messaging role
/// follows after " · ", or stands alone while there is no session label.
pub fn header_status_label(
    session: Option<StatusLabel>,
    info: Option<&TerminalMessagingInfo>,
) -> Option<StatusLabel> {
    let role = info.map(|i| format!("{} {}", i.badge_kind().glyph(), i.role));
    match (session, role) {
        (Some(mut label), Some(role)) => {
            label.text.push_str(" · ");
            label.text.push_str(&role);
            Some(label)
        }
        (Some(label), None) => Some(label),
        (None, Some(role)) => Some(StatusLabel {
            text: role,
            tone: StatusTone::Running,
        }),
        (None, None) => None,
    }
}
