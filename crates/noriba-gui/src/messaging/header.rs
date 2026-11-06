//! What the main terminal header and the badges say about a joined terminal.

use std::time::Instant;

use noriba_gallery::widgets::{BadgeKind, LabelPart, StatusLabel, StatusTone};
use noriba_messaging::mirror::WireStatus;

use super::TerminalMessagingInfo;
use crate::state::remote::{LinkState, RemoteTerminal, badge_for_os};
use crate::state::session_status::{SessionStatus, main_terminal_status_label};

impl TerminalMessagingInfo {
    /// The badge every surface (sidebar row, preview card, header) shows
    /// for a joined terminal: the bolt when deliveries execute, the pause
    /// when they only paste.
    pub fn badge_kind(&self) -> BadgeKind {
        if self.auto_enter {
            BadgeKind::MsgAutoEnter
        } else {
            BadgeKind::MsgManual
        }
    }
}

/// The header status label of a terminal. The session / attention label
/// (`main_terminal_status_label`: "Waiting for input — 3m", the Running
/// timer, the residual exit line) comes first and keeps its tone, so a join
/// never hides what v0.5.2 shows for an agent terminal; the messaging role
/// follows after " · ", or stands alone while there is no session label.
pub fn header_status_label(
    session: Option<StatusLabel>,
    info: Option<&TerminalMessagingInfo>,
) -> Option<StatusLabel> {
    let role = info.map(|i| {
        [
            LabelPart::Mark(i.badge_kind()),
            LabelPart::Text(i.role.clone()),
        ]
    });
    match (session, role) {
        (Some(mut label), Some(role)) => {
            label.parts.push(LabelPart::Text(" · ".to_string()));
            label.parts.extend(role);
            Some(label)
        }
        (Some(label), None) => Some(label),
        (None, Some(role)) => Some(StatusLabel::new(role.to_vec(), StatusTone::Running)),
        (None, None) => None,
    }
}

/// The header status label of a remote terminal (#87): host, name, the
/// read-only mark (only for a peer too old to take replies) and how old the last update is. A wait leads, in the same
/// words a local one uses; a stale link turns the tone to `Failed`.
pub fn remote_status_label(
    remote: &RemoteTerminal,
    accepts_input: bool,
    now: Instant,
) -> StatusLabel {
    let secs = now.saturating_duration_since(remote.last_frame).as_secs();
    let read_only = if accepts_input { "" } else { " · read-only" };
    let host = LabelPart::Text(format!(
        "{} · {}{read_only} · updated {secs}s ago",
        remote.host, remote.name
    ));
    let wait = main_terminal_status_label(
        &SessionStatus::Idle,
        None,
        remote.waiting_since,
        remote.wait_kind,
        remote.status == WireStatus::AgentIdle,
        now,
    );
    let mut tone = StatusTone::Running;
    let mut parts = Vec::new();
    if let Some(wait) = wait {
        parts.extend(wait.parts);
        parts.push(LabelPart::Text(" · ".to_string()));
        tone = wait.tone;
    }
    parts.push(LabelPart::Mark(badge_for_os(remote.os)));
    parts.push(host);
    if remote.link == LinkState::Stale {
        tone = StatusTone::Failed;
    }
    StatusLabel::new(parts, tone)
}

#[cfg(test)]
mod remote_tests {
    use std::time::{Duration, Instant};

    use noriba_gallery::widgets::{BadgeKind, LabelPart, StatusDot, StatusTone, WaitKind};
    use noriba_messaging::mirror::{HostOs, WireCursor, WireStatus};

    use super::remote_status_label;
    use crate::messaging::mirror_watch::PeerKey;
    use crate::state::ids::{ProjectId, TerminalId};
    use crate::state::remote::{LinkState, RemoteTerminal};

    fn remote(now: Instant) -> RemoteTerminal {
        RemoteTerminal {
            id: TerminalId::new(),
            remote_id: [1; 16],
            project: ProjectId::new(),
            peer: PeerKey { instance: [1; 16] },
            host: "penkichi-2860".into(),
            os: HostOs::MacOs,
            role: String::new(),
            name: "claude (mac)".into(),
            cols: 80,
            lines: 24,
            status: WireStatus::Idle,
            waiting_since: None,
            wait_epoch: None,
            wait_kind: None,
            wait_text: None,
            shares_screen: true,
            rows: Vec::new(),
            cursor: WireCursor {
                col: 0,
                row: 0,
                visible: false,
                style: 0,
            },
            generation: 0,
            last_frame: now - Duration::from_secs(3),
            link: LinkState::Live,
        }
    }

    #[test]
    fn the_remote_header_names_host_terminal_read_only_and_age() {
        let now = Instant::now();
        let label = remote_status_label(&remote(now), false, now);
        assert_eq!(
            label.text(),
            "penkichi-2860 · claude (mac) · read-only · updated 3s ago"
        );
        assert_eq!(label.parts[0], LabelPart::Mark(BadgeKind::RemoteMac));
        assert_eq!(label.tone, StatusTone::Running);
    }

    #[test]
    fn a_stale_remote_header_uses_the_failed_tone() {
        let now = Instant::now();
        let mut r = remote(now);
        r.link = LinkState::Stale;
        assert_eq!(remote_status_label(&r, false, now).tone, StatusTone::Failed);
    }

    #[test]
    fn a_waiting_remote_header_leads_with_the_wait() {
        let now = Instant::now();
        let mut r = remote(now);
        r.waiting_since = Some(now - Duration::from_secs(150));
        let label = remote_status_label(&r, false, now);
        assert_eq!(label.parts[0], LabelPart::Dot(StatusDot::Waiting));
        assert!(
            label
                .text()
                .starts_with("Waiting for input — 2m · penkichi-2860"),
            "{}",
            label.text()
        );
        assert!(label.parts.contains(&LabelPart::Mark(BadgeKind::RemoteMac)));
        assert_eq!(label.tone, StatusTone::Waiting);
    }

    #[test]
    fn a_remote_header_with_a_kind_uses_its_words_and_tone() {
        let now = Instant::now();
        let mut r = remote(now);
        r.waiting_since = Some(now - Duration::from_secs(150));
        r.wait_kind = Some(WaitKind::Done);
        let label = remote_status_label(&r, true, now);
        assert_eq!(label.parts[0], LabelPart::Dot(StatusDot::Done));
        assert!(
            label
                .text()
                .starts_with("Turn complete — 2m · penkichi-2860"),
            "{}",
            label.text()
        );
        assert_eq!(label.tone, StatusTone::Success);
    }

    #[test]
    fn an_agent_idle_remote_header_shows_ready() {
        let now = Instant::now();
        let mut r = remote(now);
        r.status = WireStatus::AgentIdle;
        let label = remote_status_label(&r, true, now);
        assert_eq!(label.parts[0], LabelPart::Dot(StatusDot::AgentIdle));
        assert!(
            label.text().starts_with("Ready · penkichi-2860"),
            "{}",
            label.text()
        );
        assert_eq!(label.tone, StatusTone::Running);
    }
}
