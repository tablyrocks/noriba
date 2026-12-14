//! #375 (spec 5.9): the Edit project modal's "Other PCs" list: where its rows come from, the focus order, the
//! 4-row frame that scrolls (wheel, scrollbar drag, keys), the empty text, and that New project has no list.
//! OS-neutral and hermetic: the modal is built and drawn on a recording canvas, no `App`.

use std::rc::Rc;

use noriba_gallery::primitives::{KeyMods, Rect};
use noriba_gallery::tokens::Palette;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_gui::app::{FoundVia, NamedRowState, PeerLink, PeerLinkRow};
use noriba_gui::hit_test::HitTestMap;
use noriba_gui::shortcut::ShortcutScheme;
use noriba_gui::state::ids::ProjectId;
use noriba_gui::state::modal::project_peers::{EMPTY_LINES, VISIBLE_ROWS};
use noriba_gui::state::modal::terminal_settings::PeerTone;
use noriba_gui::state::modal::{Modal, ModalKeyAction, handle_modal_key_with};
use noriba_gui::state::project::ProjectPasscode;
use noriba_gui::widget_id::WidgetId;
use noriba_gui::widget_tree::draw::draw_modal_window;
use noriba_gui::widget_tree::node::{ModalFormView, PeerListView};
use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};

const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;

fn row(label: &str, via: FoundVia, state: PeerLink) -> PeerLinkRow {
    PeerLinkRow {
        label: label.into(),
        found_via: via,
        state,
        failures_in_a_row: 0,
    }
}

fn many(n: usize) -> Vec<PeerLinkRow> {
    (0..n)
        .map(|i| row(&format!("pc-{i}"), FoundVia::Name, PeerLink::Connected))
        .collect()
}

fn edit_modal(rows: Vec<PeerLinkRow>) -> Modal {
    let mut m = Modal::rename_project(ProjectId::new(), "proj", &ProjectPasscode::None);
    m.set_project_peers(rows);
    m
}

fn view_of(m: &mut Modal) -> (Box<PeerListView>, Rect) {
    let size = m.desired_size();
    let ModalFormView::NameEntry { peers, .. } =
        m.build_form_view(&[], Rect::new(0.0, 0.0, size.0, size.1))
    else {
        panic!("Edit project builds a NameEntry view");
    };
    (
        peers.expect("Edit project has a peer list"),
        Rect::new(0.0, 0.0, size.0, size.1),
    )
}

fn press(m: &mut Modal, vk: u32) -> ModalKeyAction {
    handle_modal_key_with(m, vk, KeyMods::default(), None, ShortcutScheme::Windows)
}

/// The widget the keyboard focus is on after each Tab, starting from the open state.
fn tab_stops(m: &mut Modal, n: usize) -> Vec<WidgetId> {
    let mut out = vec![m.focused_widget_id()];
    for _ in 0..n {
        m.focus_next();
        out.push(m.focused_widget_id());
    }
    out
}

#[test]
fn the_title_is_edit_project_and_the_frame_is_wider_than_new_project() {
    let mut edit = edit_modal(Vec::new());
    let size = edit.desired_size();
    let ModalFormView::NameEntry { title, .. } =
        edit.build_form_view(&[], Rect::new(0.0, 0.0, size.0, size.1))
    else {
        panic!("NameEntry expected");
    };
    assert_eq!(title, "Edit project");
    assert_eq!(size, (580.0, 400.0), "the gallery mockup's size");
    assert!(size.0 > Modal::new_project().desired_size().0);
}

#[test]
fn the_new_project_modal_has_no_list() {
    let mut m = Modal::new_project();
    let ModalFormView::NameEntry { peers, .. } =
        m.build_form_view(&[], Rect::new(0.0, 0.0, 1000.0, 800.0))
    else {
        panic!("NameEntry expected");
    };
    assert!(peers.is_none());
    assert!(!m.set_project_peers(many(2)), "nothing to feed");
}

