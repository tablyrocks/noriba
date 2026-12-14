//! v0.5.3: the Settings modal's tabs (spec §4).

use super::{TerminalSettingsFocus as F, TerminalSettingsState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    Terminal,
    Appearance,
    Notifications,
    /// #169: "Open links in" and "Clear browser data".
    WebBrowser,
    /// #375: the named peers (found without mDNS) and the lookup port.
    Network,
}

/// Width of each tab of the strip, DIP, in `SettingsTab::ALL` order, and the gap between tabs. The five tabs take
/// 472 + 4 * 6 = 496 DIP, inside the 500 DIP body of the modal's 540 DIP width (the gallery mockup's numbers).
const TAB_WIDTHS_DIP: [f32; SettingsTab::ALL.len()] = [84.0, 96.0, 108.0, 100.0, 84.0];
const TAB_GAP_DIP: f32 = 6.0;

impl SettingsTab {
    pub const ALL: [SettingsTab; 5] = [
        SettingsTab::Terminal,
        SettingsTab::Appearance,
        SettingsTab::Notifications,
        SettingsTab::WebBrowser,
        SettingsTab::Network,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsTab::Terminal => "Terminal",
            SettingsTab::Appearance => "Appearance",
            SettingsTab::Notifications => "Notifications",
            SettingsTab::WebBrowser => "Web Browser",
            SettingsTab::Network => "Network",
        }
    }

    /// The x offset from the start of the strip and the width of this tab's heading, DIP.
    pub fn strip_span(self) -> (f32, f32) {
        let i = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        let offset: f32 = TAB_WIDTHS_DIP[..i].iter().map(|w| w + TAB_GAP_DIP).sum();
        (offset, TAB_WIDTHS_DIP[i])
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
            // The list and its remove button are stops only while there is a row to act on.
            SettingsTab::Network => {
                if !self.network.peers.is_empty() {
                    order.extend([
                        F::PeerList,
                        F::PeerRemove(self.network.selected.unwrap_or(0) as u8),
                    ]);
                }
                order.extend([F::PeerField, F::PeerAdd, F::LookupPort]);
            }
        }
        order.extend([F::Cancel, F::Save]);
        order
    }

    pub(super) fn step_focus(&mut self, forward: bool) {
        let order = self.focus_order();
        let current = match self.focused_control {
            // Any cursor-style button counts as the group's slot.
            F::CursorStyle(_) => order.iter().position(|f| matches!(f, F::CursorStyle(_))),
            // Likewise the remove button of whichever row is selected.
            F::PeerRemove(_) => order.iter().position(|f| matches!(f, F::PeerRemove(_))),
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
