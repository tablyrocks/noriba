//! #375: the Settings modal's Network tab (spec 5.6): the state of the named-peer list and the lookup port field,
//! the keys and clicks that edit them, and what Save commits. The list shows 8 rows at a time and scrolls inside
//! its frame (the scroll offset and its clamping live here; drawing and the wheel are in the widget tree).

use std::ops::Range;

use noriba_config::network::{
    DEFAULT_LOOKUP_PORT, NetworkSettings, PeerNameError, validate_lookup_port, validate_peer_name,
};
use noriba_gallery::primitives::{KeyMods, Rect, TextField};

use super::*;
use crate::state::modal::{Modal, ModalForm};

/// Rows the peer list shows before it scrolls.
pub const VISIBLE_ROWS: usize = 8;
/// Most digits the lookup port field takes (a port is at most 65535).
const PORT_DIGITS: usize = 5;

/// The Network tab's edits. `saved` is what was in `settings.network` when the modal opened: a name that is not in
/// it has no live state yet and shows "Not saved".
pub struct NetworkTabState {
    pub peers: Vec<String>,
    pub saved: Vec<String>,
    pub field: TextField,
    pub port_field: TextField,
    /// Why the last Add was refused; cleared when the field's text changes.
    pub error: Option<PeerNameError>,
    pub selected: Option<usize>,
    /// The first visible row of the list.
    pub scroll_top: usize,
}

impl NetworkTabState {
    pub fn new(settings: &NetworkSettings) -> Self {
        let mut field = TextField::new(Rect::new(0.0, 0.0, 0.0, 0.0), "");
        field.placeholder = "host name or IPv4 address".into();
        let port_field = TextField::new(
            Rect::new(0.0, 0.0, 0.0, 0.0),
            &settings.lookup_port.to_string(),
        );
        Self {
            peers: settings.peers.clone(),
            saved: settings.peers.clone(),
            field,
            port_field,
            error: None,
            selected: None,
            scroll_top: 0,
        }
    }

    /// Adds the field's text as a peer name. A refused name keeps the text and sets `error`; an accepted one
    /// clears the field. Returns whether a name was added.
    pub fn add_from_field(&mut self) -> bool {
        match validate_peer_name(&self.field.text, &self.peers) {
            Ok(name) => {
                self.peers.push(name);
                self.field.text.clear();
                self.field.cursor_pos = 0;
                self.field.selection = None;
                self.error = None;
                self.clamp_scroll();
                true
            }
            Err(why) => {
                self.error = Some(why);
                false
            }
        }
    }

    /// Removes row `i` (nothing when out of range) and keeps the selection and the scroll offset valid.
    pub fn remove(&mut self, i: usize) {
        if i >= self.peers.len() {
            return;
        }
        self.peers.remove(i);
        self.selected = match self.selected {
            _ if self.peers.is_empty() => None,
            Some(s) if s > i => Some(s - 1),
            Some(s) => Some(s.min(self.peers.len() - 1)),
            None => None,
        };
        self.clamp_scroll();
    }

    /// The lookup port, or `None` while the field is not a valid port (Save is disabled then).
    pub fn port(&self) -> Option<u16> {
        let port: u16 = self.port_field.text.trim().parse().ok()?;
        validate_lookup_port(port).then_some(port)
    }

    /// What Save stores. The port falls back to the default only when it is invalid, which Save never lets by.
    pub fn to_commit(&self) -> NetworkSettings {
        NetworkSettings {
            peers: self.peers.clone(),
            lookup_port: self.port().unwrap_or(DEFAULT_LOOKUP_PORT),
        }
    }

    /// Whether `name` was in the settings when the modal opened (it has a live state then).
    pub fn is_saved(&self, name: &str) -> bool {
        self.saved.iter().any(|s| s.eq_ignore_ascii_case(name))
    }

    /// The largest scroll offset: the rows beyond the frame.
    pub fn max_scroll(&self) -> usize {
        self.peers.len().saturating_sub(VISIBLE_ROWS)
    }

