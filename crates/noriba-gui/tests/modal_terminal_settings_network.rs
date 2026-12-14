//! #375 Task 13: the Settings modal's Network tab (spec 5.6): the state of the
//! named-peer list, its focus order, the keys, the 8-row scrolling frame and
//! what Save commits. OS-neutral and hermetic (no settings file, no network).

use std::sync::Arc;

use noriba_config::network::{DEFAULT_LOOKUP_PORT, MAX_PEERS, NetworkSettings, PeerNameError};
use noriba_config::settings::TerminalSettings;
use noriba_gallery::primitives::{CaretMetrics, KeyMods, Rect};
use noriba_gui::app::App;
use noriba_gui::shortcut::ShortcutScheme;
use noriba_gui::state::modal::terminal_settings::{
    NetworkTabState, SettingsTab, TerminalSettingsFocus as F, TerminalSettingsState,
};
use noriba_gui::state::modal::{Modal, ModalForm, ModalKeyAction};
use noriba_gui::widget_id::WidgetId;
use noriba_gui::widget_tree::node::ModalFormView;

const VK_RETURN: u32 = 0x0D;
const VK_TAB: u32 = 0x09;
const VK_SPACE: u32 = 0x20;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_BACK: u32 = 0x08;
const VK_DELETE: u32 = 0x2E;

fn sample_fonts() -> Arc<Vec<String>> {
    Arc::new(vec!["Cascadia Mono".into(), "Consolas".into()])
}

fn names(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("pc-{i}")).collect()
}

fn network(peers: Vec<String>) -> NetworkSettings {
    NetworkSettings {
        peers,
        lookup_port: DEFAULT_LOOKUP_PORT,
    }
}

/// A Settings state on the Network tab holding `peers` (all saved).
fn state_with(peers: Vec<String>) -> TerminalSettingsState {
    let mut s = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts())
        .with_network(network(peers));
    s.set_tab(SettingsTab::Network);
    s
}

fn press(s: &mut TerminalSettingsState, vk: u32) -> ModalKeyAction {
    s.handle_key(vk, KeyMods::default(), None)
}

fn type_text(s: &mut TerminalSettingsState, text: &str) {
    for c in text.chars() {
        s.handle_key(0, KeyMods::default(), Some(c));
    }
}

/// Moves the focus to `target` with Tab, failing when it is not on the tab.
fn focus(s: &mut TerminalSettingsState, target: F) {
    for _ in 0..s.focus_order().len() {
        if s.focused_control == target {
            return;
        }
        s.focus_next();
    }
    panic!("{target:?} is not reachable by Tab");
}

fn is_ignore(a: ModalKeyAction) -> bool {
    matches!(a, ModalKeyAction::Ignore)
}

#[test]
fn network_is_the_fifth_tab_and_wraps_both_ways() {
    assert_eq!(
        SettingsTab::ALL,
        [
            SettingsTab::Terminal,
            SettingsTab::Appearance,
            SettingsTab::Notifications,
            SettingsTab::WebBrowser,
            SettingsTab::Network,
        ]
    );
    assert_eq!(SettingsTab::Network.label(), "Network");
    assert_eq!(SettingsTab::WebBrowser.next(), SettingsTab::Network);
    assert_eq!(SettingsTab::Network.next(), SettingsTab::Terminal);
    assert_eq!(SettingsTab::Terminal.prev(), SettingsTab::Network);
}

#[test]
fn left_and_right_on_the_strip_reach_network_and_wrap() {
    let mut s = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts());
    s.focused_control = F::Tabs;
    press(&mut s, VK_LEFT);
    assert_eq!(
        s.tab,
        SettingsTab::Network,
        "Left from Terminal wraps to Network"
    );
    assert_eq!(s.focused_control, F::Tabs);
    press(&mut s, VK_RIGHT);
    assert_eq!(
        s.tab,
        SettingsTab::Terminal,
        "Right from Network wraps to Terminal"
    );
    for _ in 0..4 {
        press(&mut s, VK_RIGHT);
    }
    assert_eq!(s.tab, SettingsTab::Network);
}

