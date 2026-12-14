//! Click and key handling for the Terminal Settings modal.

use noriba_config::settings::OptionAsMeta;
use noriba_config::{BellStyle, OpenLinksIn, ThemeConcept, ThemeMode};
use noriba_gallery::primitives::{CursorDir, KeyMods};

use super::*;

impl TerminalSettingsState {
    /// Apply a mouse click on one of the modal's interior widgets. The
    /// widget id must be one of the `TerminalSettings*` variants that
    /// mutate modal-local state; Save/Cancel and non-modal widgets are
    /// ignored (they are routed via `WidgetAction::ModalPrimary` /
    /// `ModalCancel` in `App::dispatch` instead). Focus follows the click
    /// so a subsequent Tab picks up from the last-touched control.
    pub fn handle_click(&mut self, widget: WidgetId) {
        match widget {
            WidgetId::TerminalSettingsTab(tab) => {
                self.set_tab(tab);
            }
            WidgetId::TerminalSettingsThemeMode(mode) => {
                self.app_theme.mode = mode;
                self.focused_control = TerminalSettingsFocus::ThemeMode;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsThemeTile(concept) => {
                self.app_theme.concept = concept;
                self.focused_control = TerminalSettingsFocus::ThemeTiles;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsOpenLinksIn(choice) => {
                self.open_links_in = choice;
                self.focused_control = TerminalSettingsFocus::OpenLinksIn;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsFontFilter => {
                self.focused_control = TerminalSettingsFocus::FontFilter;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsFontSizeField => {
                self.focused_control = TerminalSettingsFocus::FontSizeField;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsFontItem(row) => {
                if row < self.filtered_font_indices.len() {
                    self.font_list_selected_row = row;
                    self.adjust_scroll_top();
                    self.confirm_current_font();
                    self.focused_control = TerminalSettingsFocus::FontList;
                    self.sync_focus();
                }
            }
            WidgetId::TerminalSettingsFontSizeMinus => {
                self.step_font_size(-1.0);
                self.focused_control = TerminalSettingsFocus::FontSizeMinus;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsFontSizePlus => {
                self.step_font_size(1.0);
                self.focused_control = TerminalSettingsFocus::FontSizePlus;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsCursorStyle(idx) => {
                self.cursor_style = match idx {
                    0 => SerdeCursorStyle::Block,
                    1 => SerdeCursorStyle::Underscore,
                    _ => SerdeCursorStyle::Bar,
                };
                self.focused_control = TerminalSettingsFocus::CursorStyle(idx);
                self.sync_focus();
            }
            WidgetId::TerminalSettingsCursorBlink => {
                self.cursor_blinking = !self.cursor_blinking;
                self.focused_control = TerminalSettingsFocus::CursorBlink;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsColorSchemeItem(row) => {
                let schemes = builtin_color_schemes();
                if row < schemes.len() {
                    self.scheme_list_selected_row = row;
                    self.adjust_scheme_scroll_top();
                    self.confirm_current_scheme();
                    self.focused_control = TerminalSettingsFocus::ColorSchemeList;
                    self.sync_focus();
                }
            }
            WidgetId::TerminalSettingsWslDrop => {
                self.wsl_translate_paths = !self.wsl_translate_paths;
                self.focused_control = TerminalSettingsFocus::WslTranslatePaths;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsOptionAsMeta => {
                self.option_as_meta = next_option_as_meta(self.option_as_meta);
                self.focused_control = TerminalSettingsFocus::OptionAsMeta;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsBellMode => {
                self.bell_mode = next_bell_mode(self.bell_mode);
                self.focused_control = TerminalSettingsFocus::BellMode;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsCopyOnSelect => {
                self.copy_on_select = !self.copy_on_select;
                self.focused_control = TerminalSettingsFocus::CopyOnSelect;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsRightClickPaste => {
                self.right_click_paste = !self.right_click_paste;
                self.focused_control = TerminalSettingsFocus::RightClickPaste;
                self.sync_focus();
            }
            // An action, not a setting: a click only moves the focus here (the
            // app asks the question, `App::dispatch`).
            WidgetId::TerminalSettingsClearBrowserData => {
                self.focused_control = TerminalSettingsFocus::ClearBrowserData;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsOsNotifications => {
                self.os_notifications = !self.os_notifications;
                self.focused_control = TerminalSettingsFocus::OsNotifications;
                self.sync_focus();
            }
            WidgetId::TerminalSettingsHideMessage if self.os_notifications => {
                self.hide_message = !self.hide_message;
                self.focused_control = TerminalSettingsFocus::HideMessage;
                self.sync_focus();
            }
            // #375: the Network tab's list, ✕, field, Add and port field.
            WidgetId::ModalNetworkPeerList
            | WidgetId::ModalNetworkPeerRow(_)
            | WidgetId::ModalNetworkPeerRemove(_)
            | WidgetId::ModalNetworkPeerField
            | WidgetId::ModalNetworkPeerAdd
            | WidgetId::ModalNetworkLookupPort => self.handle_network_click(widget),
            _ => {}
        }
    }

    pub fn handle_key(&mut self, vk: u32, mods: KeyMods, ch: Option<char>) -> ModalKeyAction {
        self.handle_key_with(vk, mods, ch, ShortcutScheme::current())
    }

    /// `handle_key` with an explicit scheme (font filter / size field
    /// select-all uses the scheme's primary modifier).
    pub fn handle_key_with(
        &mut self,
        vk: u32,
        mods: KeyMods,
        ch: Option<char>,
        scheme: ShortcutScheme,
    ) -> ModalKeyAction {
        match vk {
            // v0.5.3: tab switching comes first, so Ctrl+Tab never reaches
            // the focused text field.
            VK_TAB if mods.ctrl => {
                let tab = if mods.shift {
                    self.tab.prev()
                } else {
                    self.tab.next()
                };
                self.set_tab(tab);
                ModalKeyAction::Ignore
            }
            VK_LEFT if self.focused_control == TerminalSettingsFocus::Tabs => {
                self.set_tab(self.tab.prev());
                ModalKeyAction::Ignore
            }
            VK_RIGHT if self.focused_control == TerminalSettingsFocus::Tabs => {
                self.set_tab(self.tab.next());
                ModalKeyAction::Ignore
            }
            VK_LEFT if self.focused_control == TerminalSettingsFocus::ThemeMode => {
                self.app_theme.mode = match self.app_theme.mode {
                    ThemeMode::System => ThemeMode::Dark,
                    ThemeMode::Dark => ThemeMode::Light,
                    ThemeMode::Light => ThemeMode::System,
                };
                ModalKeyAction::Ignore
            }
            VK_RIGHT | VK_SPACE | VK_RETURN
                if self.focused_control == TerminalSettingsFocus::ThemeMode =>
            {
                self.app_theme.mode = match self.app_theme.mode {
                    ThemeMode::Light => ThemeMode::Dark,
                    ThemeMode::Dark => ThemeMode::System,
                    ThemeMode::System => ThemeMode::Light,
                };
                ModalKeyAction::Ignore
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN
                if self.focused_control == TerminalSettingsFocus::ThemeTiles =>
            {
                let i = ThemeConcept::ALL
                    .iter()
                    .position(|c| *c == self.app_theme.concept)
                    .unwrap_or(0);
                let (row, col) = (i / 4, i % 4);
                let (row, col) = match vk {
                    VK_LEFT if col > 0 => (row, col - 1),
                    VK_RIGHT if col < 3 && i + 1 < ThemeConcept::ALL.len() => (row, col + 1),
                    VK_UP if row > 0 => (row - 1, col),
                    VK_DOWN if (row + 1) * 4 + col < ThemeConcept::ALL.len() => (row + 1, col),
                    _ => (row, col),
                };
                self.app_theme.concept = ThemeConcept::ALL[row * 4 + col];
                ModalKeyAction::Ignore
            }
            // #169: a two-way switch, so every key that moves or activates flips it.
            VK_LEFT | VK_RIGHT | VK_SPACE | VK_RETURN
                if self.focused_control == TerminalSettingsFocus::OpenLinksIn =>
            {
                self.open_links_in = match self.open_links_in {
                    OpenLinksIn::Noriba => OpenLinksIn::System,
                    OpenLinksIn::System => OpenLinksIn::Noriba,
                };
                ModalKeyAction::Ignore
            }
            // #375: the Network tab's controls own every key but Escape and Tab.
            _ if self.is_network_focus() && !matches!(vk, VK_ESCAPE | VK_TAB) => {
                self.handle_network_key(vk, mods, ch, scheme)
            }
            VK_ESCAPE => ModalKeyAction::Cancel,
            VK_TAB if mods.shift => ModalKeyAction::FocusPrev,
            VK_TAB => ModalKeyAction::FocusNext,
            VK_RETURN => match self.focused_control {
                TerminalSettingsFocus::Save
                | TerminalSettingsFocus::FontFilter
                | TerminalSettingsFocus::FontSizeField => self.confirm_action(),
                TerminalSettingsFocus::Cancel => ModalKeyAction::Cancel,
                TerminalSettingsFocus::Tabs
                | TerminalSettingsFocus::OpenLinksIn
                | TerminalSettingsFocus::ThemeMode
                | TerminalSettingsFocus::ThemeTiles
                // The Network tab's stops are handled before this match.
                | TerminalSettingsFocus::PeerList
                | TerminalSettingsFocus::PeerRemove(_)
                | TerminalSettingsFocus::PeerField
                | TerminalSettingsFocus::PeerAdd
                | TerminalSettingsFocus::LookupPort => ModalKeyAction::Ignore,
                TerminalSettingsFocus::FontList => {
                    self.confirm_current_font();
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::FontSizeMinus => {
                    self.step_font_size(-1.0);
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::FontSizePlus => {
                    self.step_font_size(1.0);
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::CursorStyle(idx) => {
                    self.cursor_style = match idx {
                        0 => SerdeCursorStyle::Block,
                        1 => SerdeCursorStyle::Underscore,
                        _ => SerdeCursorStyle::Bar,
                    };
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::CursorBlink => {
                    self.cursor_blinking = !self.cursor_blinking;
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::ColorSchemeList => {
                    self.confirm_current_scheme();
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::WslTranslatePaths => {
                    self.wsl_translate_paths = !self.wsl_translate_paths;
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::OptionAsMeta => {
                    self.option_as_meta = next_option_as_meta(self.option_as_meta);
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::BellMode => {
                    self.bell_mode = next_bell_mode(self.bell_mode);
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::CopyOnSelect => {
                    self.copy_on_select = !self.copy_on_select;
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::RightClickPaste => {
                    self.right_click_paste = !self.right_click_paste;
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::ClearBrowserData => ModalKeyAction::ClearBrowserData,
                TerminalSettingsFocus::OsNotifications => {
                    self.os_notifications = !self.os_notifications;
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::HideMessage => {
                    if self.os_notifications {
                        self.hide_message = !self.hide_message;
                    }
                    ModalKeyAction::Ignore
                }
            },
            VK_SPACE => match self.focused_control {
                TerminalSettingsFocus::FontList => {
                    self.confirm_current_font();
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::FontSizeMinus => {
                    self.step_font_size(-1.0);
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::FontSizePlus => {
                    self.step_font_size(1.0);
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::CursorStyle(idx) => {
                    self.cursor_style = match idx {
                        0 => SerdeCursorStyle::Block,
                        1 => SerdeCursorStyle::Underscore,
                        _ => SerdeCursorStyle::Bar,
                    };
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::CursorBlink => {
                    self.cursor_blinking = !self.cursor_blinking;
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::ColorSchemeList => {
                    self.confirm_current_scheme();
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::WslTranslatePaths => {
                    self.wsl_translate_paths = !self.wsl_translate_paths;
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::OptionAsMeta => {
                    self.option_as_meta = next_option_as_meta(self.option_as_meta);
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::BellMode => {
                    self.bell_mode = next_bell_mode(self.bell_mode);
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::CopyOnSelect => {
                    self.copy_on_select = !self.copy_on_select;
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::RightClickPaste => {
                    self.right_click_paste = !self.right_click_paste;
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::ClearBrowserData => ModalKeyAction::ClearBrowserData,
                TerminalSettingsFocus::OsNotifications => {
                    self.os_notifications = !self.os_notifications;
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::HideMessage => {
                    if self.os_notifications {
                        self.hide_message = !self.hide_message;
                    }
                    ModalKeyAction::Ignore
                }
                _ => self.handle_text_editing(vk, mods, ch, scheme),
            },
            VK_UP => {
                if matches!(
                    self.focused_control,
                    TerminalSettingsFocus::FontFilter | TerminalSettingsFocus::FontList
                ) {
                    self.select_prev_font();
                    ModalKeyAction::Ignore
                } else if matches!(self.focused_control, TerminalSettingsFocus::ColorSchemeList) {
                    self.select_prev_scheme();
                    ModalKeyAction::Ignore
                } else {
                    ModalKeyAction::Ignore
                }
            }
            VK_DOWN => {
                if matches!(
                    self.focused_control,
                    TerminalSettingsFocus::FontFilter | TerminalSettingsFocus::FontList
                ) {
                    self.select_next_font();
                    ModalKeyAction::Ignore
                } else if matches!(self.focused_control, TerminalSettingsFocus::ColorSchemeList) {
                    self.select_next_scheme();
                    ModalKeyAction::Ignore
                } else {
                    ModalKeyAction::Ignore
                }
            }
            VK_LEFT => match self.focused_control {
                TerminalSettingsFocus::CursorStyle(idx) => {
                    let new_idx = if idx > 0 { idx - 1 } else { 2 };
                    self.focused_control = TerminalSettingsFocus::CursorStyle(new_idx);
                    self.cursor_style = match new_idx {
                        0 => SerdeCursorStyle::Block,
                        1 => SerdeCursorStyle::Underscore,
                        _ => SerdeCursorStyle::Bar,
                    };
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::OptionAsMeta => {
                    self.option_as_meta = prev_option_as_meta(self.option_as_meta);
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::BellMode => {
                    self.bell_mode = prev_bell_mode(self.bell_mode);
                    ModalKeyAction::Ignore
                }
                _ => self.handle_text_editing(vk, mods, ch, scheme),
            },
            VK_RIGHT => match self.focused_control {
                TerminalSettingsFocus::CursorStyle(idx) => {
                    let new_idx = (idx + 1) % 3;
                    self.focused_control = TerminalSettingsFocus::CursorStyle(new_idx);
                    self.cursor_style = match new_idx {
                        0 => SerdeCursorStyle::Block,
                        1 => SerdeCursorStyle::Underscore,
                        _ => SerdeCursorStyle::Bar,
                    };
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::OptionAsMeta => {
                    self.option_as_meta = next_option_as_meta(self.option_as_meta);
                    ModalKeyAction::Ignore
                }
                TerminalSettingsFocus::BellMode => {
                    self.bell_mode = next_bell_mode(self.bell_mode);
                    ModalKeyAction::Ignore
                }
                _ => self.handle_text_editing(vk, mods, ch, scheme),
            },
            VK_1 if matches!(self.focused_control, TerminalSettingsFocus::CursorStyle(_)) => {
                self.focused_control = TerminalSettingsFocus::CursorStyle(0);
                self.cursor_style = SerdeCursorStyle::Block;
                ModalKeyAction::Ignore
            }
            VK_1 if matches!(self.focused_control, TerminalSettingsFocus::BellMode) => {
                self.bell_mode = BellStyle::All;
                ModalKeyAction::Ignore
            }
            VK_2 if matches!(self.focused_control, TerminalSettingsFocus::CursorStyle(_)) => {
                self.focused_control = TerminalSettingsFocus::CursorStyle(1);
                self.cursor_style = SerdeCursorStyle::Underscore;
                ModalKeyAction::Ignore
            }
            VK_2 if matches!(self.focused_control, TerminalSettingsFocus::BellMode) => {
                self.bell_mode = BellStyle::Audible;
                ModalKeyAction::Ignore
            }
            VK_3 if matches!(self.focused_control, TerminalSettingsFocus::CursorStyle(_)) => {
                self.focused_control = TerminalSettingsFocus::CursorStyle(2);
                self.cursor_style = SerdeCursorStyle::Bar;
                ModalKeyAction::Ignore
            }
            VK_3 if matches!(self.focused_control, TerminalSettingsFocus::BellMode) => {
                self.bell_mode = BellStyle::Visual;
                ModalKeyAction::Ignore
            }
            VK_4 if matches!(self.focused_control, TerminalSettingsFocus::BellMode) => {
                self.bell_mode = BellStyle::Off;
                ModalKeyAction::Ignore
            }
            VK_1 if matches!(self.focused_control, TerminalSettingsFocus::OptionAsMeta) => {
                self.option_as_meta = OptionAsMeta::Off;
                ModalKeyAction::Ignore
            }
            VK_2 if matches!(self.focused_control, TerminalSettingsFocus::OptionAsMeta) => {
                self.option_as_meta = OptionAsMeta::Left;
                ModalKeyAction::Ignore
            }
            VK_3 if matches!(self.focused_control, TerminalSettingsFocus::OptionAsMeta) => {
                self.option_as_meta = OptionAsMeta::Both;
                ModalKeyAction::Ignore
            }
            _ => self.handle_text_editing(vk, mods, ch, scheme),
        }
    }

    fn handle_text_editing(
        &mut self,
        vk: u32,
        mods: KeyMods,
        ch: Option<char>,
        scheme: ShortcutScheme,
    ) -> ModalKeyAction {
        match self.focused_control {
            TerminalSettingsFocus::FontFilter => {
                let changed =
                    self.apply_text_key(&mut self.font_filter.clone(), vk, mods, ch, scheme);
                if let Some(new_tf) = changed {
                    self.font_filter = new_tf;
                    self.on_filter_changed();
                }
                ModalKeyAction::Ignore
            }
            TerminalSettingsFocus::FontSizeField => {
                let changed =
                    self.apply_text_key(&mut self.font_size_field.clone(), vk, mods, ch, scheme);
                if let Some(new_tf) = changed {
                    self.font_size_field = new_tf;
                    if let Ok(parsed) = self.font_size_field.text.trim().parse::<f32>() {
                        self.font_size = parsed.clamp(6.0, 72.0);
                    }
                }
                ModalKeyAction::Ignore
            }
            _ => ModalKeyAction::Ignore,
        }
    }

    pub(super) fn apply_text_key(
        &self,
        tf: &mut TextField,
        vk: u32,
        mods: KeyMods,
        ch: Option<char>,
        scheme: ShortcutScheme,
    ) -> Option<TextField> {
        let mut modified = false;
        match vk {
            VK_LEFT => tf.move_cursor(CursorDir::Left, mods),
            VK_RIGHT => tf.move_cursor(CursorDir::Right, mods),
            VK_HOME => tf.move_cursor(CursorDir::Home, mods),
            VK_END => tf.move_cursor(CursorDir::End, mods),
            VK_BACK => {
                tf.delete_backward();
                modified = true;
            }
            VK_DELETE => {
                tf.delete_forward();
                modified = true;
            }
            VK_A if scheme.primary_held(mods) => tf.select_all(),
            _ => {
                if let Some(c) = ch
                    && !c.is_control()
                {
                    tf.insert_char(c);
                    modified = true;
                }
            }
        }
        if modified || vk == VK_LEFT || vk == VK_RIGHT || vk == VK_HOME || vk == VK_END {
            Some(tf.clone())
        } else {
            None
        }
    }
}

fn next_bell_mode(mode: BellStyle) -> BellStyle {
    match mode {
        BellStyle::All => BellStyle::Audible,
        BellStyle::Audible => BellStyle::Visual,
        BellStyle::Visual => BellStyle::Off,
        BellStyle::Off => BellStyle::All,
    }
}

fn prev_bell_mode(mode: BellStyle) -> BellStyle {
    match mode {
        BellStyle::All => BellStyle::Off,
        BellStyle::Audible => BellStyle::All,
        BellStyle::Visual => BellStyle::Audible,
        BellStyle::Off => BellStyle::Visual,
    }
}

fn next_option_as_meta(value: OptionAsMeta) -> OptionAsMeta {
    match value {
        OptionAsMeta::Off => OptionAsMeta::Left,
        OptionAsMeta::Left => OptionAsMeta::Both,
        OptionAsMeta::Both => OptionAsMeta::Off,
    }
}

fn prev_option_as_meta(value: OptionAsMeta) -> OptionAsMeta {
    match value {
        OptionAsMeta::Off => OptionAsMeta::Both,
        OptionAsMeta::Left => OptionAsMeta::Off,
        OptionAsMeta::Both => OptionAsMeta::Left,
    }
}
