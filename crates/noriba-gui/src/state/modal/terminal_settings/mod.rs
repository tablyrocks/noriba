//! State machine for the Terminal Settings modal dialog (spec §3.3).

use std::sync::Arc;

use noriba_config::color_scheme::builtin_color_schemes;
use noriba_config::settings::{
    ClipboardSettings, CursorSettings, FontSettings, NotificationSettings, OptionAsMeta,
    TerminalSettings,
};
use noriba_config::{BellStyle, SerdeCursorStyle};
use noriba_gallery::primitives::{Rect, TextField};

use crate::shortcut::ShortcutScheme;
use crate::state::modal::ModalKeyAction;
use crate::widget_id::WidgetId;

mod input;

const VK_ESCAPE: u32 = 0x1B;
const VK_RETURN: u32 = 0x0D;
const VK_TAB: u32 = 0x09;
const VK_SPACE: u32 = 0x20;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_HOME: u32 = 0x24;
const VK_END: u32 = 0x23;
const VK_BACK: u32 = 0x08;
const VK_DELETE: u32 = 0x2E;
const VK_A: u32 = 0x41;
const VK_1: u32 = 0x31;
const VK_2: u32 = 0x32;
const VK_3: u32 = 0x33;
const VK_4: u32 = 0x34;

/// Which control within the Terminal Settings modal currently owns keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalSettingsFocus {
    FontFilter,
    FontList,
    FontSizeField,
    FontSizeMinus,
    FontSizePlus,
    CursorStyle(u8), // 0: Block, 1: Underscore, 2: Bar
    CursorBlink,
    ColorSchemeList,
    WslTranslatePaths,
    OptionAsMeta,
    BellMode,
    CopyOnSelect,
    RightClickPaste,
    OsNotifications,
    HideMessage,
    Cancel,
    Save,
}

/// Which control fills the modal's bottom-left slot (spec §1-5 / Q5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BottomLeftPanel {
    /// Windows: `[drag_drop] wsl_translate_paths` toggle.
    WslTranslatePaths,
    /// macOS: `[keyboard] option_as_meta` selector.
    OptionAsMeta,
}

impl BottomLeftPanel {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::OptionAsMeta
        } else {
            Self::WslTranslatePaths
        }
    }
}

/// State of the Terminal Settings modal dialog.
pub struct TerminalSettingsState {
    pub available_fonts: Arc<Vec<String>>,
    pub font_filter: TextField,
    pub filtered_font_indices: Vec<usize>,
    pub selected_font: String,
    pub font_list_selected_row: usize,
    pub font_list_scroll_top: usize,
    pub font_size: f32,
    pub font_size_field: TextField,
    pub cursor_style: SerdeCursorStyle,
    pub cursor_blinking: bool,
    pub selected_scheme_id: String,
    pub scheme_list_selected_row: usize,
    pub scheme_list_scroll_top: usize,
    pub scheme_scroll_track_rect: Rect,
    pub scheme_scrollbar_drag_offset: Option<f32>,
    pub wsl_translate_paths: bool,
    pub bell_mode: BellStyle,
    /// v0.4.15: `[clipboard] copy_on_select` toggle.
    pub copy_on_select: bool,
    /// v0.4.15: `[clipboard] right_click_paste` toggle.
    pub right_click_paste: bool,
    /// v0.5.2: [notification] os_notifications.
    pub os_notifications: bool,
    /// v0.5.2: [notification] os_notifications_hide_body.
    pub hide_message: bool,
    /// v0.5.2: why OS notifications cannot be shown (spec §7.2).
    pub os_notify_hint: Option<&'static str>,
    pub option_as_meta: OptionAsMeta,
    pub bottom_left: BottomLeftPanel,
    pub focused_control: TerminalSettingsFocus,
    pub scroll_track_rect: Rect,
    pub scrollbar_drag_offset: Option<f32>,
}