#[test]
fn the_five_tab_labels_fit_the_540_wide_modal_without_overlap() {
    let mut modal = Modal::terminal_settings(&TerminalSettings::default(), false, sample_fonts());
    let (w, h) = modal.desired_size();
    assert_eq!(w, 540.0);
    let frame = Rect::new(0.0, 0.0, w, h);
    let ModalFormView::TerminalSettings(view) = modal.build_form_view(&[], frame) else {
        panic!("TerminalSettings view expected");
    };
    let labels: Vec<&str> = view.tabs.iter().map(|t| t.1).collect();
    assert_eq!(
        labels,
        [
            "Terminal",
            "Appearance",
            "Notifications",
            "Web Browser",
            "Network"
        ]
    );
    let rects: Vec<Rect> = view.tabs.iter().map(|t| t.0).collect();
    for pair in rects.windows(2) {
        assert!(
            pair[0].right() <= pair[1].x,
            "{:?} overlaps {:?}",
            pair[0],
            pair[1]
        );
    }
    // The body is 20 DIP in from each side.
    let last = rects.last().unwrap();
    assert!(
        last.right() <= w - 20.0,
        "the strip leaves the body: {last:?}"
    );
    assert!(rects[0].x >= 20.0);
}

#[test]
fn tab_order_on_the_network_tab_and_back() {
    let mut s = state_with(names(2));
    assert_eq!(s.focused_control, F::Tabs, "set_tab focuses the strip");
    assert_eq!(
        s.focus_order(),
        vec![
            F::Tabs,
            F::PeerList,
            F::PeerRemove(0),
            F::PeerField,
            F::PeerAdd,
            F::LookupPort,
            F::Cancel,
            F::Save,
        ]
    );
    for expected in [F::PeerList, F::PeerRemove(0), F::PeerField, F::PeerAdd] {
        s.focus_next();
        assert_eq!(s.focused_control, expected);
    }
    assert!(!s.network.field.focused, "the field is not focused on Add");
    for expected in [
        F::PeerField,
        F::PeerRemove(0),
        F::PeerList,
        F::Tabs,
        F::Save,
    ] {
        s.focus_prev();
        assert_eq!(s.focused_control, expected);
    }
}

#[test]
fn an_empty_list_has_no_list_or_remove_stop() {
    let s = state_with(Vec::new());
    assert_eq!(
        s.focus_order(),
        vec![
            F::Tabs,
            F::PeerField,
            F::PeerAdd,
            F::LookupPort,
            F::Cancel,
            F::Save
        ]
    );
}

#[test]
fn the_remove_stop_follows_the_selected_row() {
    let mut s = state_with(names(3));
    focus(&mut s, F::PeerList);
    press(&mut s, VK_DOWN);
    press(&mut s, VK_DOWN);
    assert_eq!(s.network.selected, Some(2));
    s.focus_next();
    assert_eq!(s.focused_control, F::PeerRemove(2));
    assert_eq!(s.focused_widget_id(), WidgetId::ModalNetworkPeerRemove(2));
}

#[test]
fn the_focus_stops_map_to_widget_ids() {
    let mut s = state_with(names(1));
    focus(&mut s, F::PeerList);
    assert_eq!(s.focused_widget_id(), WidgetId::ModalNetworkPeerList);
    focus(&mut s, F::PeerField);
    assert_eq!(s.focused_widget_id(), WidgetId::ModalNetworkPeerField);
    assert!(s.network.field.focused);
    focus(&mut s, F::PeerAdd);
    assert_eq!(s.focused_widget_id(), WidgetId::ModalNetworkPeerAdd);
    focus(&mut s, F::LookupPort);
    assert_eq!(s.focused_widget_id(), WidgetId::ModalNetworkLookupPort);
    assert!(s.network.port_field.focused);
    assert!(!s.network.field.focused, "only one field has the caret");
}

#[test]
fn enter_in_the_field_adds_the_name_and_clears_it() {
    let mut s = state_with(Vec::new());
    focus(&mut s, F::PeerField);
    type_text(&mut s, "Home-PC");
    assert!(
        is_ignore(press(&mut s, VK_RETURN)),
        "Enter adds, it does not save"
    );
    assert_eq!(
        s.network.peers,
        ["home-pc"],
        "normalized by validate_peer_name"
    );
    assert_eq!(s.network.field.text, "");
    assert_eq!(s.network.error, None);
    assert_eq!(s.focused_control, F::PeerField);
}

