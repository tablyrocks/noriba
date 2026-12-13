//! View builder for the Terminal Settings modal.

use noriba_config::{OpenLinksIn, ThemeConcept, ThemeMode};
use noriba_gallery::primitives::{ModalButtonKind, Rect};
use noriba_gallery::tokens::Palette;
use noriba_gallery::widgets::ModalFrame;

use noriba_gallery::primitives::TextField;

use super::terminal_settings::{
    self, SettingsTab, TerminalSettingsState, VISIBLE_ROWS, scrollbar_thumb,
};
use crate::widget_id::WidgetId;
use crate::widget_tree::node::{
    ButtonView, ModalFormView, NetworkRowView, NetworkTabView, TerminalSettingsView, TextFieldView,
    ThemeTileView,
};

/// Height of one row of the Network tab's peer list, DIP (the gallery mockup's number).
const PEER_ROW_HEIGHT_DIP: f32 = 36.0;

/// A text field's view: its rect, text, caret and the state's focus.
fn field_view(field: &TextField, rect: Rect, focused: bool, widget_id: WidgetId) -> TextFieldView {
    TextFieldView {
        rect,
        text: field.text.clone(),
        cursor_pos: field.cursor_pos,
        selection: field.selection.clone(),
        focused,
        placeholder: field.placeholder.clone(),
        ime: field.ime.clone(),
        widget_id,
        masked: false,
        scroll_offset_dip: field.scroll_offset_dip,
    }
}

/// The Network tab (#375, spec 5.6). Positions match the gallery mockup
/// (`terminal_settings_network.rs`): the port block is laid out from the footer upwards.
fn network_tab_view(state: &mut TerminalSettingsState, rect: Rect) -> NetworkTabView {
    use terminal_settings::TerminalSettingsFocus as F;
    let x0 = rect.x + ModalFrame::BODY_PADDING_DIP;
    let body_w = rect.width - ModalFrame::BODY_PADDING_DIP * 2.0;
    let focus = state.focused_control;

    let list_rect = Rect::new(
        x0,
        rect.y + 104.0,
        body_w,
        VISIBLE_ROWS as f32 * PEER_ROW_HEIGHT_DIP + 8.0,
    );
    let total = state.network.peers.len();
    let scrollable = total > VISIBLE_ROWS;
    // The scrollbar takes the right edge; the rows and their ✕ make room for it.
    let gutter = if scrollable { 10.0 } else { 0.0 };
    let first = state.network.visible_range().start;
    let rows = state
        .network
        .visible_range()
        .enumerate()
        .map(|(i, idx)| {
            let top = list_rect.y + 4.0 + i as f32 * PEER_ROW_HEIGHT_DIP;
            let name = state.network.peers[idx].clone();
            NetworkRowView {
                rect: Rect::new(
                    list_rect.x + 3.0,
                    top,
                    list_rect.width - 6.0 - gutter,
                    PEER_ROW_HEIGHT_DIP,
                ),
                look: state.network.look(&name),
                name,
                selected: state.network.selected == Some(idx),
                remove_rect: Rect::new(
                    list_rect.right() - 8.0 - gutter - 24.0,
                    top + 6.0,
                    24.0,
                    24.0,
                ),
                remove_focused: focus == F::PeerRemove(idx as u8),
                remove_id: WidgetId::ModalNetworkPeerRemove(idx as u8),
            }
        })
        .collect();
    let track = Rect::new(
        list_rect.right() - 8.0,
        list_rect.y + 4.0,
        4.0,
        list_rect.height - 8.0,
    );
    state.network.scroll_track_rect = track;
    let (thumb_h, thumb_off) = scrollbar_thumb(track.height, total, first);
    let thumb = Rect::new(track.x, track.y + thumb_off, track.width, thumb_h);

    let field_y = list_rect.bottom() + 10.0;
    let add_w = 80.0;
    let field_rect = Rect::new(x0, field_y, body_w - add_w - 8.0, 28.0);
    state.network.field.rect = field_rect;
    let add_button = ButtonView {
        rect: Rect::new(x0 + body_w - add_w, field_y, add_w, 28.0),
        label: "Add".into(),
        kind: ModalButtonKind::Secondary,
        enabled: true,
        focused: focus == F::PeerAdd,
        widget_id: WidgetId::ModalNetworkPeerAdd,
    };

    let footer_top = rect.bottom() - ModalFrame::FOOTER_HEIGHT_DIP;
    let hint_y = footer_top - 8.0 - 16.0;
    let port_field_y = hint_y - 6.0 - 28.0;
    let port_field_rect = Rect::new(x0, port_field_y, 90.0, 28.0);
    state.network.port_field.rect = port_field_rect;

    NetworkTabView {
        heading_rect: Rect::new(x0, rect.y + 82.0, body_w, 16.0),
        list_rect,
        list_focused: focus == F::PeerList,
        rows,
        scrollable,
        scroll_track_rect: track,
        scroll_thumb_rect: thumb,
        field: field_view(
            &state.network.field,
            field_rect,
            focus == F::PeerField,
            WidgetId::ModalNetworkPeerField,
        ),
        add_button,
        error_rect: Rect::new(x0, field_y + 32.0, body_w, 16.0),
        error: state.network.error_text(),
        port_label_rect: Rect::new(x0, port_field_y - 20.0, body_w, 16.0),
        port_field: field_view(
            &state.network.port_field,
            port_field_rect,
            focus == F::LookupPort,
            WidgetId::ModalNetworkLookupPort,
        ),
        port_state_rect: Rect::new(x0 + 102.0, port_field_y + 6.0, body_w - 102.0, 16.0),
        port_state: state.network.port_look(),
        hint_rect: Rect::new(x0, hint_y, body_w, 16.0),
    }
}