impl TerminalSettingsState {
    pub fn new(
        current: &TerminalSettings,
        wsl_paths: bool,
        available_fonts: Arc<Vec<String>>,
    ) -> Self {
        let filtered_font_indices: Vec<usize> = (0..available_fonts.len()).collect();
        let selected_font = current.font.family.clone();
        let mut font_list_selected_row = 0;
        let mut font_list_scroll_top = 0;

        if let Some(pos) = available_fonts
            .iter()
            .position(|f| f.eq_ignore_ascii_case(&selected_font))
        {
            font_list_selected_row = pos;
            if font_list_selected_row >= 4 {
                font_list_scroll_top = font_list_selected_row - 3;
            }
        }

        let mut font_filter = TextField::new(Rect::new(0.0, 0.0, 0.0, 0.0), "");
        font_filter.placeholder = "Search font...".into();
        font_filter.focused = true;

        let font_size = current.font.size;
        let mut font_size_field =
            TextField::new(Rect::new(0.0, 0.0, 0.0, 0.0), &format!("{:.1}", font_size));
        font_size_field.focused = false;

        let selected_scheme_id = current.color_scheme.clone();
        let mut scheme_list_selected_row = 0;
        let mut scheme_list_scroll_top = 0;
        if let Some(pos) = builtin_color_schemes()
            .iter()
            .position(|s| s.id.eq_ignore_ascii_case(&selected_scheme_id))
        {
            scheme_list_selected_row = pos;
            if scheme_list_selected_row >= 4 {
                scheme_list_scroll_top = scheme_list_selected_row - 3;
            }
        }

        Self {
            available_fonts,
            font_filter,
            filtered_font_indices,
            selected_font,
            font_list_selected_row,
            font_list_scroll_top,
            font_size,
            font_size_field,
            cursor_style: current.cursor.style,
            cursor_blinking: current.cursor.blinking,
            selected_scheme_id,
            scheme_list_selected_row,
            scheme_list_scroll_top,
            scheme_scroll_track_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            scheme_scrollbar_drag_offset: None,
            wsl_translate_paths: wsl_paths,
            bell_mode: current.bell,
            copy_on_select: ClipboardSettings::default().copy_on_select,
            right_click_paste: ClipboardSettings::default().right_click_paste,
            os_notifications: NotificationSettings::default().os_notifications,
            hide_message: NotificationSettings::default().os_notifications_hide_body,
            os_notify_hint: None,
            option_as_meta: OptionAsMeta::default(),
            bottom_left: BottomLeftPanel::WslTranslatePaths,
            focused_control: TerminalSettingsFocus::FontFilter,
            scroll_track_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            scrollbar_drag_offset: None,
        }
    }

    /// Show the Option-as-Meta selector in the bottom-left slot (macOS),
    /// starting from `setting`.
    pub fn with_option_as_meta_panel(mut self, setting: OptionAsMeta) -> Self {
        self.option_as_meta = setting;
        self.bottom_left = BottomLeftPanel::OptionAsMeta;
        self
    }

    /// The focus stop of the bottom-left slot.
    pub fn bottom_left_focus(&self) -> TerminalSettingsFocus {
        match self.bottom_left {
            BottomLeftPanel::WslTranslatePaths => TerminalSettingsFocus::WslTranslatePaths,
            BottomLeftPanel::OptionAsMeta => TerminalSettingsFocus::OptionAsMeta,
        }
    }

    /// The Option-as-Meta value to persist on Save, or `None` when this
    /// modal does not show the selector (Windows keeps the stored value).
    pub fn option_as_meta_to_commit(&self) -> Option<OptionAsMeta> {
        (self.bottom_left == BottomLeftPanel::OptionAsMeta).then_some(self.option_as_meta)
    }

    /// The `[clipboard]` values to persist on Save (v0.4.15). Both OSes
    /// show the Clipboard toggles, so this always has a value.
    pub fn clipboard_to_commit(&self) -> ClipboardSettings {
        ClipboardSettings {
            copy_on_select: self.copy_on_select,
            right_click_paste: self.right_click_paste,
        }
    }

    /// The `[notification]` values to persist on Save (v0.5.2):
    /// `(os_notifications, os_notifications_hide_body)`.
    pub fn os_notify_to_commit(&self) -> (bool, bool) {
        (self.os_notifications, self.hide_message)
    }