#[test]
fn the_add_button_adds_with_enter_or_space() {
    let mut s = state_with(Vec::new());
    focus(&mut s, F::PeerField);
    type_text(&mut s, "a-box");
    focus(&mut s, F::PeerAdd);
    press(&mut s, VK_SPACE);
    assert_eq!(s.network.peers, ["a-box"]);
    focus(&mut s, F::PeerField);
    type_text(&mut s, "100.120.19.84");
    focus(&mut s, F::PeerAdd);
    press(&mut s, VK_RETURN);
    assert_eq!(s.network.peers, ["a-box", "100.120.19.84"]);
}

#[test]
fn a_bad_name_shows_the_error_keeps_the_text_and_adds_nothing() {
    let mut s = state_with(names(1));
    focus(&mut s, F::PeerField);
    type_text(&mut s, "bad name");
    press(&mut s, VK_RETURN);
    assert_eq!(s.network.peers, names(1));
    assert_eq!(s.network.field.text, "bad name");
    assert_eq!(s.network.error, Some(PeerNameError::BadLabel));
    // Editing the text clears the old complaint.
    press(&mut s, VK_BACK);
    assert_eq!(s.network.error, None);
}

#[test]
fn an_ipv6_literal_and_an_empty_field_are_refused_with_their_reasons() {
    let mut s = state_with(Vec::new());
    focus(&mut s, F::PeerField);
    press(&mut s, VK_RETURN);
    assert_eq!(s.network.error, Some(PeerNameError::Empty));
    type_text(&mut s, "fe80::1");
    press(&mut s, VK_RETURN);
    assert_eq!(s.network.error, Some(PeerNameError::Ipv6));
    assert!(s.network.peers.is_empty());
}

#[test]
fn a_duplicate_name_is_refused_with_an_error_ignoring_case() {
    let mut s = state_with(vec!["home-pc".into()]);
    focus(&mut s, F::PeerField);
    type_text(&mut s, "HOME-PC");
    press(&mut s, VK_RETURN);
    assert_eq!(s.network.peers, ["home-pc"]);
    assert_eq!(s.network.error, Some(PeerNameError::Duplicate));
    assert_eq!(
        s.network.field.text, "HOME-PC",
        "the text stays to be corrected"
    );
}

#[test]
fn the_33rd_name_is_refused() {
    let mut s = state_with(names(MAX_PEERS));
    focus(&mut s, F::PeerField);
    type_text(&mut s, "one-more");
    press(&mut s, VK_RETURN);
    assert_eq!(s.network.peers.len(), MAX_PEERS);
    assert_eq!(s.network.error, Some(PeerNameError::TooMany));
}

#[test]
fn delete_on_the_selected_row_removes_it() {
    let mut s = state_with(names(3));
    focus(&mut s, F::PeerList);
    press(&mut s, VK_DOWN);
    assert_eq!(s.network.selected, Some(1));
    press(&mut s, VK_DELETE);
    assert_eq!(s.network.peers, ["pc-0", "pc-2"]);
    assert_eq!(s.network.selected, Some(1), "the next row is selected");
    press(&mut s, VK_DELETE);
    assert_eq!(s.network.peers, ["pc-0"]);
    assert_eq!(
        s.network.selected,
        Some(0),
        "the selection stays in the list"
    );
    press(&mut s, VK_DELETE);
    assert!(s.network.peers.is_empty());
    assert_eq!(s.network.selected, None);
}

#[test]
fn activating_the_x_removes_the_selected_row_and_moves_on_when_none_is_left() {
    let mut s = state_with(names(2));
    focus(&mut s, F::PeerRemove(0));
    press(&mut s, VK_RETURN);
    assert_eq!(s.network.peers, ["pc-1"]);
    assert_eq!(s.focused_control, F::PeerRemove(0));
    press(&mut s, VK_SPACE);
    assert!(s.network.peers.is_empty());
    assert_eq!(
        s.focused_control,
        F::PeerField,
        "the remove stop disappears with the last row"
    );
}

#[test]
fn clicking_the_x_of_a_row_removes_that_row() {
    let mut s = state_with(names(3));
    s.handle_click(WidgetId::ModalNetworkPeerRemove(1));
    assert_eq!(s.network.peers, ["pc-0", "pc-2"]);
    s.handle_click(WidgetId::ModalNetworkPeerRemove(9)); // out of range
    assert_eq!(s.network.peers, ["pc-0", "pc-2"]);
}