    /// The rows the frame shows.
    pub fn visible_range(&self) -> Range<usize> {
        let top = self.scroll_top.min(self.max_scroll());
        top..(top + VISIBLE_ROWS).min(self.peers.len())
    }

    /// Scrolls the frame by `delta` rows (positive = down), clamped at both ends; the selection stays.
    pub fn scroll_by(&mut self, delta: i32) {
        let next = (self.scroll_top as i64 + i64::from(delta)).clamp(0, self.max_scroll() as i64);
        self.scroll_top = next as usize;
    }

    /// Scrolls the least that shows the selected row (as the font list's `adjust_scroll_top` does).
    pub fn ensure_visible(&mut self) {
        if let Some(sel) = self.selected {
            if sel < self.scroll_top {
                self.scroll_top = sel;
            } else if sel >= self.scroll_top + VISIBLE_ROWS {
                self.scroll_top = sel + 1 - VISIBLE_ROWS;
            }
        }
        self.clamp_scroll();
    }

    fn clamp_scroll(&mut self) {
        self.scroll_top = self.scroll_top.min(self.max_scroll());
    }

    /// Moves the selection by one row, selecting the first row when nothing is selected, and shows it.
    fn move_selection(&mut self, down: bool) {
        if self.peers.is_empty() {
            return;
        }
        let last = self.peers.len() - 1;
        self.selected = Some(match (self.selected, down) {
            (None, _) => 0,
            (Some(s), true) => (s + 1).min(last),
            (Some(s), false) => s.saturating_sub(1),
        });
        self.ensure_visible();
    }
}

impl Modal {
    /// Start the Network tab from the stored `[network]` settings (#375). No-op for other forms.
    pub fn with_network(mut self, network: NetworkSettings) -> Self {
        if let ModalForm::TerminalSettings(state) = &mut self.form {
            state.network = NetworkTabState::new(&network);
            state.network_loaded = true;
        }
        self
    }
}

impl TerminalSettingsState {
    /// Start the Network tab from the stored `[network]` settings (#375).
    pub fn with_network(mut self, network: NetworkSettings) -> Self {
        self.network = NetworkTabState::new(&network);
        self.network_loaded = true;
        self
    }

    /// The `[network]` values to persist on Save (#375), or `None` when the modal was not seeded with the stored
    /// ones (`with_network` not called): Save then leaves `[network]` alone instead of resetting it.
    pub fn network_to_commit(&self) -> Option<NetworkSettings> {
        self.network_loaded.then(|| self.network.to_commit())
    }

    /// False while the lookup port field holds no valid port: Save does nothing then, from every tab.
    pub fn network_save_allowed(&self) -> bool {
        self.network.port().is_some()
    }

    /// Whether the focus is on one of the Network tab's controls.
    pub(super) fn is_network_focus(&self) -> bool {
        matches!(
            self.focused_control,
            TerminalSettingsFocus::PeerList
                | TerminalSettingsFocus::PeerRemove(_)
                | TerminalSettingsFocus::PeerField
                | TerminalSettingsFocus::PeerAdd
                | TerminalSettingsFocus::LookupPort
        )
    }

    /// The Save key action: a commit, unless the port is invalid.
    pub(super) fn confirm_action(&self) -> ModalKeyAction {
        if !self.network_save_allowed() {
            return ModalKeyAction::Ignore;
        }
        let (settings, wsl) = self.to_settings();
        ModalKeyAction::TerminalSettingsConfirm(settings, wsl)
    }

    /// Keeps the caret and the list selection in step with the focus.
    pub(super) fn sync_network_focus(&mut self) {
        let focus = self.focused_control;
        self.network.field.focused = matches!(focus, TerminalSettingsFocus::PeerField);
        self.network.port_field.focused = matches!(focus, TerminalSettingsFocus::LookupPort);
        let on_list = matches!(
            focus,
            TerminalSettingsFocus::PeerList | TerminalSettingsFocus::PeerRemove(_)
        );
        if on_list && self.network.selected.is_none() && !self.network.peers.is_empty() {
            self.network.selected = Some(0);
            self.network.ensure_visible();
        }
        if let TerminalSettingsFocus::PeerRemove(_) = focus {
            self.focused_control =
                TerminalSettingsFocus::PeerRemove(self.network.selected.unwrap_or(0) as u8);
        }
    }