    pub fn focused_widget_id(&self) -> WidgetId {
        match self.focused_control {
            TerminalSettingsFocus::FontFilter => WidgetId::TerminalSettingsFontFilter,
            TerminalSettingsFocus::FontList => {
                WidgetId::TerminalSettingsFontItem(self.font_list_selected_row)
            }
            TerminalSettingsFocus::FontSizeField => WidgetId::TerminalSettingsFontSizeField,
            TerminalSettingsFocus::FontSizeMinus => WidgetId::TerminalSettingsFontSizeMinus,
            TerminalSettingsFocus::FontSizePlus => WidgetId::TerminalSettingsFontSizePlus,
            TerminalSettingsFocus::CursorStyle(idx) => WidgetId::TerminalSettingsCursorStyle(idx),
            TerminalSettingsFocus::CursorBlink => WidgetId::TerminalSettingsCursorBlink,
            TerminalSettingsFocus::ColorSchemeList => {
                WidgetId::TerminalSettingsColorSchemeItem(self.scheme_list_selected_row)
            }
            TerminalSettingsFocus::WslTranslatePaths => WidgetId::TerminalSettingsWslDrop,
            TerminalSettingsFocus::OptionAsMeta => WidgetId::TerminalSettingsOptionAsMeta,
            TerminalSettingsFocus::BellMode => WidgetId::TerminalSettingsBellMode,
            TerminalSettingsFocus::CopyOnSelect => WidgetId::TerminalSettingsCopyOnSelect,
            TerminalSettingsFocus::RightClickPaste => WidgetId::TerminalSettingsRightClickPaste,
            TerminalSettingsFocus::OsNotifications => WidgetId::TerminalSettingsOsNotifications,
            TerminalSettingsFocus::HideMessage => WidgetId::TerminalSettingsHideMessage,
            TerminalSettingsFocus::Cancel => WidgetId::TerminalSettingsCancel,
            TerminalSettingsFocus::Save => WidgetId::TerminalSettingsSave,
        }
    }

    pub fn current_cursor_style_idx(&self) -> u8 {
        match self.cursor_style {
            SerdeCursorStyle::Block => 0,
            SerdeCursorStyle::Underscore => 1,
            SerdeCursorStyle::Bar => 2,
        }
    }

    pub fn focus_next(&mut self) {
        let cursor_idx = self.current_cursor_style_idx();
        let bottom_left = self.bottom_left_focus();
        self.focused_control = match self.focused_control {
            TerminalSettingsFocus::FontFilter => TerminalSettingsFocus::FontList,
            TerminalSettingsFocus::FontList => TerminalSettingsFocus::FontSizeField,
            TerminalSettingsFocus::FontSizeField => TerminalSettingsFocus::FontSizeMinus,
            TerminalSettingsFocus::FontSizeMinus => TerminalSettingsFocus::FontSizePlus,
            TerminalSettingsFocus::FontSizePlus => TerminalSettingsFocus::CursorStyle(cursor_idx),
            TerminalSettingsFocus::CursorStyle(_) => TerminalSettingsFocus::CursorBlink,
            TerminalSettingsFocus::CursorBlink => TerminalSettingsFocus::ColorSchemeList,
            TerminalSettingsFocus::ColorSchemeList => bottom_left,
            TerminalSettingsFocus::WslTranslatePaths | TerminalSettingsFocus::OptionAsMeta => {
                TerminalSettingsFocus::BellMode
            }
            TerminalSettingsFocus::BellMode => TerminalSettingsFocus::CopyOnSelect,
            TerminalSettingsFocus::CopyOnSelect => TerminalSettingsFocus::RightClickPaste,
            TerminalSettingsFocus::RightClickPaste => TerminalSettingsFocus::OsNotifications,
            TerminalSettingsFocus::OsNotifications => {
                if self.os_notifications {
                    TerminalSettingsFocus::HideMessage
                } else {
                    TerminalSettingsFocus::Cancel
                }
            }
            TerminalSettingsFocus::HideMessage => TerminalSettingsFocus::Cancel,
            TerminalSettingsFocus::Cancel => TerminalSettingsFocus::Save,
            TerminalSettingsFocus::Save => TerminalSettingsFocus::FontFilter,
        };
        self.sync_focus();
    }