#[test]
fn clicking_add_adds_the_fields_text() {
    let mut s = state_with(Vec::new());
    s.network.field.text = "box.example".into();
    s.handle_click(WidgetId::ModalNetworkPeerAdd);
    assert_eq!(s.network.peers, ["box.example"]);
}

#[test]
fn removing_a_name_does_not_make_it_unsaved_but_a_new_one_is() {
    let mut s = state_with(vec!["old".into()]);
    focus(&mut s, F::PeerField);
    type_text(&mut s, "new");
    press(&mut s, VK_RETURN);
    assert_eq!(s.network.saved, ["old"]);
    assert_eq!(s.network.peers, ["old", "new"]);
    assert!(s.network.is_saved("old"));
    assert!(!s.network.is_saved("new"), "the row shows Not saved");
}

// --- the lookup port and Save ---

#[test]
fn the_port_field_starts_with_the_stored_port() {
    let s = TerminalSettingsState::new(&TerminalSettings::default(), false, sample_fonts())
        .with_network(NetworkSettings {
            peers: Vec::new(),
            lookup_port: 47200,
        });
    assert_eq!(s.network.port_field.text, "47200");
    assert_eq!(s.network.port(), Some(47200));
}

#[test]
fn a_port_of_80_disables_save() {
    let mut s = state_with(Vec::new());
    focus(&mut s, F::LookupPort);
    for _ in 0..5 {
        press(&mut s, VK_BACK);
    }
    type_text(&mut s, "80");
    assert_eq!(s.network.port(), None, "80 is a privileged port");
    assert!(!s.network_save_allowed());
    focus(&mut s, F::Save);
    assert!(is_ignore(press(&mut s, VK_RETURN)), "Save does nothing");
    // Enter in the port field and in the other fields does not save either.
    focus(&mut s, F::LookupPort);
    assert!(is_ignore(press(&mut s, VK_RETURN)));
    s.set_tab(SettingsTab::Terminal);
    s.focused_control = F::FontFilter;
    assert!(is_ignore(press(&mut s, VK_RETURN)));
}

#[test]
fn a_valid_port_lets_save_through_with_the_edited_network() {
    let mut s = state_with(vec!["box".into()]);
    focus(&mut s, F::LookupPort);
    for _ in 0..5 {
        press(&mut s, VK_BACK);
    }
    type_text(&mut s, "47123");
    assert_eq!(s.network.port(), Some(47123));
    focus(&mut s, F::Save);
    assert!(matches!(
        press(&mut s, VK_RETURN),
        ModalKeyAction::TerminalSettingsConfirm(_, _)
    ));
    assert_eq!(
        s.network_to_commit(),
        Some(NetworkSettings {
            peers: vec!["box".into()],
            lookup_port: 47123,
        })
    );
}

#[test]
fn the_port_field_takes_only_five_digits() {
    let mut s = state_with(Vec::new());
    focus(&mut s, F::LookupPort);
    for _ in 0..5 {
        press(&mut s, VK_BACK);
    }
    type_text(&mut s, "4a7-1x00999");
    assert_eq!(
        s.network.port_field.text, "47100",
        "letters dropped, five digits kept"
    );
}

#[test]
fn an_empty_or_oversized_port_is_invalid() {
    let mut n = NetworkTabState::new(&NetworkSettings::default());
    n.port_field.text = String::new();
    assert_eq!(n.port(), None);
    n.port_field.text = "70000".into();
    assert_eq!(n.port(), None);
    n.port_field.text = "1023".into();
    assert_eq!(n.port(), None);
    n.port_field.text = " 1024 ".into();
    assert_eq!(n.port(), Some(1024));
}

// --- the 8-row scrolling frame (spec v4) ---

#[test]
fn with_12_names_the_list_keeps_8_visible_rows() {
    let n = NetworkTabState::new(&network(names(12)));
    assert_eq!(n.visible_range(), 0..8);
    assert_eq!(n.max_scroll(), 4);
    let few = NetworkTabState::new(&network(names(3)));
    assert_eq!(few.visible_range(), 0..3, "no scrolling below 8 names");
    assert_eq!(few.max_scroll(), 0);
}

