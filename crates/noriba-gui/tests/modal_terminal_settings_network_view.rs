//! #375: the Settings modal's Network tab as drawn and hit-tested (spec 5.5, 5.6): the state text of each
//! row, "Not saved", the 8-row frame that clips and scrolls, the widget ids of the visible rows, the scrollbar and
//! Save with an invalid port. OS-neutral and hermetic: the modal is drawn on a recording canvas.

use std::net::Ipv4Addr;
use std::rc::Rc;
use std::sync::Arc;

use noriba_config::network::{DEFAULT_LOOKUP_PORT, NetworkSettings};
use noriba_config::settings::TerminalSettings;
use noriba_gallery::primitives::Rect;
use noriba_gallery::tokens::Palette;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_gui::app::{NamedRowState, NamedRowView};
use noriba_gui::hit_test::HitTestMap;
use noriba_gui::messaging::named::PortState;
use noriba_gui::state::modal::terminal_settings::{
    PeerTone, SettingsTab, TerminalSettingsFocus as F, TerminalSettingsState, VISIBLE_ROWS,
};
use noriba_gui::state::modal::{Modal, ModalForm};
use noriba_gui::widget_id::WidgetId;
use noriba_gui::widget_tree::draw::draw_modal_window;
use noriba_gui::widget_tree::node::{ModalFormView, NetworkTabView};
use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};

fn names(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("pc-{i}")).collect()
}

/// A Settings modal on the Network tab holding `n` saved names.
fn modal_with(n: usize) -> Modal {
    let fonts = Arc::new(vec!["Cascadia Mono".to_string()]);
    let mut modal = Modal::terminal_settings(&TerminalSettings::default(), false, fonts)
        .with_network(NetworkSettings {
            peers: names(n),
            lookup_port: DEFAULT_LOOKUP_PORT,
        });
    state_of(&mut modal).set_tab(SettingsTab::Network);
    modal
}

fn state_of(modal: &mut Modal) -> &mut TerminalSettingsState {
    match &mut modal.form {
        ModalForm::TerminalSettings(s) => s,
        _ => panic!("a Settings modal"),
    }
}

/// Types `text` into the lookup port field (caret at its end).
fn set_port(modal: &mut Modal, text: &str) {
    let field = &mut state_of(modal).network.port_field;
    field.text = text.into();
    field.cursor_pos = text.len();
}

fn row_state(name: &str, ips: &[Ipv4Addr], state: NamedRowState) -> NamedRowView {
    NamedRowView {
        name: name.into(),
        ips: ips.to_vec(),
        state,
    }
}

struct Drawn {
    view: Box<noriba_gui::widget_tree::node::TerminalSettingsView>,
    canvas: RecordingCanvas,
    hits: HitTestMap,
}

impl Drawn {
    fn network(&self) -> &NetworkTabView {
        &self.view.network
    }