    pub fn focus_prev(&mut self) {
        let cursor_idx = self.current_cursor_style_idx();
        let bottom_left = self.bottom_left_focus();
        self.focused_control = match self.focused_control {
            TerminalSettingsFocus::FontFilter => TerminalSettingsFocus::Save,
            TerminalSettingsFocus::Save => TerminalSettingsFocus::Cancel,
            TerminalSettingsFocus::Cancel => {
                if self.os_notifications {
                    TerminalSettingsFocus::HideMessage
                } else {
                    TerminalSettingsFocus::OsNotifications
                }
            }
            TerminalSettingsFocus::HideMessage => TerminalSettingsFocus::OsNotifications,
            TerminalSettingsFocus::OsNotifications => TerminalSettingsFocus::RightClickPaste,
            TerminalSettingsFocus::RightClickPaste => TerminalSettingsFocus::CopyOnSelect,
            TerminalSettingsFocus::CopyOnSelect => TerminalSettingsFocus::BellMode,
            TerminalSettingsFocus::BellMode => bottom_left,
            TerminalSettingsFocus::WslTranslatePaths | TerminalSettingsFocus::OptionAsMeta => {
                TerminalSettingsFocus::ColorSchemeList
            }
            TerminalSettingsFocus::ColorSchemeList => TerminalSettingsFocus::CursorBlink,
            TerminalSettingsFocus::CursorBlink => TerminalSettingsFocus::CursorStyle(cursor_idx),
            TerminalSettingsFocus::CursorStyle(_) => TerminalSettingsFocus::FontSizePlus,
            TerminalSettingsFocus::FontSizePlus => TerminalSettingsFocus::FontSizeMinus,
            TerminalSettingsFocus::FontSizeMinus => TerminalSettingsFocus::FontSizeField,
            TerminalSettingsFocus::FontSizeField => TerminalSettingsFocus::FontList,
            TerminalSettingsFocus::FontList => TerminalSettingsFocus::FontFilter,
        };
        self.sync_focus();
    }

    fn sync_focus(&mut self) {
        self.font_filter.focused =
            matches!(self.focused_control, TerminalSettingsFocus::FontFilter);
        self.font_size_field.focused =
            matches!(self.focused_control, TerminalSettingsFocus::FontSizeField);
    }

    pub fn on_filter_changed(&mut self) {
        let query = self.font_filter.text.trim().to_lowercase();
        self.filtered_font_indices = self
            .available_fonts
            .iter()
            .enumerate()
            .filter(|(_, name)| query.is_empty() || name.to_lowercase().contains(&query))
            .map(|(i, _)| i)
            .collect();

        if self.filtered_font_indices.is_empty() {
            self.font_list_selected_row = 0;
            self.font_list_scroll_top = 0;
        } else {
            if self.font_list_selected_row >= self.filtered_font_indices.len() {
                self.font_list_selected_row = self.filtered_font_indices.len() - 1;
            }
            self.adjust_scroll_top();
        }
    }

    pub fn max_font_list_scroll(&self) -> usize {
        self.filtered_font_indices.len().saturating_sub(4)
    }

    pub fn adjust_scroll_top(&mut self) {
        if self.font_list_selected_row < self.font_list_scroll_top {
            self.font_list_scroll_top = self.font_list_selected_row;
        } else if self.font_list_selected_row >= self.font_list_scroll_top + 4 {
            self.font_list_scroll_top = self.font_list_selected_row - 3;
        }
        let max_scroll = self.max_font_list_scroll();
        if self.font_list_scroll_top > max_scroll {
            self.font_list_scroll_top = max_scroll;
        }
    }

    /// Scroll the font list viewport by a signed number of rows (positive = scroll down,
    /// negative = scroll up). Does not change the selected font item.
    pub fn scroll_font_list(&mut self, delta_rows: i32) {
        let max_scroll = self.max_font_list_scroll() as i32;
        let next = (self.font_list_scroll_top as i32 + delta_rows).clamp(0, max_scroll);
        self.font_list_scroll_top = next as usize;
    }

    pub fn is_scrollbar_dragging(&self) -> bool {
        self.scrollbar_drag_offset.is_some()
    }

    pub fn end_scrollbar_drag(&mut self) {
        self.scrollbar_drag_offset = None;
    }