#[test]
fn selecting_row_10_by_keyboard_scrolls_it_into_view() {
    let mut s = state_with(names(12));
    focus(&mut s, F::PeerList);
    for _ in 0..10 {
        press(&mut s, VK_DOWN);
    }
    assert_eq!(s.network.selected, Some(10));
    let range = s.network.visible_range();
    assert!(range.contains(&10), "row 10 is visible in {range:?}");
    assert_eq!(range.len(), 8);
    assert_eq!(s.network.scroll_top, 3, "scrolled the least that shows it");
    // Back up: the row above the window pulls the window up.
    for _ in 0..9 {
        press(&mut s, VK_UP);
    }
    assert_eq!(s.network.selected, Some(1));
    assert_eq!(s.network.scroll_top, 1);
    press(&mut s, VK_UP);
    press(&mut s, VK_UP);
    assert_eq!(s.network.selected, Some(0), "Up stops at the first row");
    assert_eq!(s.network.scroll_top, 0);
}

#[test]
fn down_stops_at_the_last_row() {
    let mut s = state_with(names(12));
    focus(&mut s, F::PeerList);
    for _ in 0..30 {
        press(&mut s, VK_DOWN);
    }
    assert_eq!(s.network.selected, Some(11));
    assert_eq!(s.network.scroll_top, 4);
}

#[test]
fn the_scroll_offset_clamps_at_both_ends() {
    let mut n = NetworkTabState::new(&network(names(12)));
    n.scroll_by(-5);
    assert_eq!(n.scroll_top, 0, "the top clamps");
    n.scroll_by(2);
    assert_eq!(n.scroll_top, 2);
    n.scroll_by(100);
    assert_eq!(n.scroll_top, 4, "the bottom clamps at len - 8");
    n.scroll_by(-1);
    assert_eq!(n.scroll_top, 3);
    // The wheel does not move the selection.
    assert_eq!(n.selected, None);
}

#[test]
fn removing_rows_reclamps_the_scroll_offset() {
    let mut s = state_with(names(12));
    s.network.scroll_by(100);
    assert_eq!(s.network.scroll_top, 4);
    for _ in 0..3 {
        s.network.remove(0);
    }
    assert_eq!(s.network.peers.len(), 9);
    assert_eq!(s.network.scroll_top, 1, "max scroll is 9 - 8");
    for _ in 0..2 {
        s.network.remove(0);
    }
    assert_eq!(s.network.scroll_top, 0, "7 names fit the frame");
}

#[test]
fn adding_a_name_beyond_the_frame_keeps_the_offset_valid() {
    let mut s = state_with(names(8));
    focus(&mut s, F::PeerField);
    type_text(&mut s, "ninth");
    press(&mut s, VK_RETURN);
    assert_eq!(s.network.peers.len(), 9);
    assert!(s.network.scroll_top <= s.network.max_scroll());
}

// --- paste, scroll and caret fixes from the whole-branch review ---

const VK_V: u32 = 0x56;

fn ctrl() -> KeyMods {
    KeyMods {
        ctrl: true,
        ..KeyMods::default()
    }
}

/// Primary+V on `s` under the Windows scheme.
fn paste_chord(s: &mut TerminalSettingsState) -> ModalKeyAction {
    s.handle_key_with(VK_V, ctrl(), None, ShortcutScheme::Windows)
}

struct Mono;

impl CaretMetrics for Mono {
    fn char_advance_dip(&self, _ch: char) -> f32 {
        8.0
    }
    fn line_height_dip(&self) -> f32 {
        16.0
    }
}

#[test]
fn the_paste_chord_in_the_name_and_port_fields_asks_for_a_paste() {
    let mut s = state_with(vec![]);
    focus(&mut s, F::PeerField);
    assert!(matches!(paste_chord(&mut s), ModalKeyAction::TextPaste));
    focus(&mut s, F::LookupPort);
    assert!(matches!(paste_chord(&mut s), ModalKeyAction::TextPaste));
    // The Mac scheme's chord is Cmd+V, and a bare V is a letter, not a paste.
    let cmd = KeyMods {
        cmd: true,
        ..KeyMods::default()
    };
    let mac = s.handle_key_with(VK_V, cmd, None, ShortcutScheme::Mac);
    assert!(matches!(mac, ModalKeyAction::TextPaste));
    assert!(is_ignore(s.handle_key_with(
        VK_V,
        KeyMods::default(),
        None,
        ShortcutScheme::Windows
    )));
}

