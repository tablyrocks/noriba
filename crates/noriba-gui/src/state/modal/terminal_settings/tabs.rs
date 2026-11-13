//! v0.5.3: the Settings modal's tabs (spec §4).

use super::{TerminalSettingsFocus as F, TerminalSettingsState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    Terminal,
    Appearance,
    Notifications,
    /// #169: "Open links in" and "Clear browser data".
    WebBrowser,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 4] = [
        SettingsTab::Terminal,
        SettingsTab::Appearance,
        SettingsTab::Notifications,
        SettingsTab::WebBrowser,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsTab::Terminal => "Terminal",
            SettingsTab::Appearance => "Appearance",
            SettingsTab::Notifications => "Notifications",
            SettingsTab::WebBrowser => "Web Browser",
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let i = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(i + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

impl TerminalSettingsState {
    /// Show `tab` with focus on the tab strip (edits of every tab are kept).
    pub fn set_tab(&mut self, tab: SettingsTab) {
        self.tab = tab;
        self.focused_control = F::Tabs;
        self.sync_focus();
    }

    /// The Tab / Shift+Tab order of the current tab.
    pub fn focus_order(&self) -> Vec<F> {
        let mut order = vec![F::Tabs];
        match self.tab {
            SettingsTab::Terminal => order.extend([
                F::FontFilter,
                F::FontList,
                F::FontSizeField,
                F::FontSizeMinus,
                F::FontSizePlus,
                F::CursorStyle(self.current_cursor_style_idx()),
                F::CursorBlink,
                F::ColorSchemeList,
                self.bottom_left_focus(),
                F::CopyOnSelect,
                F::RightClickPaste,
            ]),
            SettingsTab::Appearance => order.extend([F::ThemeMode, F::ThemeTiles]),
            SettingsTab::Notifications => {
                order.extend([F::BellMode, F::OsNotifications]);
                if self.os_notifications {
                    order.push(F::HideMessage);
                }
            }
            SettingsTab::WebBrowser => order.extend([F::OpenLinksIn, F::ClearBrowserData]),
        }
        order.extend([F::Cancel, F::Save]);
        order
    }

    pub(super) fn step_focus(&mut self, forward: bool) {
        let order = self.focus_order();
        let current = match self.focused_control {
            // Any cursor-style button counts as the group's slot.
            F::CursorStyle(_) => order.iter().position(|f| matches!(f, F::CursorStyle(_))),
            f => order.iter().position(|o| *o == f),
        };
        let len = order.len();
        let next = match current {
            Some(i) if forward => (i + 1) % len,
            Some(i) => (i + len - 1) % len,
            None => 0,
        };
        self.focused_control = order[next];
        self.sync_focus();
    }
}