#[test]
fn rows_come_from_peer_links_with_their_second_line_and_state() {
    let mut linked = row("home.ts.net", FoundVia::Both, PeerLink::Connected);
    linked.failures_in_a_row = 0;
    let mut m = edit_modal(vec![
        linked,
        row("akichi", FoundVia::Name, PeerLink::PasscodeMismatch),
        row(
            "penkichi",
            FoundVia::Lan,
            PeerLink::CannotConnect("waiting after too many tries"),
        ),
        row("dandy", FoundVia::Name, PeerLink::NotThere),
        row("build", FoundVia::Name, PeerLink::Connecting),
    ]);
    let (view, _) = view_of(&mut m);
    assert_eq!(view.rows.len(), VISIBLE_ROWS, "4 of the 5 show");
    let r = &view.rows;
    assert_eq!(r[0].name, "home.ts.net");
    assert_eq!(r[0].found_via, "via name \u{b7} on this LAN");
    assert_eq!(r[0].state, "\u{25CF} Connected");
    assert_eq!(r[0].tone, PeerTone::Success);
    assert_eq!(r[1].found_via, "via name");
    assert_eq!(r[1].state, "\u{2715} Passcode doesn't match?");
    assert_eq!(r[1].tone, PeerTone::Error);
    assert_eq!(r[2].found_via, "on this LAN");
    assert_eq!(r[2].state, "\u{25CB} Can't connect");
    assert_eq!(r[2].tone, PeerTone::Warning);
    assert_eq!(r[2].reason.as_deref(), Some("waiting after too many tries"));
    assert_eq!(r[3].state, "\u{2014} Not on that PC");
    assert!(r[0].reason.is_none() && r[1].reason.is_none() && r[3].reason.is_none());
}

#[test]
fn a_pc_layer_state_is_dimmed_and_points_to_settings_network() {
    let mut m = edit_modal(vec![
        row(
            "100.64.7.9",
            FoundVia::Name,
            PeerLink::Pc(NamedRowState::NoAnswer),
        ),
        row(
            "gone",
            FoundVia::Name,
            PeerLink::Pc(NamedRowState::NotFound),
        ),
        row("wait", FoundVia::Name, PeerLink::Pc(NamedRowState::Probing)),
    ]);
    let (view, _) = view_of(&mut m);
    assert_eq!(view.rows[0].state, "\u{25CB} No answer");
    assert_eq!(view.rows[1].state, "\u{2715} Name not found");
    assert_eq!(view.rows[2].state, "\u{25CC} Checking\u{2026}");
    for r in &view.rows {
        assert_eq!(r.tone, PeerTone::Dim);
        assert!(r.dim, "the name is dimmed with the state");
        assert_eq!(r.reason.as_deref(), Some("see Settings > Network"));
    }
}

#[test]
fn an_empty_list_says_so_on_three_lines_and_has_no_focus_stop() {
    let mut m = edit_modal(Vec::new());
    let (view, _) = view_of(&mut m);
    assert!(view.rows.is_empty());
    assert_eq!(view.empty_lines, EMPTY_LINES.as_slice());
    assert_eq!(
        EMPTY_LINES.join(" "),
        "No other PC yet. Add PCs in Settings > Network, or run noriba on the same LAN."
    );
    let stops = tab_stops(&mut m, 5);
    assert!(
        !stops.contains(&WidgetId::ModalProjectPeerList),
        "{stops:?}"
    );
}

#[test]
fn a_focused_list_that_empties_hands_the_focus_to_the_next_stop() {
    let mut m = edit_modal(many(2));
    m.focus_next();
    m.focus_next();
    assert_eq!(m.focused_widget_id(), WidgetId::ModalProjectPeerList);
    m.set_project_peers(Vec::new());
    assert_eq!(
        m.focused_widget_id(),
        WidgetId::ModalSecondaryButton,
        "the stop is gone: focus moves on to Cancel, as Tab would"
    );
    m.focus_next();
    assert_eq!(m.focused_widget_id(), WidgetId::ModalPrimaryButton);
    // A list that was not focused leaves the focus alone.
    let mut m = edit_modal(many(2));
    m.focus_next();
    m.set_project_peers(Vec::new());
    assert_eq!(m.focused_widget_id(), WidgetId::ModalPasscodeField);
}

#[test]
fn the_focus_order_is_name_passcode_list_cancel_save() {
    let mut m = edit_modal(many(2));
    let stops = tab_stops(&mut m, 6);
    assert_eq!(
        stops[..6],
        [
            WidgetId::ModalTextField,
            WidgetId::ModalPasscodeField,
            WidgetId::ModalProjectPeerList,
            WidgetId::ModalSecondaryButton,
            WidgetId::ModalPrimaryButton,
            WidgetId::ModalGeneratePasscode,
        ]
    );
    assert_eq!(stops[6], WidgetId::ModalTextField, "and it wraps");
    // Shift+Tab walks the same ring backwards.
    m.focus_prev();
    assert_eq!(m.focused_widget_id(), WidgetId::ModalGeneratePasscode);
    m.focus_prev();
    assert_eq!(m.focused_widget_id(), WidgetId::ModalPrimaryButton);
}

