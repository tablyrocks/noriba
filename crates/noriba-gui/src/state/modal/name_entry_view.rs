//! The render-time snapshot of the project dialogs (New project, Edit project), split out of `modal/mod.rs`: the
//! name and passcode fields, the Generate button, the footer, and for Edit project the "Other PCs" list (#375,
//! spec 5.9) laid out to match the gallery mockup (`noriba-gallery` `edit_project.rs`).

use super::project_peers::{EMPTY_LINES, PeerListState, ROW_HEIGHT_DIP, VISIBLE_ROWS, row_look};
use super::terminal_settings::thumb_for;
use super::*;
use crate::widget_tree::node::{PeerListView, PeerRowView};

/// What `build_form_view` already worked out for the dialog.
pub(super) struct NameEntryCtx<'a> {
    pub frame: &'a ModalFrame,
    pub title: String,
    pub focused_ordinal: usize,
    pub primary_label: &'static str,
    pub primary_enabled: bool,
    pub error_text: Option<String>,
}

/// Height of the "Other PCs" heading line, and the gap under it.
const HEADING_H_DIP: f32 = 16.0;
const HEADING_GAP_DIP: f32 = 4.0;
/// Space between the passcode field and the heading.
const LIST_TOP_GAP_DIP: f32 = 12.0;
/// Where the passcode reason line starts, right of the heading (the heading takes the row under the passcode
/// field, so the reason cannot go below the field as in New project).
const REASON_X_DIP: f32 = 84.0;

pub(super) fn name_entry_view(
    ctx: NameEntryCtx<'_>,
    text_field: &mut TextField,
    passcode_field: &mut TextField,
    peers: Option<&mut PeerListState>,
) -> ModalFormView {
    let NameEntryCtx {
        frame,
        title,
        focused_ordinal,
        primary_label,
        primary_enabled,
        error_text,
    } = ctx;
    let body = frame.body_rect();
    let tf_rect = Rect::new(
        body.x + ModalFrame::BODY_PADDING_DIP,
        body.y + ModalFrame::BODY_PADDING_DIP,
        body.width - ModalFrame::BODY_PADDING_DIP * 2.0,
        32.0,
    );
    text_field.rect = tf_rect;

    let (passcode_rect, generate_rect) = passcode_field::row_rects(body);
    passcode_field.rect = passcode_rect;

    let line_h = TextStyle::BodyMd.line_height_px();
    // The name-conflict line goes under the last field; the New project body
    // (220 − title − footer = 120 DIP) leaves exactly one BodyMd line plus the
    // 6 DIP gap below the passcode field. Edit project puts the list there, so
    // its line shares the heading's row.
    let mut error_rect = Rect::new(
        passcode_rect.x,
        passcode_rect.bottom() + Modal::FIELD_ERROR_GAP_DIP,
        passcode_rect.width,
        line_h,
    );
    let peers_view = peers.map(|peers| {
        let heading_rect = Rect::new(
            tf_rect.x,
            passcode_rect.bottom() + LIST_TOP_GAP_DIP,
            tf_rect.width,
            HEADING_H_DIP,
        );
        error_rect = Rect::new(
            heading_rect.x + REASON_X_DIP,
            heading_rect.y - (line_h - HEADING_H_DIP) / 2.0,
            heading_rect.width - REASON_X_DIP,
            line_h,
        );
        Box::new(peer_list_view(peers, heading_rect, focused_ordinal))
    });

    let btn_rects = frame.footer_button_rects(2);
    ModalFormView::NameEntry {
        title,
        text_field_view: Box::new(TextFieldView {
            rect: tf_rect,
            text: text_field.text.clone(),
            cursor_pos: text_field.cursor_pos,
            selection: text_field.selection.clone(),
            focused: focused_ordinal == 0,
            placeholder: text_field.placeholder.clone(),
            ime: text_field.ime.clone(),
            widget_id: WidgetId::ModalTextField,
            masked: text_field.masked,
            scroll_offset_dip: text_field.scroll_offset_dip,
        }),
        passcode_field_view: Box::new(TextFieldView {
            rect: passcode_rect,
            text: passcode_field.text.clone(),
            cursor_pos: passcode_field.cursor_pos,
            selection: passcode_field.selection.clone(),
            focused: focused_ordinal == 1,
            placeholder: passcode_field.placeholder.clone(),
            ime: passcode_field.ime.clone(),
            widget_id: WidgetId::ModalPasscodeField,
            masked: passcode_field.masked,
            scroll_offset_dip: passcode_field.scroll_offset_dip,
        }),
        generate_button: Box::new(passcode_field::generate_button(
            generate_rect,
            focused_ordinal,
        )),
        error_text,
        error_rect,
        peers: peers_view,
        buttons: [
            // Right-most = Primary (Create/Save)
            ButtonView {
                rect: btn_rects[1],
                label: primary_label.into(),
                kind: ModalButtonKind::Primary,
                enabled: primary_enabled,
                focused: focused_ordinal == 2,
                widget_id: WidgetId::ModalPrimaryButton,
            },
            // Left-of = Secondary (Cancel)
            ButtonView {
                rect: btn_rects[0],
                label: "Cancel".into(),
                kind: ModalButtonKind::Secondary,
                enabled: true,
                focused: focused_ordinal == 3,
                widget_id: WidgetId::ModalSecondaryButton,
            },
        ],
    }
}

/// The "Other PCs" heading, the 4-row frame and what is in it. Also tells `peers` where its scrollbar track is.
fn peer_list_view(
    peers: &mut PeerListState,
    heading_rect: Rect,
    focused_ordinal: usize,
) -> PeerListView {
    let list_rect = Rect::new(
        heading_rect.x,
        heading_rect.bottom() + HEADING_GAP_DIP,
        heading_rect.width,
        VISIBLE_ROWS as f32 * ROW_HEIGHT_DIP + 8.0,
    );
    let total = peers.rows.len();
    let scrollable = total > VISIBLE_ROWS;
    // The scrollbar takes the right edge; the rows make room for it.
    let gutter = if scrollable { 10.0 } else { 0.0 };
    let rows = peers
        .visible_range()
        .enumerate()
        .map(|(i, idx)| {
            let row = &peers.rows[idx];
            let look = row_look(row);
            PeerRowView {
                rect: Rect::new(
                    list_rect.x + 3.0,
                    list_rect.y + 4.0 + i as f32 * ROW_HEIGHT_DIP,
                    list_rect.width - 6.0 - gutter,
                    ROW_HEIGHT_DIP,
                ),
                name: row.label.clone(),
                found_via: look.found_via,
                state: look.state,
                tone: look.tone,
                reason: look.reason,
                dim: look.dim,
                selected: peers.selected == Some(idx),
                widget_id: WidgetId::ModalProjectPeerRow(u8::try_from(idx).unwrap_or(u8::MAX)),
            }
        })
        .collect();
    let track = Rect::new(
        list_rect.right() - 8.0,
        list_rect.y + 4.0,
        4.0,
        list_rect.height - 8.0,
    );
    peers.scroll_track_rect = track;
    let (thumb_h, thumb_off) = thumb_for(track.height, total, VISIBLE_ROWS, peers.scroll_top);
    PeerListView {
        heading_rect,
        list_rect,
        focused: focused_ordinal == super::project_peers::PEER_LIST_ORDINAL && total > 0,
        rows,
        empty_lines: if total == 0 { &EMPTY_LINES } else { &[] },
        scrollable,
        scroll_track_rect: track,
        scroll_thumb_rect: Rect::new(track.x, track.y + thumb_off, track.width, thumb_h),
    }
}