    /// Every text the modal drew.
    fn texts(&self) -> Vec<String> {
        self.canvas
            .cmds
            .iter()
            .filter_map(|c| match c {
                DrawCmd::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn center_of(&self, id: &WidgetId) -> (f32, f32) {
        let r = self
            .hits
            .rect_of(id)
            .unwrap_or_else(|| panic!("{id:?} has no hit region"));
        (r.x + r.width / 2.0, r.y + r.height / 2.0)
    }

    /// What a click on the centre of `rect` reaches.
    fn hit_at(&self, rect: Rect) -> Option<WidgetId> {
        self.hits
            .query(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }
}

/// Draws `modal` as its native window would and hands back the view, the commands and the hit map.
fn draw(modal: &mut Modal) -> Drawn {
    let size = modal.desired_size();
    let ModalFormView::TerminalSettings(view) =
        modal.build_form_view(&[], Rect::new(0.0, 0.0, size.0, size.1))
    else {
        panic!("TerminalSettings view expected");
    };
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("fonts");
    let mut canvas = RecordingCanvas::new(1.0);
    let mut hits = HitTestMap::new();
    let form = ModalFormView::TerminalSettings(view);
    draw_modal_window(
        &mut canvas,
        &fonts,
        &Palette::for_theme(noriba_config::AppTheme::default()),
        &form,
        size,
        &mut hits,
    );
    let ModalFormView::TerminalSettings(view) = form else {
        unreachable!()
    };
    Drawn { view, canvas, hits }
}

// --- the state of each row ---

#[test]
fn each_row_shows_the_state_text_of_its_live_row_and_not_saved_when_the_name_is_new() {
    let ip = |d: u8| Ipv4Addr::new(100, 120, 19, d);
    let mut modal = modal_with(0);
    {
        let s = state_of(&mut modal);
        s.network.peers = vec![
            "a".into(),
            "b".into(),
            "c".into(),
            "d".into(),
            "e".into(),
            "f".into(),
            "g".into(),
            "h".into(),
        ];
        s.network.saved = s.network.peers[..7].to_vec();
        s.network.set_live(
            vec![
                row_state("a", &[], NamedRowState::Resolving),
                row_state("b", &[], NamedRowState::NotFound),
                row_state("c", &[], NamedRowState::ThisPc),
                row_state("d", &[ip(3)], NamedRowState::NoTunnel),
                row_state("e", &[ip(4)], NamedRowState::NoAnswer),
                row_state(
                    "f",
                    &[ip(5), ip(6)],
                    NamedRowState::Answered {
                        note: Some("route leaves the tunnel".into()),
                    },
                ),
                row_state("g", &[ip(7)], NamedRowState::Connected(2)),
            ],
            PortState::Listening,
        );
    }
    let drawn = draw(&mut modal);
    let looks: Vec<_> = drawn.network().rows.iter().map(|r| &r.look).collect();
    let states: Vec<&str> = looks.iter().map(|l| l.state.as_str()).collect();
    assert_eq!(
        states,
        [
            "\u{25CC} Looking up\u{2026}",
            "\u{2715} Name not found",
            "This PC",
            "\u{2715} Not through a tunnel",
            "\u{25CB} No answer",
            "\u{25D0} Found, not connected",
            "\u{25CF} Connected (2 projects)",
            "Not saved",
        ]
    );
    assert_eq!(looks[7].tone, PeerTone::Dim, "Not saved is dim");
    assert_eq!(
        looks[5].ips, "100.120.19.5, 100.120.19.6",
        "the IPs go under the name"
    );
    assert_eq!(
        looks[5].note.as_deref(),
        Some("route leaves the tunnel"),
        "the Answered note"
    );
    let texts = drawn.texts();
    for expected in [
        "Not saved",
        "Listening",
        "100.120.19.5, 100.120.19.6",
        "route leaves the tunnel",
    ] {
        assert!(texts.iter().any(|t| t == expected), "not drawn: {expected}");
    }
}

#[test]
fn a_saved_name_the_hub_does_not_know_yet_is_looking_up_and_one_project_is_singular() {
    let mut modal = modal_with(2);
    state_of(&mut modal).network.set_live(
        vec![row_state("pc-1", &[], NamedRowState::Connected(1))],
        PortState::Off,
    );
    let drawn = draw(&mut modal);
    let rows = &drawn.network().rows;
    assert_eq!(rows[0].look.state, "\u{25CC} Looking up\u{2026}");
    assert_eq!(rows[1].look.state, "\u{25CF} Connected (1 project)");
}

#[test]
fn the_port_state_line_follows_the_hub() {
    for (port, text, tone) in [
        (PortState::Listening, "Listening", PeerTone::Success),
        (
            PortState::Unavailable,
            "Cannot use this port",
            PeerTone::Error,
        ),
        (PortState::Off, "Off", PeerTone::Dim),
    ] {
        let mut modal = modal_with(1);
        state_of(&mut modal).network.set_live(Vec::new(), port);
        let drawn = draw(&mut modal);
        assert_eq!(drawn.network().port_state, (text, tone));
        assert!(drawn.texts().iter().any(|t| t == text));
    }
}

#[test]
fn a_refused_name_shows_its_error_line_under_the_field() {
    let mut modal = modal_with(0);
    {
        let s = state_of(&mut modal);
        s.network.field.text = "bad name!".into();
        s.network.field.cursor_pos = s.network.field.text.len();
        s.network.add_from_field();
    }
    let drawn = draw(&mut modal);
    assert_eq!(
        drawn.network().error.as_deref(),
        Some("Not a host name or IPv4 address")
    );
    assert!(
        drawn
            .texts()
            .iter()
            .any(|t| t == "Not a host name or IPv4 address")
    );
    assert!(drawn.network().error_rect.y > drawn.network().field.rect.bottom());
}

// --- clicks by widget id ---

#[test]
fn clicking_the_x_of_row_1_removes_it() {
    let mut modal = modal_with(3);
    let drawn = draw(&mut modal);
    let id = drawn
        .hit_at(drawn.network().rows[1].remove_rect)
        .expect("the x is hit");
    assert_eq!(id, WidgetId::ModalNetworkPeerRemove(1));
    state_of(&mut modal).handle_click(id);
    assert_eq!(state_of(&mut modal).network.peers, ["pc-0", "pc-2"]);
}

#[test]
fn clicking_add_adds_the_fields_text() {
    let mut modal = modal_with(0);
    {
        let field = &mut state_of(&mut modal).network.field;
        field.text = "box.example".into();
        field.cursor_pos = field.text.len();
    }
    let drawn = draw(&mut modal);
    let id = drawn
        .hit_at(drawn.network().add_button.rect)
        .expect("Add is hit");
    assert_eq!(id, WidgetId::ModalNetworkPeerAdd);
    state_of(&mut modal).handle_click(id);
    assert_eq!(state_of(&mut modal).network.peers, ["box.example"]);
}

#[test]
fn the_field_and_the_port_field_take_clicks() {
    let mut modal = modal_with(1);
    let drawn = draw(&mut modal);
    assert_eq!(
        drawn.hit_at(drawn.network().field.rect),
        Some(WidgetId::ModalNetworkPeerField)
    );
    assert_eq!(
        drawn.hit_at(drawn.network().port_field.rect),
        Some(WidgetId::ModalNetworkLookupPort)
    );
    assert_eq!(
        drawn.hit_at(drawn.network().rows[0].rect),
        Some(WidgetId::ModalNetworkPeerRow(0))
    );
}

// --- the 8-row frame ---

#[test]
fn with_twelve_names_the_frame_keeps_eight_rows_and_shows_a_scrollbar() {
    let mut modal = modal_with(12);
    let drawn = draw(&mut modal);
    let net = drawn.network();
    assert_eq!(net.rows.len(), VISIBLE_ROWS);
    assert!(net.scrollable);
    let list = net.list_rect;
    for row in &net.rows {
        assert!(
            row.rect.y >= list.y && row.rect.bottom() <= list.bottom(),
            "a row leaves the frame"
        );
        assert!(
            row.remove_rect.right() <= net.scroll_track_rect.x,
            "the x stays clear of the scrollbar"
        );
    }
    assert!(
        net.scroll_thumb_rect.height < net.scroll_track_rect.height,
        "the thumb is shorter than the track"
    );
    assert_eq!(
        net.scroll_thumb_rect.y, net.scroll_track_rect.y,
        "at the top when not scrolled"
    );
    let bar = drawn
        .hits
        .rect_of(&WidgetId::ModalNetworkScrollbar)
        .expect("scrollbar hit region");
    assert_eq!(
        drawn
            .hits
            .query(bar.x + bar.width / 2.0, bar.y + bar.height / 2.0),
        Some(WidgetId::ModalNetworkScrollbar)
    );
    // The names below the window are not drawn.
    let texts = drawn.texts();
    assert!(texts.iter().any(|t| t == "pc-7"));
    assert!(
        !texts.iter().any(|t| t == "pc-8"),
        "row 8 is below the frame"
    );
}

#[test]
fn with_eight_names_or_fewer_there_is_no_scrollbar() {
    let mut modal = modal_with(VISIBLE_ROWS);
    let drawn = draw(&mut modal);
    assert!(!drawn.network().scrollable);
    assert!(
        drawn
            .hits
            .rect_of(&WidgetId::ModalNetworkScrollbar)
            .is_none()
    );
}

#[test]
fn the_x_of_a_scrolled_list_maps_to_the_absolute_index_and_removes_the_right_row() {
    let mut modal = modal_with(12);
    state_of(&mut modal).network.scroll_by(3);
    let drawn = draw(&mut modal);
    let ids: Vec<_> = drawn
        .network()
        .rows
        .iter()
        .map(|r| r.remove_id.clone())
        .collect();
    let expected: Vec<_> = (3..11u8).map(WidgetId::ModalNetworkPeerRemove).collect();
    assert_eq!(
        ids, expected,
        "the ids of the visible rows are scroll_top + i"
    );
    // Clicking the x of the fifth visible row (absolute index 7).
    let id = drawn
        .hit_at(drawn.network().rows[4].remove_rect)
        .expect("hit");
    assert_eq!(id, WidgetId::ModalNetworkPeerRemove(7));
    state_of(&mut modal).handle_click(id);
    let peers = &state_of(&mut modal).network.peers;
    assert_eq!(peers.len(), 11);
    assert!(!peers.contains(&"pc-7".to_string()));
    assert!(peers.contains(&"pc-6".to_string()) && peers.contains(&"pc-8".to_string()));
}

#[test]
fn the_thumb_follows_the_scroll_offset_and_stays_inside_the_track() {
    let mut modal = modal_with(12);
    let top = draw(&mut modal).network().scroll_thumb_rect;
    state_of(&mut modal).network.scroll_by(100); // clamps at the end
    let drawn = draw(&mut modal);
    let net = drawn.network();
    assert!(net.scroll_thumb_rect.y > top.y);
    assert!(
        (net.scroll_thumb_rect.bottom() - net.scroll_track_rect.bottom()).abs() < 0.01,
        "the thumb rests on the track's end"
    );
    assert_eq!(net.rows[0].remove_id, WidgetId::ModalNetworkPeerRemove(4));
}

#[test]
fn dragging_the_scrollbar_thumb_scrolls_and_a_press_on_the_track_jumps() {
    let mut modal = modal_with(12);
    let drawn = draw(&mut modal);
    let thumb = drawn.network().scroll_thumb_rect;
    let track = drawn.network().scroll_track_rect;
    let s = state_of(&mut modal);
    s.network.start_scrollbar_drag(thumb.y + thumb.height / 2.0);
    assert!(s.network.is_scrollbar_dragging());
    s.network.drag_scrollbar_to(track.bottom());
    assert_eq!(
        s.network.scroll_top,
        s.network.max_scroll(),
        "dragged to the bottom"
    );
    s.network.drag_scrollbar_to(track.y - 50.0);
    assert_eq!(s.network.scroll_top, 0, "dragged past the top clamps");
    s.network.end_scrollbar_drag();
    assert!(!s.network.is_scrollbar_dragging());
    // A press on the track away from the thumb centres the thumb there.
    s.network.start_scrollbar_drag(track.bottom() - 1.0);
    assert!(s.network.is_scrollbar_dragging());
    assert_eq!(s.network.scroll_top, s.network.max_scroll());
}

#[test]
fn a_keyboard_selection_below_the_window_scrolls_it_into_view_and_the_rows_follow() {
    let mut modal = modal_with(12);
    {
        let s = state_of(&mut modal);
        s.focused_control = F::PeerList;
        s.network.selected = Some(9);
        s.network.ensure_visible();
    }
    let drawn = draw(&mut modal);
    let selected: Vec<_> = drawn
        .network()
        .rows
        .iter()
        .filter(|r| r.selected)
        .map(|r| r.name.clone())
        .collect();
    assert_eq!(
        selected,
        ["pc-9"],
        "the selected row is drawn inside the frame"
    );
}

// --- Save ---

#[test]
fn save_is_drawn_disabled_with_an_invalid_lookup_port_and_enabled_otherwise() {
    let mut modal = modal_with(1);
    assert!(draw(&mut modal).view.save_button.enabled);
    set_port(&mut modal, "80");
    let drawn = draw(&mut modal);
    assert!(!drawn.view.save_button.enabled, "port 80 is refused");
    assert!(drawn.view.cancel_button.enabled);
    set_port(&mut modal, "41100");
    assert!(draw(&mut modal).view.save_button.enabled);
}

#[test]
fn the_focus_ring_and_selection_follow_the_focus() {
    let mut modal = modal_with(2);
    state_of(&mut modal).focused_control = F::PeerRemove(1);
    state_of(&mut modal).network.selected = Some(1);
    let drawn = draw(&mut modal);
    assert!(drawn.network().rows[1].remove_focused);
    assert!(!drawn.network().rows[0].remove_focused);
    let _ = drawn.center_of(&WidgetId::ModalNetworkPeerAdd);
}

#[test]
fn clicking_a_row_body_selects_that_row_and_focuses_the_list() {
    let mut modal = modal_with(12);
    state_of(&mut modal).network.scroll_by(3);
    let drawn = draw(&mut modal);
    let id = drawn
        .hit_at(drawn.network().rows[2].rect)
        .expect("the row body is hit");
    assert_eq!(id, WidgetId::ModalNetworkPeerRow(5), "scroll_top + i");
    state_of(&mut modal).handle_click(id);
    let s = state_of(&mut modal);
    assert_eq!(s.network.selected, Some(5));
    assert_eq!(s.focused_control, F::PeerList);
    assert_eq!(s.network.peers.len(), 12, "a body click removes nothing");
    let drawn = draw(&mut modal);
    let selected: Vec<_> = drawn
        .network()
        .rows
        .iter()
        .filter(|r| r.selected)
        .map(|r| r.name.clone())
        .collect();
    assert_eq!(selected, ["pc-5"]);
}

#[test]
fn an_empty_list_frame_takes_no_click() {
    let mut modal = modal_with(0);
    let drawn = draw(&mut modal);
    assert_ne!(
        drawn.hit_at(drawn.network().list_rect),
        Some(WidgetId::ModalNetworkPeerList),
        "an empty list has no focus stop, so its frame is not a list hit"
    );
    let mut modal = modal_with(2);
    let drawn = draw(&mut modal);
    let list = drawn.network().list_rect;
    // Below the two rows, in the middle of the frame (the frame is eight rows tall).
    let hit = drawn.hit_at(Rect::new(
        list.x,
        list.y + list.height - 8.0,
        list.width,
        0.0,
    ));
    assert_eq!(
        hit,
        Some(WidgetId::ModalNetworkPeerList),
        "below its rows, a list with rows still takes clicks"
    );
}

#[test]
fn a_row_click_keeps_the_selected_row_visible() {
    let mut s = {
        let mut m = modal_with(12);
        std::mem::replace(
            state_of(&mut m),
            TerminalSettingsState::new(&TerminalSettings::default(), false, Arc::new(vec![])),
        )
    };
    s.network.scroll_top = 4; // rows 4..12 shown; a click on row 11 stays inside
    s.handle_click(WidgetId::ModalNetworkPeerRow(11));
    assert!(s.network.visible_range().contains(&11));
    s.network.scroll_top = 0;
    s.handle_click(WidgetId::ModalNetworkPeerRow(9)); // a stale id of a row below the window
    assert!(
        s.network.visible_range().contains(&9),
        "ensure_visible scrolls it in"
    );
}

#[test]
fn the_x_still_wins_over_its_row_body() {
    let mut modal = modal_with(3);
    let drawn = draw(&mut modal);
    assert_eq!(
        drawn.hit_at(drawn.network().rows[1].remove_rect),
        Some(WidgetId::ModalNetworkPeerRemove(1))
    );
}
