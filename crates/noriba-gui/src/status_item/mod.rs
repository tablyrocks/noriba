//! #144: the tray status item (Windows notification area / macOS menu bar).

pub mod icon;
pub mod menu_bar;
pub mod summary;

use noriba_gallery::widgets::status_popup::{StatusPopup, StatusPopupRow, StatusPopupSection};

pub use summary::{StatusRow, StatusSummary, TrayState};

/// What the platform shows: the icon state, its tooltip and the popup content (spec §4.2, §4.3).
/// App pushes it only when it differs from the last one pushed.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusItemView {
    pub state: TrayState,
    pub tooltip: String,
    pub popup: StatusPopup,
}

impl StatusItemView {
    pub fn from_summary(summary: &StatusSummary) -> Self {
        Self {
            state: summary.tray_state(),
            tooltip: summary.tooltip(),
            popup: to_popup(summary),
        }
    }
}

/// The keys the popup handles (spec §4.3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PopupKey {
    Up,
    Down,
    Enter,
    Esc,
}

/// What the platform reports from the tray icon and the popup, in popup client DIPs. Painting is
/// not an input: the platform calls `App::render_status_popup` from its paint / redraw path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StatusItemInput {
    /// The tray icon was clicked: open the popup, or close it when open.
    IconClicked,
    Hover {
        x: f32,
        y: f32,
    },
    /// The pointer left the popup.
    Leave,
    Click {
        x: f32,
        y: f32,
    },
    /// DIPs to scroll by; positive moves the content up (reveals the rows further down).
    Wheel {
        dy: f32,
    },
    Key(PopupKey),
    /// The popup lost activation or was clicked outside.
    Dismissed,
}

/// The popup content of `summary`: "Needs you", "Agent working", "Other", empty sections omitted.
pub fn to_popup(summary: &StatusSummary) -> StatusPopup {
    let sections = [
        ("Needs you", &summary.needs_you),
        ("Agent working", &summary.agent_working),
        ("Other", &summary.other),
    ]
    .into_iter()
    .filter(|(_, rows)| !rows.is_empty())
    .map(|(name, rows)| StatusPopupSection {
        header: format!("{name} · {}", rows.len()),
        rows: rows.iter().map(to_popup_row).collect(),
    })
    .collect();
    StatusPopup { sections }
}

fn to_popup_row(row: &StatusRow) -> StatusPopupRow {
    StatusPopupRow {
        badge: row.badge,
        title: row.title.clone(),
        host: row.host.clone(),
        detail: row.detail.clone(),
        age: row.age.clone(),
    }
}

#[cfg(test)]
mod tests {
    use noriba_gallery::widgets::BadgeKind;

    use super::*;
    use crate::state::ids::TerminalId;

    fn row(title: &str, badge: BadgeKind) -> StatusRow {
        StatusRow {
            tid: TerminalId::new(),
            badge,
            title: title.to_string(),
            host: Some("mac".to_string()),
            detail: Some("Allow?".to_string()),
            age: Some("3m".to_string()),
        }
    }

    #[test]
    fn to_popup_names_the_sections_and_omits_empty_ones() {
        let summary = StatusSummary {
            needs_you: vec![
                row(
                    "a / one",
                    BadgeKind::for_wait(noriba_gallery::widgets::WaitKind::Question),
                ),
                row("b / two", BadgeKind::Failed),
            ],
            agent_working: Vec::new(),
            other: vec![row("c / three", BadgeKind::Process)],
        };
        let popup = to_popup(&summary);
        let headers: Vec<&str> = popup.sections.iter().map(|s| s.header.as_str()).collect();
        assert_eq!(headers, vec!["Needs you · 2", "Other · 1"]);
        let first = &popup.sections[0].rows[0];
        assert_eq!(first.title, "a / one");
        assert_eq!(first.host.as_deref(), Some("mac"));
        assert_eq!(first.detail.as_deref(), Some("Allow?"));
        assert_eq!(first.age.as_deref(), Some("3m"));
        assert_eq!(popup.sections[1].rows[0].badge, BadgeKind::Process);
    }

    #[test]
    fn an_empty_summary_is_an_all_quiet_popup() {
        assert!(to_popup(&StatusSummary::default()).sections.is_empty());
    }
}
