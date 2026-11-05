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

/// The popup content of `summary`: "Waiting", "Error", "Done", "Agent working", "Agent standby",
/// "Other" (the rail's order, #158, #177), empty sections omitted.
pub fn to_popup(summary: &StatusSummary) -> StatusPopup {
    let sections = [
        ("Waiting", &summary.waiting),
        ("Error", &summary.error),
        ("Done", &summary.done),
        ("Agent working", &summary.agent_working),
        ("Agent standby", &summary.agent_standby),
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
        mark: row.mark,
        title: row.title.clone(),
        host: row.host.clone(),
        detail: row.detail.clone(),
        age: row.age.clone(),
    }
}

#[cfg(test)]
mod tests {
    use noriba_gallery::widgets::status_popup::PopupMark;
    use noriba_gallery::widgets::{BadgeKind, StatusDot};

    use super::*;
    use crate::state::ids::TerminalId;

    fn row(title: &str, mark: PopupMark) -> StatusRow {
        StatusRow {
            tid: TerminalId::new(),
            mark,
            title: title.to_string(),
            host: Some("mac".to_string()),
            detail: Some("Allow?".to_string()),
            age: Some("3m".to_string()),
        }
    }

    #[test]
    fn popup_sections_are_waiting_error_done_agent_working_agent_standby_other() {
        let summary = StatusSummary {
            waiting: vec![row("a / one", PopupMark::Dot(StatusDot::Waiting))],
            error: vec![row("b / two", PopupMark::Dot(StatusDot::Failed))],
            done: vec![row("c / three", PopupMark::Dot(StatusDot::Done))],
            agent_working: vec![row("d / four", PopupMark::Dot(StatusDot::Running))],
            agent_standby: vec![row("e / five", PopupMark::Dot(StatusDot::AgentIdle))],
            other: vec![row("f / six", PopupMark::Badge(BadgeKind::Dead))],
        };
        let popup = to_popup(&summary);
        let headers: Vec<&str> = popup.sections.iter().map(|s| s.header.as_str()).collect();
        assert_eq!(
            headers,
            vec![
                "Waiting · 1",
                "Error · 1",
                "Done · 1",
                "Agent working · 1",
                "Agent standby · 1",
                "Other · 1"
            ]
        );
        let first = &popup.sections[0].rows[0];
        assert_eq!(first.title, "a / one");
        assert_eq!(first.host.as_deref(), Some("mac"));
        assert_eq!(first.detail.as_deref(), Some("Allow?"));
        assert_eq!(first.age.as_deref(), Some("3m"));
        assert_eq!(first.mark, PopupMark::Dot(StatusDot::Waiting));
        assert_eq!(
            popup.sections[1].rows[0].mark,
            PopupMark::Dot(StatusDot::Failed)
        );
        assert_eq!(
            popup.sections[4].rows[0].mark,
            PopupMark::Dot(StatusDot::AgentIdle)
        );
        assert_eq!(
            popup.sections[5].rows[0].mark,
            PopupMark::Badge(BadgeKind::Dead)
        );
    }

    #[test]
    fn empty_sections_are_omitted() {
        let summary = StatusSummary {
            error: vec![row("b / two", PopupMark::Dot(StatusDot::Error))],
            other: vec![row("c / three", PopupMark::Dot(StatusDot::Process))],
            ..StatusSummary::default()
        };
        let popup = to_popup(&summary);
        let headers: Vec<&str> = popup.sections.iter().map(|s| s.header.as_str()).collect();
        assert_eq!(headers, vec!["Error · 1", "Other · 1"]);
    }

    #[test]
    fn an_empty_summary_is_an_all_quiet_popup() {
        assert!(to_popup(&StatusSummary::default()).sections.is_empty());
    }
}