/// Build the `ModalFormView` of the Settings modal. `rect` is the modal
/// frame rect. Every tab's rects are built; draw and hit test use only the
/// current tab's (v0.5.3).
pub(super) fn terminal_settings_view(
    state: &mut TerminalSettingsState,
    rect: Rect,
    title: String,
) -> ModalFormView {
    let x0 = rect.x + ModalFrame::BODY_PADDING_DIP;
    // 0. Tab strip (v0.5.3), below the title.
    let tabs = SettingsTab::ALL
        .into_iter()
        .map(|tab| {
            let selected = state.tab == tab;
            let (offset, width) = tab.strip_span();
            (
                Rect::new(x0 + offset, rect.y + 44.0, width, 28.0),
                tab.label(),
                selected,
                selected && state.focused_control == terminal_settings::TerminalSettingsFocus::Tabs,
                WidgetId::TerminalSettingsTab(tab),
            )
        })
        .collect();

    // Terminal tab
    // 1. Font section
    let mut cur_y = rect.y + 82.0;
    let font_badge_rect = Rect::new(x0 + 96.0, cur_y, 140.0, 20.0);

    cur_y += 24.0;
    let filter_rect = Rect::new(x0, cur_y, 300.0, 30.0);
    state.font_filter.rect = filter_rect;
    let size_rect = Rect::new(x0 + 320.0, cur_y, 60.0, 30.0);
    state.font_size_field.rect = size_rect;
    let minus_rect = Rect::new(x0 + 386.0, cur_y, 28.0, 30.0);
    let plus_rect = Rect::new(x0 + 418.0, cur_y, 28.0, 30.0);

    cur_y += 34.0;
    let list_rect = Rect::new(x0, cur_y, 300.0, 92.0);
    let row_h = 21.0;
    let mut candidate_rows = Vec::new();
    for i in 0..4 {
        let item_idx = state.font_list_scroll_top + i;
        if item_idx < state.filtered_font_indices.len() {
            let font_idx = state.filtered_font_indices[item_idx];
            if let Some(font_name) = state.available_fonts.get(font_idx) {
                let row_y = list_rect.y + 3.0 + i as f32 * (row_h + 1.0);
                let row_rect = Rect::new(list_rect.x + 3.0, row_y, list_rect.width - 16.0, row_h);
                let is_selected = item_idx == state.font_list_selected_row;
                candidate_rows.push((
                    row_rect,
                    font_name.clone(),
                    is_selected,
                    WidgetId::TerminalSettingsFontItem(item_idx),
                ));
            }
        }
    }

    let track_rect = Rect::new(
        list_rect.right() - 8.0,
        list_rect.y + 4.0,
        4.0,
        list_rect.height - 8.0,
    );
    state.scroll_track_rect = track_rect;
    let total_candidates = state.filtered_font_indices.len();
    let (thumb_h, thumb_y) = if total_candidates <= 4 {
        (track_rect.height, track_rect.y)
    } else {
        let h = (track_rect.height * 4.0 / total_candidates as f32).clamp(16.0, track_rect.height);
        let max_scroll = total_candidates - 4;
        let y = track_rect.y
            + (track_rect.height - h) * (state.font_list_scroll_top as f32 / max_scroll as f32);
        (h, y)
    };
    let thumb_rect = Rect::new(track_rect.x, thumb_y, 4.0, thumb_h);

    // 2. Cursor section
    cur_y = rect.y + 244.0;
    cur_y += 20.0;
    let cursor_styles_raw = [
        ("Block", noriba_config::SerdeCursorStyle::Block),
        ("Underscore", noriba_config::SerdeCursorStyle::Underscore),
        ("Bar", noriba_config::SerdeCursorStyle::Bar),
    ];
    let mut cursor_styles = Vec::new();
    for (i, (label, style)) in cursor_styles_raw.into_iter().enumerate() {
        let btn_rect = Rect::new(x0 + i as f32 * 84.0, cur_y, 80.0, 28.0);
        let is_active = state.cursor_style == style;
        let is_focused =
            state.focused_control == terminal_settings::TerminalSettingsFocus::CursorStyle(i as u8);
        cursor_styles.push((
            btn_rect,
            label,
            is_active,
            is_focused,
            WidgetId::TerminalSettingsCursorStyle(i as u8),
        ));
    }

    let blink_rect = Rect::new(x0 + 3.0 * 84.0 + 16.0, cur_y, 116.0, 28.0);
    let blink_label = if state.cursor_blinking {
        "Blinking: ON".to_string()
    } else {
        "Blinking: OFF".to_string()
    };
    let blink_focused =
        state.focused_control == terminal_settings::TerminalSettingsFocus::CursorBlink;
    let cursor_blink = (
        blink_rect,
        blink_label,
        state.cursor_blinking,
        blink_focused,
        WidgetId::TerminalSettingsCursorBlink,
    );

    // 3. Color scheme section
    cur_y = rect.y + 302.0;
    cur_y += 20.0;
    let schemes = noriba_config::color_scheme::builtin_color_schemes();
    let scheme_list_rect = Rect::new(x0, cur_y, 300.0, 92.0);
    let row_h = 21.0;
    let mut scheme_rows = Vec::new();
    for i in 0..4 {
        let item_idx = state.scheme_list_scroll_top + i;
        if item_idx < schemes.len() {
            let s = &schemes[item_idx];
            let row_y = scheme_list_rect.y + 3.0 + i as f32 * (row_h + 1.0);
            let row_rect = Rect::new(
                scheme_list_rect.x + 3.0,
                row_y,
                scheme_list_rect.width - 16.0,
                row_h,
            );
            let is_selected = item_idx == state.scheme_list_selected_row;
            let dots = [
                noriba_gallery::tokens::Rgb::new(
                    s.preview_dots[0].0,
                    s.preview_dots[0].1,
                    s.preview_dots[0].2,
                ),
                noriba_gallery::tokens::Rgb::new(
                    s.preview_dots[1].0,
                    s.preview_dots[1].1,
                    s.preview_dots[1].2,
                ),
                noriba_gallery::tokens::Rgb::new(
                    s.preview_dots[2].0,
                    s.preview_dots[2].1,
                    s.preview_dots[2].2,
                ),
            ];
            scheme_rows.push((
                row_rect,
                s.display_name,
                dots,
                is_selected,
                WidgetId::TerminalSettingsColorSchemeItem(item_idx),
            ));
        }
    }

    let scheme_track_rect = Rect::new(
        scheme_list_rect.right() - 8.0,
        scheme_list_rect.y + 4.0,
        4.0,
        scheme_list_rect.height - 8.0,
    );
    state.scheme_scroll_track_rect = scheme_track_rect;
    let total_schemes = schemes.len();
    let (scheme_thumb_h, scheme_thumb_y) = if total_schemes <= 4 {
        (scheme_track_rect.height, scheme_track_rect.y)
    } else {
        let h = (scheme_track_rect.height * 4.0 / total_schemes as f32)
            .clamp(16.0, scheme_track_rect.height);
        let max_scroll = total_schemes - 4;
        let y = scheme_track_rect.y
            + (scheme_track_rect.height - h)
                * (state.scheme_list_scroll_top as f32 / max_scroll as f32);
        (h, y)
    };
    let scheme_thumb_rect = Rect::new(scheme_track_rect.x, scheme_thumb_y, 4.0, scheme_thumb_h);

    let scheme_preview_box_rect = Rect::new(x0 + 320.0, cur_y, 180.0, 92.0);
    let active_scheme = noriba_config::color_scheme::find_color_scheme(&state.selected_scheme_id)
        .unwrap_or(&schemes[0]);
    let mut scheme_preview_palette = [noriba_gallery::tokens::Rgb::new(0, 0, 0); 16];
    for (idx, p) in active_scheme.palette.iter().enumerate() {
        scheme_preview_palette[idx] = noriba_gallery::tokens::Rgb::new(p.0, p.1, p.2);
    }
    let scheme_preview_bg = noriba_gallery::tokens::Rgb::new(
        active_scheme.default_bg.0,
        active_scheme.default_bg.1,
        active_scheme.default_bg.2,
    );
    let scheme_preview_fg = noriba_gallery::tokens::Rgb::new(
        active_scheme.default_fg.0,
        active_scheme.default_fg.1,
        active_scheme.default_fg.2,
    );
    let scheme_list_focused =
        state.focused_control == terminal_settings::TerminalSettingsFocus::ColorSchemeList;

    // 4. Bottom-left panel (Drag & Drop on Windows, Keyboard on macOS)
    cur_y = rect.y + 422.0;
    cur_y += 20.0;
    let bottom_left_rect = Rect::new(x0, cur_y, 230.0, 28.0);
    let (bottom_left_heading, bottom_left) = match state.bottom_left {
        terminal_settings::BottomLeftPanel::WslTranslatePaths => {
            let label = if state.wsl_translate_paths {
                "WSL Path Translation: Enabled".to_string()
            } else {
                "WSL Path Translation: Disabled".to_string()
            };
            (
                "Drag & Drop",
                (
                    bottom_left_rect,
                    label,
                    state.wsl_translate_paths,
                    state.focused_control
                        == terminal_settings::TerminalSettingsFocus::WslTranslatePaths,
                    WidgetId::TerminalSettingsWslDrop,
                ),
            )
        }
        terminal_settings::BottomLeftPanel::OptionAsMeta => (
            "Keyboard",
            (
                bottom_left_rect,
                format!(
                    "Option as Meta: {}",
                    terminal_settings::option_as_meta_label(state.option_as_meta)
                ),
                state.option_as_meta != noriba_config::OptionAsMeta::Off,
                state.focused_control == terminal_settings::TerminalSettingsFocus::OptionAsMeta,
                WidgetId::TerminalSettingsOptionAsMeta,
            ),
        ),
    };

    // 4b. Clipboard row (v0.4.15): two toggles on both OSes,
    // 60 DIP below the bottom-left row.
    let clipboard_y = cur_y + 60.0;
    let toggle_label =
        |name: &str, on: bool| format!("{name}: {}", if on { "Enabled" } else { "Disabled" });
    let copy_on_select = (
        Rect::new(x0, clipboard_y, 230.0, 28.0),
        toggle_label("Copy on Select", state.copy_on_select),
        state.copy_on_select,
        state.focused_control == terminal_settings::TerminalSettingsFocus::CopyOnSelect,
        WidgetId::TerminalSettingsCopyOnSelect,
    );
    let right_click_paste = (
        Rect::new(x0 + 250.0, clipboard_y, 230.0, 28.0),
        toggle_label("Right-Click Paste", state.right_click_paste),
        state.right_click_paste,
        state.focused_control == terminal_settings::TerminalSettingsFocus::RightClickPaste,
        WidgetId::TerminalSettingsRightClickPaste,
    );

    // Web Browser tab (#169)
    let switch_focused =
        state.focused_control == terminal_settings::TerminalSettingsFocus::OpenLinksIn;
    let open_links_in = [
        (0.0_f32, OpenLinksIn::Noriba, "noriba's browser"),
        (1.0, OpenLinksIn::System, "System browser"),
    ]
    .map(|(i, choice, label)| {
        let selected = state.open_links_in == choice;
        (
            Rect::new(x0 + i * 148.0, rect.y + 102.0, 144.0, 28.0),
            label.to_string(),
            selected,
            selected && switch_focused,
            WidgetId::TerminalSettingsOpenLinksIn(choice),
        )
    });
    let clear_browser_data = (
        Rect::new(x0, rect.y + 202.0, 180.0, 28.0),
        "Clear browser data...".to_string(),
        false,
        state.focused_control == terminal_settings::TerminalSettingsFocus::ClearBrowserData,
        WidgetId::TerminalSettingsClearBrowserData,
    );

    // Appearance tab
    let theme_modes = [
        (ThemeMode::Light, "\u{2600} Light"),
        (ThemeMode::Dark, "\u{263E} Dark"),
        (ThemeMode::System, "\u{1F4BB} System"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (mode, label))| {
        let selected = state.app_theme.mode == mode;
        (
            Rect::new(x0 + i as f32 * 116.0, rect.y + 102.0, 112.0, 28.0),
            label,
            selected,
            state.focused_control == terminal_settings::TerminalSettingsFocus::ThemeMode
                && selected,
            WidgetId::TerminalSettingsThemeMode(mode),
        )
    })
    .collect();
    let theme_tiles = ThemeConcept::ALL
        .into_iter()
        .enumerate()
        .map(|(i, concept)| {
            let concrete = state.app_theme.mode.resolve(state.os_apps_use_dark);
            let p = Palette::for_concrete_theme(concept, concrete);
            let selected = concept == state.app_theme.concept;
            ThemeTileView {
                rect: Rect::new(
                    x0 + (i % 4) as f32 * 128.0,
                    rect.y + 146.0 + (i / 4) as f32 * 88.0,
                    116.0,
                    76.0,
                ),
                name: concept.display_name(),
                strip: [p.canvas, p.primary, p.secondary, p.terminal_bg],
                selected,
                focused: selected
                    && state.focused_control
                        == terminal_settings::TerminalSettingsFocus::ThemeTiles,
                widget_id: WidgetId::TerminalSettingsThemeTile(concept),
            }
        })
        .collect();

    // Notifications tab
    // 1. Bell Notification
    let bell_rect = Rect::new(x0, rect.y + 102.0, 230.0, 28.0);
    let bell_mode_str = match state.bell_mode {
        noriba_config::BellStyle::All => "All",
        noriba_config::BellStyle::Audible => "Audible",
        noriba_config::BellStyle::Visual => "Visual",
        noriba_config::BellStyle::Off => "Off",
    };
    let bell_label = format!("Bell Notification: {bell_mode_str}");
    let bell_active = state.bell_mode != noriba_config::BellStyle::Off;
    let bell_focused = state.focused_control == terminal_settings::TerminalSettingsFocus::BellMode;
    let bell_mode = (
        bell_rect,
        bell_label,
        bell_active,
        bell_focused,
        WidgetId::TerminalSettingsBellMode,
    );

    // 2. OS notifications row (v0.5.2), 60 DIP below the Bell row.
    let os_y = bell_rect.y + 60.0;
    let os_notifications = (
        Rect::new(x0, os_y, 230.0, 28.0),
        toggle_label("OS Notifications", state.os_notifications),
        state.os_notifications,
        state.focused_control == terminal_settings::TerminalSettingsFocus::OsNotifications,
        WidgetId::TerminalSettingsOsNotifications,
    );
    let hide_message = (
        Rect::new(x0 + 250.0, os_y, 230.0, 28.0),
        toggle_label("Hide Message", state.hide_message),
        state.hide_message,
        state.focused_control == terminal_settings::TerminalSettingsFocus::HideMessage,
        WidgetId::TerminalSettingsHideMessage,
    );
    let os_notify_hint = state
        .os_notify_hint
        .map(|h| (Rect::new(x0, os_y + 34.0, 480.0, 16.0), h.to_string()));

    // Network tab (#375)
    let network = network_tab_view(state, rect);

    // 5. Footer buttons
    let footer_y = rect.y + rect.height - ModalFrame::FOOTER_HEIGHT_DIP
        + (ModalFrame::FOOTER_HEIGHT_DIP - 32.0) / 2.0;
    let save_rect = Rect::new(rect.x + rect.width - 20.0 - 96.0, footer_y, 96.0, 32.0);
    let cancel_rect = Rect::new(save_rect.x - 8.0 - 96.0, footer_y, 96.0, 32.0);
    let cancel_button = ButtonView {
        rect: cancel_rect,
        label: "Cancel".into(),
        kind: ModalButtonKind::Secondary,
        enabled: true,
        focused: state.focused_control == terminal_settings::TerminalSettingsFocus::Cancel,
        widget_id: WidgetId::TerminalSettingsCancel,
    };
    let save_button = ButtonView {
        rect: save_rect,
        label: "Save".into(),
        kind: ModalButtonKind::Primary,
        // An invalid lookup port disables Save, from every tab (#375).
        enabled: state.network_save_allowed(),
        focused: state.focused_control == terminal_settings::TerminalSettingsFocus::Save,
        widget_id: WidgetId::TerminalSettingsSave,
    };

    ModalFormView::TerminalSettings(Box::new(TerminalSettingsView {
        title,
        tab: state.tab,
        tabs,
        theme_modes,
        theme_tiles,
        selected_font: state.selected_font.clone(),
        font_badge_rect,
        font_filter: TextFieldView {
            rect: filter_rect,
            text: state.font_filter.text.clone(),
            cursor_pos: state.font_filter.cursor_pos,
            selection: state.font_filter.selection.clone(),
            focused: state.focused_control == terminal_settings::TerminalSettingsFocus::FontFilter,
            placeholder: state.font_filter.placeholder.clone(),
            ime: state.font_filter.ime.clone(),
            widget_id: WidgetId::TerminalSettingsFontFilter,
            masked: false,
            scroll_offset_dip: state.font_filter.scroll_offset_dip,
        },
        font_size: TextFieldView {
            rect: size_rect,
            text: state.font_size_field.text.clone(),
            cursor_pos: state.font_size_field.cursor_pos,
            selection: state.font_size_field.selection.clone(),
            focused: state.focused_control
                == terminal_settings::TerminalSettingsFocus::FontSizeField,
            placeholder: state.font_size_field.placeholder.clone(),
            ime: state.font_size_field.ime.clone(),
            widget_id: WidgetId::TerminalSettingsFontSizeField,
            masked: false,
            scroll_offset_dip: state.font_size_field.scroll_offset_dip,
        },
        size_minus_rect: minus_rect,
        size_minus_focused: state.focused_control
            == terminal_settings::TerminalSettingsFocus::FontSizeMinus,
        size_plus_rect: plus_rect,
        size_plus_focused: state.focused_control
            == terminal_settings::TerminalSettingsFocus::FontSizePlus,
        candidate_list_rect: list_rect,
        candidate_rows,
        scroll_track_rect: track_rect,
        scroll_thumb_rect: thumb_rect,
        cursor_styles,
        cursor_blink,
        scheme_list_rect,
        scheme_rows,
        scheme_scroll_track_rect: scheme_track_rect,
        scheme_scroll_thumb_rect: scheme_thumb_rect,
        scheme_list_focused,
        scheme_preview_box_rect,
        scheme_preview_palette,
        scheme_preview_bg,
        scheme_preview_fg,
        bottom_left_heading,
        bottom_left,
        bell_mode,
        copy_on_select,
        right_click_paste,
        open_links_in,
        clear_browser_data,
        os_notifications,
        hide_message,
        hide_message_enabled: state.os_notifications,
        os_notify_hint,
        network,
        cancel_button,
        save_button,
    }))
}