#[test]
fn the_new_project_focus_order_is_unchanged() {
    let mut m = Modal::new_project();
    let stops = tab_stops(&mut m, 5);
    assert_eq!(
        stops,
        [
            WidgetId::ModalTextField,
            WidgetId::ModalPasscodeField,
            WidgetId::ModalPrimaryButton,
            WidgetId::ModalSecondaryButton,
            WidgetId::ModalGeneratePasscode,
            WidgetId::ModalTextField,
        ]
    );
}

#[test]
fn more_than_four_rows_scroll_inside_the_frame_with_the_wheel() {
    let mut m = edit_modal(many(9));
    let (view, _) = view_of(&mut m);
    assert_eq!(view.rows.len(), 4);
    assert!(view.scrollable);
    assert_eq!(view.rows[0].name, "pc-0");
    m.project_peers_mut().unwrap().scroll_by(2);
    let (view, _) = view_of(&mut m);
    assert_eq!(view.rows[0].name, "pc-2");
    assert_eq!(view.rows[3].name, "pc-5");
    // The row ids are absolute, scroll offset included.
    assert_eq!(view.rows[0].widget_id, WidgetId::ModalProjectPeerRow(2));
    m.project_peers_mut().unwrap().scroll_by(99);
    let (view, _) = view_of(&mut m);
    assert_eq!(view.rows[3].name, "pc-8", "clamped at the end");
    assert!(!view_of(&mut edit_modal(many(4))).0.scrollable);
}

#[test]
fn the_scrollbar_thumb_drags_the_list() {
    let mut m = edit_modal(many(12));
    let (view, _) = view_of(&mut m);
    let track = view.scroll_track_rect;
    let thumb = view.scroll_thumb_rect;
    assert!(track.height > thumb.height && thumb.height >= 16.0);
    let peers = m.project_peers_mut().unwrap();
    peers.start_scrollbar_drag(thumb.y + thumb.height / 2.0);
    assert!(peers.is_scrollbar_dragging());
    // Drag the thumb to the bottom of the track.
    peers.drag_scrollbar_to(track.bottom() + 40.0);
    peers.end_scrollbar_drag();
    assert!(!peers.is_scrollbar_dragging());
    let (view, _) = view_of(&mut m);
    assert_eq!(view.rows[3].name, "pc-11");
}

#[test]
fn the_arrow_keys_move_the_selection_and_scroll_it_into_view() {
    let mut m = edit_modal(many(9));
    m.focus_next();
    m.focus_next(); // the list
    assert_eq!(m.focused_widget_id(), WidgetId::ModalProjectPeerList);
    assert_eq!(
        m.project_peers().unwrap().selected,
        Some(0),
        "entering selects the first row"
    );
    for _ in 0..6 {
        press(&mut m, VK_DOWN);
    }
    assert_eq!(m.project_peers().unwrap().selected, Some(6));
    let (view, _) = view_of(&mut m);
    assert!(
        view.rows.iter().any(|r| r.selected && r.name == "pc-6"),
        "scrolled to show it"
    );
    assert!(view.focused);
    for _ in 0..20 {
        press(&mut m, VK_UP);
    }
    assert_eq!(m.project_peers().unwrap().selected, Some(0));
    assert_eq!(view_of(&mut m).0.rows[0].name, "pc-0");
}

#[test]
fn a_new_set_of_rows_keeps_the_scroll_and_selection_valid() {
    let mut m = edit_modal(many(9));
    m.project_peers_mut().unwrap().scroll_by(5);
    m.project_peers_mut().unwrap().selected = Some(8);
    assert!(m.set_project_peers(many(3)), "a different list is a change");
    let p = m.project_peers().unwrap();
    assert_eq!(p.scroll_top, 0);
    assert_eq!(p.selected, Some(2));
    assert!(!m.set_project_peers(many(3)), "the same rows are no change");
}

#[test]
fn a_click_on_a_row_selects_it_and_focuses_the_list() {
    let mut m = edit_modal(many(6));
    m.click_project_peers(WidgetId::ModalProjectPeerRow(3));
    assert_eq!(m.project_peers().unwrap().selected, Some(3));
    assert_eq!(m.focused_widget_id(), WidgetId::ModalProjectPeerList);
    // A row index past the end selects nothing.
    m.click_project_peers(WidgetId::ModalProjectPeerRow(40));
    assert_eq!(m.project_peers().unwrap().selected, Some(3));
}

