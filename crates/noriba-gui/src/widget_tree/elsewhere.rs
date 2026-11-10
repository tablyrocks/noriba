//! Which terminals of OTHER projects the sidebar's ELSEWHERE section lists,
//! in which order, and how its wait age reads (spec §2.5, D8). Pure logic over
//! `AppState`; the widget tree only draws what this decides.

use std::cmp::Ordering;
use std::time::{Duration, Instant};

use noriba_gallery::widgets::TerminalBadges;
use noriba_messaging::mirror::WireStatus;

use crate::attention::Attention;
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::state::project::TerminalStatus;
use crate::state::remote::{LinkState, badge_for_os};

/// spec §2.5: the classes of ELSEWHERE, in urgency order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum NotableKind {
    Waiting,
    Failed,
    Dead,
    Bell,
    Stale,
}

/// The first class of the list that `badges` has; `None` = not notable.
pub fn notable_kind(badges: &TerminalBadges) -> Option<NotableKind> {
    if badges.attention.is_some() {
        Some(NotableKind::Waiting)
    } else if badges.failed {
        Some(NotableKind::Failed)
    } else if badges.dead {
        Some(NotableKind::Dead)
    } else if badges.bell {
        Some(NotableKind::Bell)
    } else if badges.stale {
        Some(NotableKind::Stale)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Notable {
    pub tid: TerminalId,
    pub kind: NotableKind,
    pub waiting_since: Option<Instant>,
    /// Position in display order (projects, then `terminal_rows`).
    pub order: usize,
}

/// Sorted: by kind, then Waiting by `since` ascending (oldest first; a wait
/// without `since` last), others by `order`. Stable.
pub fn sort_notables(items: &mut [Notable]) {
    items.sort_by(|a, b| {
        a.kind.cmp(&b.kind).then_with(|| {
            if a.kind == NotableKind::Waiting {
                match (a.waiting_since, b.waiting_since) {
                    (Some(x), Some(y)) => x.cmp(&y),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => Ordering::Equal,
                }
                .then(a.order.cmp(&b.order))
            } else {
                a.order.cmp(&b.order)
            }
        })
    });
}

/// spec D8: "<1m" / "Nm" / "Nh" / "Nd".
pub fn age_text(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    match secs {
        0..=59 => "<1m".to_string(),
        60..=3599 => format!("{}m", secs / 60),
        3600..=86_399 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    }
}

/// The badges `collect_notables` classifies, from `AppState` alone. `running`
/// and `messaging_badge` come from Session / messaging state and stay unset.
pub fn state_badges(state: &AppState, tid: TerminalId) -> TerminalBadges {
    let attention = state.attention.get(&tid).and_then(Attention::wait_kind);
    if let Some(spec) = state.find_terminal(tid) {
        return TerminalBadges {
            attention,
            bell: state.unread_bells.contains(&tid),
            failed: state.unread_failures.contains_key(&tid),
            dead: matches!(spec.status, TerminalStatus::Dead { .. }),
            viewer_unseen: state.viewer.has_unseen(tid),
            ..TerminalBadges::default()
        };
    }
    match state.remote.get(tid) {
        Some(remote) => TerminalBadges {
            attention,
            dead: matches!(remote.status, WireStatus::Dead),
            remote: Some(badge_for_os(remote.os)),
            stale: remote.link == LinkState::Stale,
            ..TerminalBadges::default()
        },
        None => TerminalBadges {
            attention,
            ..TerminalBadges::default()
        },
    }
}

/// Every terminal (local + remote) outside the active project with a notable
/// kind, classified from `AppState` only, in display order. With no active
/// project every project is "other".
pub fn collect_notables(state: &AppState) -> Vec<Notable> {
    let mut out = Vec::new();
    let mut order = 0usize;
    for project in &state.projects {
        let other = state.active_project != Some(project.id);
        for tid in state.terminal_rows(project.id) {
            if other && let Some(kind) = notable_kind(&state_badges(state, tid)) {
                out.push(Notable {
                    tid,
                    kind,
                    waiting_since: state.attention.get(&tid).and_then(|a| a.waiting_since()),
                    order,
                });
            }
            order += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attention::{Attention, AttentionSource};
    use crate::state::project::TerminalSpec;
    use crate::state::remote::RemoteTerminal;
    use crate::state::session_status::ExitInfo;
    use crate::state::shell_choice::ShellChoice;
    use noriba_gallery::widgets::BadgeKind;

    #[test]
    fn notable_kind_follows_the_urgency_order_not_the_stack_order() {
        let b = |f: fn(&mut TerminalBadges)| {
            let mut x = TerminalBadges::default();
            f(&mut x);
            notable_kind(&x)
        };
        assert_eq!(
            b(|x| {
                x.dead = true;
                x.failed = true;
            }),
            Some(NotableKind::Failed)
        );
        assert_eq!(
            b(|x| {
                x.attention = Some(noriba_gallery::widgets::WaitKind::Permission);
                x.stale = true;
            }),
            Some(NotableKind::Waiting)
        );
        assert_eq!(
            b(|x| {
                x.attention = Some(noriba_gallery::widgets::WaitKind::Permission);
                x.bell = true;
            }),
            Some(NotableKind::Waiting)
        );
        assert_eq!(b(|x| x.bell = true), Some(NotableKind::Bell));
        assert_eq!(b(|x| x.stale = true), Some(NotableKind::Stale));
        assert_eq!(b(|x| x.running = true), None);
        assert_eq!(b(|x| x.viewer_unseen = true), None);
        assert_eq!(
            b(|x| x.messaging_badge = Some(BadgeKind::MsgAutoEnter)),
            None
        );
        assert_eq!(b(|x| x.remote = Some(BadgeKind::RemoteMac)), None);
    }

    fn n(kind: NotableKind, since: Option<Instant>, order: usize) -> Notable {
        Notable {
            tid: TerminalId::new(),
            kind,
            waiting_since: since,
            order,
        }
    }

    #[test]
    fn sort_puts_waiting_first_oldest_wait_first_then_the_rest_in_display_order() {
        let t0 = Instant::now();
        let mut v = vec![
            n(NotableKind::Dead, None, 3),
            n(NotableKind::Waiting, Some(t0), 5),
            n(NotableKind::Waiting, Some(t0 - Duration::from_secs(60)), 7),
            n(NotableKind::Failed, None, 1),
            n(NotableKind::Dead, None, 2),
        ];
        sort_notables(&mut v);
        assert_eq!(
            v.iter().map(|n| (n.kind, n.order)).collect::<Vec<_>>(),
            vec![
                (NotableKind::Waiting, 7),
                (NotableKind::Waiting, 5),
                (NotableKind::Failed, 1),
                (NotableKind::Dead, 2),
                (NotableKind::Dead, 3)
            ]
        );
    }

    #[test]
    fn a_wait_without_since_sorts_after_those_with_one() {
        let mut v = vec![
            n(NotableKind::Waiting, None, 1),
            n(NotableKind::Waiting, Some(Instant::now()), 2),
        ];
        sort_notables(&mut v);
        assert_eq!(v[0].order, 2);
    }

    #[test]
    fn age_text_rounds_down_to_minutes_hours_days() {
        assert_eq!(age_text(Duration::from_secs(0)), "<1m");
        assert_eq!(age_text(Duration::from_secs(59)), "<1m");
        assert_eq!(age_text(Duration::from_secs(60)), "1m");
        assert_eq!(age_text(Duration::from_secs(3599)), "59m");
        assert_eq!(age_text(Duration::from_secs(3600)), "1h");
        assert_eq!(age_text(Duration::from_secs(86_399)), "23h");
        assert_eq!(age_text(Duration::from_secs(86_400)), "1d");
    }

    fn local(state: &mut AppState, project: usize, status: TerminalStatus) -> TerminalId {
        let id = TerminalId::new();
        state.projects[project].terminals.push(TerminalSpec {
            home: None,
            id,
            shell: ShellChoice::platform_default(),
            name: "t".into(),
            cwd: None,
            status,
            messaging: None,
        });
        id
    }

    fn add_remote(state: &mut AppState, project: usize, link: LinkState) -> TerminalId {
        use crate::messaging::mirror_watch::PeerKey;
        use noriba_messaging::mirror::{HostOs, WireCursor};
        let peer = PeerKey { instance: [1; 16] };
        let tid = state.remote.id_for(&peer, [9; 16]);
        state.remote.insert(RemoteTerminal {
            id: tid,
            remote_id: [9; 16],
            project: state.projects[project].id,
            peer,
            host: "penkichi".into(),
            os: HostOs::MacOs,
            role: "mac".into(),
            name: "r".into(),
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
            last_frame: Instant::now(),
            link,
        });
        tid
    }

    fn waiting(since: Instant) -> Attention {
        Attention::Waiting {
            since,
            source: AttentionSource::Title,
            kind: noriba_gallery::widgets::WaitKind::Permission,
        }
    }

    #[test]
    fn collect_notables_skips_the_active_project_and_includes_remote_terminals() {
        let (mut state, _) = AppState::seeded();
        state.add_project("b".into());
        let g1 = local(&mut state, 0, TerminalStatus::Alive);
        let dead = TerminalStatus::Dead {
            exit_code: Some(1),
            signal: None,
        };
        let b1 = local(&mut state, 1, dead);
        let b2 = local(&mut state, 1, TerminalStatus::Alive);
        let _b3 = local(&mut state, 1, TerminalStatus::Alive);
        let r1 = add_remote(&mut state, 1, LinkState::Stale);
        state.attention.insert(g1, waiting(Instant::now()));
        state.attention.insert(b2, waiting(Instant::now()));
        state.unread_failures.insert(
            b1,
            ExitInfo {
                exit_code: 1,
                command: None,
                duration: Duration::ZERO,
                finished_at: std::time::SystemTime::now(),
            },
        );
        let mut v = collect_notables(&state);
        sort_notables(&mut v);
        assert_eq!(
            v.iter().map(|n| n.tid).collect::<Vec<_>>(),
            vec![b2, b1, r1]
        );
        assert_eq!(v[1].kind, NotableKind::Failed);
        assert_eq!(v[2].kind, NotableKind::Stale);
    }

    #[test]
    fn with_no_active_project_every_project_is_other() {
        let (mut state, _) = AppState::seeded();
        let g1 = local(&mut state, 0, TerminalStatus::Alive);
        state.attention.insert(g1, waiting(Instant::now()));
        state.active_project = None;
        assert_eq!(collect_notables(&state).len(), 1);
    }
}