    /// Begin dragging the font list scrollbar thumb. If `at_y` falls within
    /// the thumb, the grab offset relative to the thumb's top is preserved.
    /// If `at_y` falls on the track outside the thumb, the thumb center
    /// jumps to `at_y`.
    pub fn start_scrollbar_drag(&mut self, at_y: f32) {
        let total_candidates = self.filtered_font_indices.len();
        if total_candidates <= 4 || self.scroll_track_rect.height <= 0.0 {
            return;
        }
        let track = self.scroll_track_rect;
        let thumb_h = (track.height * 4.0 / total_candidates as f32).clamp(16.0, track.height);
        let usable_track = track.height - thumb_h;
        let max_scroll = (total_candidates - 4) as f32;

        let current_thumb_y = if max_scroll > 0.0 {
            track.y + usable_track * (self.font_list_scroll_top as f32 / max_scroll)
        } else {
            track.y
        };

        let grab_offset = if at_y >= current_thumb_y && at_y <= current_thumb_y + thumb_h {
            at_y - current_thumb_y
        } else {
            let offset = thumb_h / 2.0;
            let target_thumb_y = at_y - offset;
            if usable_track > 0.0 {
                let ratio = ((target_thumb_y - track.y) / usable_track).clamp(0.0, 1.0);
                self.font_list_scroll_top = (ratio * max_scroll).round() as usize;
            }
            offset
        };
        self.scrollbar_drag_offset = Some(grab_offset);
    }

    /// Update the font list scroll position during a scrollbar drag gesture.
    pub fn drag_scrollbar_to(&mut self, current_y: f32) {
        let Some(grab_offset) = self.scrollbar_drag_offset else {
            return;
        };
        let total_candidates = self.filtered_font_indices.len();
        if total_candidates <= 4 || self.scroll_track_rect.height <= 0.0 {
            return;
        }
        let track = self.scroll_track_rect;
        let thumb_h = (track.height * 4.0 / total_candidates as f32).clamp(16.0, track.height);
        let usable_track = track.height - thumb_h;
        let max_scroll = (total_candidates - 4) as f32;

        if usable_track > 0.0 && max_scroll > 0.0 {
            let target_thumb_y = current_y - grab_offset;
            let ratio = ((target_thumb_y - track.y) / usable_track).clamp(0.0, 1.0);
            self.font_list_scroll_top = (ratio * max_scroll).round() as usize;
        }
    }

    pub fn max_scheme_list_scroll(&self) -> usize {
        builtin_color_schemes().len().saturating_sub(4)
    }

    pub fn adjust_scheme_scroll_top(&mut self) {
        if self.scheme_list_selected_row < self.scheme_list_scroll_top {
            self.scheme_list_scroll_top = self.scheme_list_selected_row;
        } else if self.scheme_list_selected_row >= self.scheme_list_scroll_top + 4 {
            self.scheme_list_scroll_top = self.scheme_list_selected_row - 3;
        }
        let max_scroll = self.max_scheme_list_scroll();
        if self.scheme_list_scroll_top > max_scroll {
            self.scheme_list_scroll_top = max_scroll;
        }
    }

    /// Scroll the color scheme list viewport by a signed number of rows (positive = scroll down,
    /// negative = scroll up). Does not change the selected color scheme.
    pub fn scroll_scheme_list(&mut self, delta_rows: i32) {
        let max_scroll = self.max_scheme_list_scroll() as i32;
        let next = (self.scheme_list_scroll_top as i32 + delta_rows).clamp(0, max_scroll);
        self.scheme_list_scroll_top = next as usize;
    }

    pub fn is_scheme_scrollbar_dragging(&self) -> bool {
        self.scheme_scrollbar_drag_offset.is_some()
    }

    pub fn end_scheme_scrollbar_drag(&mut self) {
        self.scheme_scrollbar_drag_offset = None;
    }

    /// Begin dragging the color scheme list scrollbar thumb.
    pub fn start_scheme_scrollbar_drag(&mut self, at_y: f32) {
        let total_items = builtin_color_schemes().len();
        if total_items <= 4 || self.scheme_scroll_track_rect.height <= 0.0 {
            return;
        }
        let track = self.scheme_scroll_track_rect;
        let thumb_h = (track.height * 4.0 / total_items as f32).clamp(16.0, track.height);
        let usable_track = track.height - thumb_h;
        let max_scroll = (total_items - 4) as f32;

        let current_thumb_y = if max_scroll > 0.0 {
            track.y + usable_track * (self.scheme_list_scroll_top as f32 / max_scroll)
        } else {
            track.y
        };

        let grab_offset = if at_y >= current_thumb_y && at_y <= current_thumb_y + thumb_h {
            at_y - current_thumb_y
        } else {
            let offset = thumb_h / 2.0;
            let target_thumb_y = at_y - offset;
            if usable_track > 0.0 {
                let ratio = ((target_thumb_y - track.y) / usable_track).clamp(0.0, 1.0);
                self.scheme_list_scroll_top = (ratio * max_scroll).round() as usize;
            }
            offset
        };
        self.scheme_scrollbar_drag_offset = Some(grab_offset);
    }