#[test]
fn a_paste_goes_into_the_name_field() {
    let mut s = state_with(vec![]);
    focus(&mut s, F::PeerField);
    s.paste_text("home-pc.tail1234.ts.net");
    assert_eq!(s.network.field.text, "home-pc.tail1234.ts.net");
    // The first line only, control characters dropped.
    s.network.field.text.clear();
    s.network.field.cursor_pos = 0;
    s.paste_text("first.example\r\nsecond.example\n");
    assert_eq!(s.network.field.text, "first.example");
    s.network.field.text.clear();
    s.network.field.cursor_pos = 0;
    s.paste_text("a\u{7}b\tc");
    assert_eq!(s.network.field.text, "abc");
}

#[test]
fn a_paste_into_the_name_field_clears_the_error() {
    let mut s = state_with(vec![]);
    focus(&mut s, F::PeerField);
    type_text(&mut s, "bad name");
    press(&mut s, VK_RETURN);
    assert!(s.network.error.is_some());
    s.paste_text("x");
    assert!(s.network.error.is_none());
}

#[test]
fn a_paste_into_the_port_field_keeps_digits_within_the_limit() {
    let mut s = state_with(vec![]);
    focus(&mut s, F::LookupPort);
    s.network.port_field.select_all();
    s.paste_text("47a1b2c3d4e5");
    assert_eq!(s.network.port_field.text, "47123");
    // Full field: nothing more fits.
    s.paste_text("99");
    assert_eq!(s.network.port_field.text, "47123");
    s.network.port_field.select_all();
    s.paste_text("48000\nignored");
    assert_eq!(s.network.port_field.text, "48000");
}

#[test]
fn a_paste_with_no_text_field_focused_does_nothing() {
    let mut s = state_with(names(2));
    focus(&mut s, F::PeerList);
    s.paste_text("x");
    assert_eq!(s.network.field.text, "");
    assert_eq!(s.network.port_field.text, DEFAULT_LOOKUP_PORT.to_string());
}

#[test]
fn tabbing_to_the_remove_stop_shows_the_selected_row_after_a_wheel_scroll() {
    let mut s = state_with(names(12));
    focus(&mut s, F::PeerList); // selects row 0
    assert_eq!(s.network.selected, Some(0));
    s.network.scroll_by(4); // the wheel moves the frame away from row 0
    assert!(!s.network.visible_range().contains(&0));
    focus(&mut s, F::PeerRemove(0));
    assert!(
        s.network.visible_range().contains(&0),
        "the focused row is shown"
    );
}

#[test]
fn tabbing_back_to_the_list_shows_the_selected_row() {
    let mut s = state_with(names(12));
    focus(&mut s, F::PeerList);
    s.network.scroll_by(4);
    focus(&mut s, F::PeerField);
    focus(&mut s, F::PeerList);
    assert!(s.network.visible_range().contains(&0));
}

#[test]
fn a_name_added_beyond_the_frame_is_shown() {
    let mut s = state_with(names(8));
    assert_eq!(s.network.scroll_top, 0);
    focus(&mut s, F::PeerField);
    type_text(&mut s, "ninth");
    press(&mut s, VK_RETURN);
    assert_eq!(s.network.peers.len(), 9);
    assert!(
        s.network.visible_range().contains(&8),
        "the 9th row is visible"
    );
}

#[test]
fn a_click_on_the_empty_list_frame_does_not_take_the_focus() {
    let mut s = state_with(vec![]);
    focus(&mut s, F::PeerField);
    let order = s.focus_order();
    let at = order.iter().position(|f| *f == F::PeerField).unwrap();
    s.handle_click(WidgetId::ModalNetworkPeerList);
    assert_eq!(s.focused_control, F::PeerField);
    s.focus_next();
    assert_eq!(s.focused_control, order[(at + 1) % order.len()]);
}

#[test]
fn a_long_name_keeps_the_caret_in_the_field() {
    let mut s = state_with(vec![]);
    s.network.field.rect = Rect::new(0.0, 0.0, 412.0, 32.0);
    focus(&mut s, F::PeerField);
    type_text(&mut s, &"a".repeat(60));
    s.ensure_network_carets_visible(&Mono);
    // 60 characters of 8 dip are wider than the field: the field scrolled to keep the caret in.
    assert!(s.network.field.scroll_offset_dip > 0.0);
    // Home brings the caret (and the scroll) back to the start.
    press(&mut s, 0x24);
    s.ensure_network_carets_visible(&Mono);
    assert_eq!(s.network.field.scroll_offset_dip, 0.0);
}