    /// A click on one of the Network tab's widgets.
    pub(super) fn handle_network_click(&mut self, widget: WidgetId) {
        match widget {
            WidgetId::ModalNetworkPeerList => {
                self.focused_control = TerminalSettingsFocus::PeerList;
            }
            WidgetId::ModalNetworkPeerRemove(i) => {
                let i = usize::from(i);
                if i < self.network.peers.len() {
                    self.network.selected = Some(i);
                    self.network.remove(i);
                    self.focused_control = self.focus_after_removal();
                }
            }
            WidgetId::ModalNetworkPeerField => {
                self.focused_control = TerminalSettingsFocus::PeerField;
            }
            WidgetId::ModalNetworkPeerAdd => {
                self.network.add_from_field();
                self.focused_control = TerminalSettingsFocus::PeerAdd;
            }
            WidgetId::ModalNetworkLookupPort => {
                self.focused_control = TerminalSettingsFocus::LookupPort;
            }
            _ => {}
        }
        self.sync_focus();
    }

    /// Where the focus goes after a row was removed: the remove stop of the row now selected, or the name field
    /// when the list is empty (its stops are gone).
    fn focus_after_removal(&self) -> TerminalSettingsFocus {
        match self.network.selected {
            Some(s) => TerminalSettingsFocus::PeerRemove(s as u8),
            None => TerminalSettingsFocus::PeerField,
        }
    }

    /// A key on one of the Network tab's controls (Escape and Tab are the modal's own and never come here).
    pub(super) fn handle_network_key(
        &mut self,
        vk: u32,
        mods: KeyMods,
        ch: Option<char>,
        scheme: ShortcutScheme,
    ) -> ModalKeyAction {
        match self.focused_control {
            TerminalSettingsFocus::PeerList => match vk {
                VK_UP => self.network.move_selection(false),
                VK_DOWN => self.network.move_selection(true),
                VK_DELETE | VK_BACK => self.remove_selected(),
                _ => {}
            },
            TerminalSettingsFocus::PeerRemove(_) => {
                if matches!(vk, VK_RETURN | VK_SPACE | VK_DELETE) {
                    self.remove_selected();
                }
            }
            TerminalSettingsFocus::PeerAdd => {
                if matches!(vk, VK_RETURN | VK_SPACE) {
                    self.network.add_from_field();
                }
            }
            TerminalSettingsFocus::PeerField => {
                if vk == VK_RETURN {
                    self.network.add_from_field();
                } else {
                    let old = self.network.field.clone();
                    if let Some(new) = self.apply_text_key(&mut old.clone(), vk, mods, ch, scheme) {
                        if new.text != old.text {
                            self.network.error = None;
                        }
                        self.network.field = new;
                    }
                }
            }
            TerminalSettingsFocus::LookupPort => {
                if vk == VK_RETURN {
                    return self.confirm_action();
                }
                let old = self.network.port_field.clone();
                if let Some(new) = self.apply_text_key(&mut old.clone(), vk, mods, ch, scheme)
                    && new.text.len() <= PORT_DIGITS
                    && new.text.bytes().all(|b| b.is_ascii_digit())
                {
                    self.network.port_field = new;
                }
            }
            _ => {}
        }
        ModalKeyAction::Ignore
    }

    /// Removes the selected row, if any, and moves the focus if its stop went away.
    fn remove_selected(&mut self) {
        let Some(i) = self.network.selected else {
            return;
        };
        self.network.remove(i);
        if matches!(self.focused_control, TerminalSettingsFocus::PeerRemove(_)) {
            self.focused_control = self.focus_after_removal();
        } else if self.network.peers.is_empty() {
            // The list stop is gone with its last row.
            self.focused_control = TerminalSettingsFocus::PeerField;
        }
        self.sync_focus();
    }
}