    /// Update the color scheme list scroll position during a scrollbar drag gesture.
    pub fn drag_scheme_scrollbar_to(&mut self, current_y: f32) {
        let Some(grab_offset) = self.scheme_scrollbar_drag_offset else {
            return;
        };
        let total_items = builtin_color_schemes().len();
        if total_items <= 4 || self.scheme_scroll_track_rect.height <= 0.0 {
            return;
        }
        let track = self.scheme_scroll_track_rect;
        let thumb_h = (track.height * 4.0 / total_items as f32).clamp(16.0, track.height);
        let usable_track = track.height - thumb_h;
        let max_scroll = (total_items - 4) as f32;

        if usable_track > 0.0 && max_scroll > 0.0 {
            let target_thumb_y = current_y - grab_offset;
            let ratio = ((target_thumb_y - track.y) / usable_track).clamp(0.0, 1.0);
            self.scheme_list_scroll_top = (ratio * max_scroll).round() as usize;
        }
    }

    pub fn select_prev_scheme(&mut self) {
        if self.scheme_list_selected_row > 0 {
            self.scheme_list_selected_row -= 1;
            self.adjust_scheme_scroll_top();
            self.confirm_current_scheme();
        }
    }

    pub fn select_next_scheme(&mut self) {
        let total = builtin_color_schemes().len();
        if self.scheme_list_selected_row + 1 < total {
            self.scheme_list_selected_row += 1;
            self.adjust_scheme_scroll_top();
            self.confirm_current_scheme();
        }
    }

    pub fn confirm_current_scheme(&mut self) {
        let schemes = builtin_color_schemes();
        if let Some(s) = schemes.get(self.scheme_list_selected_row) {
            self.selected_scheme_id = s.id.to_string();
        }
    }

    pub fn select_prev_font(&mut self) {
        if !self.filtered_font_indices.is_empty() && self.font_list_selected_row > 0 {
            self.font_list_selected_row -= 1;
            self.adjust_scroll_top();
        }
    }

    pub fn select_next_font(&mut self) {
        if !self.filtered_font_indices.is_empty()
            && self.font_list_selected_row + 1 < self.filtered_font_indices.len()
        {
            self.font_list_selected_row += 1;
            self.adjust_scroll_top();
        }
    }

    pub fn confirm_current_font(&mut self) {
        if let Some(name) = self
            .filtered_font_indices
            .get(self.font_list_selected_row)
            .and_then(|&idx| self.available_fonts.get(idx))
        {
            self.selected_font = name.clone();
        }
    }

    pub fn step_font_size(&mut self, delta: f32) {
        let new_size = (self.font_size + delta).clamp(6.0, 72.0);
        self.font_size = new_size;
        self.font_size_field.text = format!("{:.1}", new_size);
        self.font_size_field.cursor_pos = self.font_size_field.text.len();
        self.font_size_field.selection = None;
    }

    pub fn to_settings(&self) -> (TerminalSettings, bool) {
        let settings = TerminalSettings {
            font: FontSettings {
                family: self.selected_font.clone(),
                size: self.font_size,
            },
            cursor: CursorSettings {
                style: self.cursor_style,
                blinking: self.cursor_blinking,
            },
            color_scheme: self.selected_scheme_id.clone(),
            bell: self.bell_mode,
        };
        (settings, self.wsl_translate_paths)
    }
}

/// Selector label value (spec §1-5).
pub fn option_as_meta_label(value: OptionAsMeta) -> &'static str {
    match value {
        OptionAsMeta::Off => "Off",
        OptionAsMeta::Left => "Left",
        OptionAsMeta::Both => "Both",
    }
}