// --- the App: commit, cancel, the wake ---

fn push_settings_modal(app: &mut App, peers: Vec<String>) {
    let modal = Modal::terminal_settings(&app.settings().terminal.clone(), false, sample_fonts())
        .with_network(network(peers));
    app.push_modal(modal);
}

fn edit_top(app: &mut App, f: impl FnOnce(&mut TerminalSettingsState)) {
    app.test_with_top_settings_state(f);
}

#[test]
fn save_commits_the_network_settings_and_cancel_leaves_them() {
    let mut app = App::new_test_app().expect("test app");
    assert!(app.settings().network.peers.is_empty());

    // Cancel: the edit is dropped with the modal.
    push_settings_modal(&mut app, Vec::new());
    edit_top(&mut app, |s| {
        s.set_tab(SettingsTab::Network);
        s.network.field.text = "box.example".into();
        s.network.add_from_field();
    });
    app.close_top_modal_cancel();
    assert!(
        app.settings().network.peers.is_empty(),
        "Cancel changes nothing"
    );

    // Save: the same edit is stored (sanitized) and the settings are saved.
    push_settings_modal(&mut app, Vec::new());
    edit_top(&mut app, |s| {
        s.set_tab(SettingsTab::Network);
        s.network.field.text = "Box.Example".into();
        s.network.add_from_field();
    });
    let (settings, wsl) = app.test_top_settings_to_settings();
    app.confirm_terminal_settings(settings, wsl);
    assert_eq!(app.settings().network.peers, ["box.example"]);
    assert_eq!(app.settings().network.lookup_port, DEFAULT_LOOKUP_PORT);
}

#[test]
fn saving_a_modal_built_without_with_network_leaves_the_network_settings() {
    let mut app = App::new_test_app().expect("test app");
    app.apply_network_settings(NetworkSettings {
        peers: vec!["home-pc".into()],
        lookup_port: 47300,
    });
    let before = app.settings().network.clone();
    let modal = Modal::terminal_settings(&app.settings().terminal.clone(), false, sample_fonts());
    app.push_modal(modal);
    let (settings, wsl) = app.test_top_settings_to_settings();
    app.confirm_terminal_settings(settings, wsl);
    assert_eq!(app.settings().network, before);
    assert_eq!(app.settings().network.peers, ["home-pc"]);
}

#[test]
fn save_with_an_invalid_port_does_nothing() {
    let mut app = App::new_test_app().expect("test app");
    push_settings_modal(&mut app, Vec::new());
    edit_top(&mut app, |s| {
        s.set_tab(SettingsTab::Network);
        s.network.field.text = "box.example".into();
        s.network.add_from_field();
        s.network.port_field.text = "80".into();
    });
    let (settings, wsl) = app.test_top_settings_to_settings();
    app.confirm_terminal_settings(settings, wsl);
    assert!(
        app.settings().network.peers.is_empty(),
        "nothing was committed"
    );
}

#[test]
fn the_modal_opens_with_the_stored_network_settings() {
    let mut app = App::new_test_app().expect("test app");
    app.apply_network_settings(NetworkSettings {
        peers: vec!["home-pc".into()],
        lookup_port: 47300,
    });
    app.open_terminal_settings_modal();
    let mut seen = None;
    edit_top(&mut app, |s| {
        seen = Some((s.network.peers.clone(), s.network.port()));
    });
    assert_eq!(seen, Some((vec!["home-pc".to_string()], Some(47300))));
    // The modal is a ModalForm::TerminalSettings, whatever tab it opens on.
    assert!(matches!(
        app.state().modal_stack.last().map(|m| &m.form),
        Some(ModalForm::TerminalSettings(_))
    ));
}

#[test]
fn tab_does_not_leak_a_tab_character_into_the_peer_field() {
    let mut s = state_with(Vec::new());
    focus(&mut s, F::PeerField);
    s.handle_key(VK_TAB, KeyMods::default(), Some('\t'));
    assert_eq!(s.network.field.text, "");
}