fn draw(m: &mut Modal) -> (RecordingCanvas, HitTestMap) {
    let size = m.desired_size();
    let form = m.build_form_view(&[], Rect::new(0.0, 0.0, size.0, size.1));
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("fonts");
    let mut canvas = RecordingCanvas::new(1.0);
    let mut hits = HitTestMap::new();
    draw_modal_window(
        &mut canvas,
        &fonts,
        &Palette::for_theme(noriba_config::AppTheme::default()),
        &form,
        size,
        &mut hits,
    );
    (canvas, hits)
}

fn texts(canvas: &RecordingCanvas) -> Vec<String> {
    canvas
        .cmds
        .iter()
        .filter_map(|c| match c {
            DrawCmd::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn drawn_rows_have_hit_regions_and_the_scrollbar_wins_at_the_right_edge() {
    let mut m = edit_modal(many(6));
    let (canvas, hits) = draw(&mut m);
    let t = texts(&canvas);
    assert!(t.iter().any(|s| s == "Other PCs"));
    assert!(t.iter().any(|s| s == "pc-0"));
    assert!(t.iter().any(|s| s == "\u{25CF} Connected"));
    for i in 0..4u8 {
        assert!(
            hits.rect_of(&WidgetId::ModalProjectPeerRow(i)).is_some(),
            "row {i}"
        );
    }
    assert!(
        hits.rect_of(&WidgetId::ModalProjectPeerRow(4)).is_none(),
        "clipped rows take no click"
    );
    let bar = hits
        .rect_of(&WidgetId::ModalProjectPeerScrollbar)
        .expect("scrollbar");
    assert_eq!(
        hits.query(bar.x + bar.width / 2.0, bar.y + 20.0),
        Some(WidgetId::ModalProjectPeerScrollbar)
    );
    // The Name field, the Passcode field, and the buttons still take clicks.
    for id in [
        WidgetId::ModalTextField,
        WidgetId::ModalPasscodeField,
        WidgetId::ModalPrimaryButton,
        WidgetId::ModalSecondaryButton,
        WidgetId::ModalGeneratePasscode,
    ] {
        assert!(hits.rect_of(&id).is_some(), "{id:?}");
    }
}

#[test]
fn the_empty_text_is_drawn_and_the_empty_frame_takes_no_click() {
    let mut m = edit_modal(Vec::new());
    let (canvas, hits) = draw(&mut m);
    let t = texts(&canvas);
    for line in EMPTY_LINES {
        assert!(t.iter().any(|s| s == line), "{line}");
    }
    assert!(hits.rect_of(&WidgetId::ModalProjectPeerList).is_none());
    assert!(hits.rect_of(&WidgetId::ModalProjectPeerScrollbar).is_none());
}

#[test]
fn the_list_sits_between_the_passcode_field_and_the_footer() {
    let mut m = edit_modal(many(5));
    let size = m.desired_size();
    let ModalFormView::NameEntry {
        peers,
        passcode_field_view,
        buttons,
        ..
    } = m.build_form_view(&[], Rect::new(0.0, 0.0, size.0, size.1))
    else {
        panic!("NameEntry expected");
    };
    let peers = peers.unwrap();
    assert!(peers.heading_rect.y > passcode_field_view.rect.bottom());
    assert!(peers.list_rect.y > peers.heading_rect.y);
    assert!(
        peers.list_rect.bottom() < buttons[0].rect.y,
        "clear of the footer"
    );
    assert!(peers.list_rect.right() <= size.0);
}

#[test]
fn the_reason_line_sits_on_the_other_pcs_heading_row_right_of_the_heading_and_off_the_list() {
    let mut m = edit_modal(many(5));
    let size = m.desired_size();
    let ModalFormView::NameEntry {
        peers, error_rect, ..
    } = m.build_form_view(&[], Rect::new(0.0, 0.0, size.0, size.1))
    else {
        panic!("NameEntry expected");
    };
    let peers = peers.unwrap();
    let heading = peers.heading_rect;
    // Same row: the line's vertical centre is inside the heading's band.
    let centre = error_rect.y + error_rect.height / 2.0;
    assert!(
        centre >= heading.y && centre <= heading.bottom(),
        "reason line centre {centre} outside the heading band {}..{}",
        heading.y,
        heading.bottom()
    );
    // Right of the heading text ("Other PCs" is well under 80 DIP wide).
    assert!(
        error_rect.x >= heading.x + 80.0,
        "reason line starts over the heading text"
    );
    assert!(error_rect.right() <= heading.right() + 0.5);
    // And never over the list.
    let list = peers.list_rect;
    let overlaps = error_rect.x < list.right()
        && list.x < error_rect.right()
        && error_rect.y < list.bottom()
        && list.y < error_rect.bottom();
    assert!(!overlaps, "reason line overlaps the list");
}
