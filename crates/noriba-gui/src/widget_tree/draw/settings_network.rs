//! #375: the Settings modal's Network tab (spec 5.5, 5.6). Every position comes from `NetworkTabView`, built to
//! match the gallery mockup (`noriba-gallery` `terminal_settings_network.rs`), whose look this draws.

use noriba_gallery::primitives::{Icon, IconName};
use noriba_gallery::tokens::Rgb;

use super::modal::{draw_modal_button, draw_modal_text_field};
use super::*;
use crate::state::modal::terminal_settings::PeerTone;
use crate::widget_tree::node::{NetworkRowView, NetworkTabView};

/// The text colour and alpha of a tone; every colour comes from the palette.
fn tone_color(palette: &Palette, tone: PeerTone) -> (Rgb, f32) {
    match tone {
        PeerTone::Normal => (palette.on_surface_variant, 1.0),
        PeerTone::Dim => (palette.on_surface_variant, 0.6),
        PeerTone::Error => (palette.error, 1.0),
        PeerTone::Warning => (palette.attention, 1.0),
        PeerTone::Success => (palette.status_success, 1.0),
    }
}

/// Draws the Network tab: the peer list inside its frame, the name field with Add and its error, the lookup port
/// with its state.
pub(super) fn draw_network_tab(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    view: &NetworkTabView,
    alpha: f32,
) {
    Text::new(
        view.heading_rect,
        "Other PCs (found without mDNS, e.g. over Tailscale)",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);

    RoundedRect {
        rect: view.list_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(canvas);
    for row in &view.rows {
        draw_peer_row(canvas, fonts, palette, view, row, alpha);
    }
    if view.scrollable {
        RoundedRect {
            rect: view.scroll_track_rect,
            radius: Radius::Full,
            fill: Some((palette.canvas, 1.0)),
            stroke: None,
        }
        .draw(canvas);
        RoundedRect {
            rect: view.scroll_thumb_rect,
            radius: Radius::Full,
            fill: Some((palette.on_surface_variant, 0.6)),
            stroke: None,
        }
        .draw(canvas);
    }
    if view.list_focused {
        FocusRing::new(view.list_rect, Radius::Sm).draw(canvas, palette);
    }

    draw_modal_text_field(canvas, fonts, palette, &view.field);
    draw_modal_button(canvas, fonts, palette, &view.add_button);
    if let Some(error) = &view.error {
        Text::new(
            view.error_rect,
            error.clone(),
            TextStyle::BodySm,
            palette.error,
        )
        .with_alpha(alpha)
        .draw(canvas, fonts);
    }

    Text::new(
        view.port_label_rect,
        "Lookup port",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);
    draw_modal_text_field(canvas, fonts, palette, &view.port_field);
    let (port_text, port_tone) = view.port_state;
    let (port_color, port_alpha) = tone_color(palette, port_tone);
    Text::new(
        view.port_state_rect,
        port_text,
        TextStyle::LabelMd,
        port_color,
    )
    .with_alpha(port_alpha * alpha)
    .draw(canvas, fonts);
    Text::new(
        view.hint_rect,
        "Use the same port on every PC.",
        TextStyle::BodySm,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);
}

/// One row: the name with its IPs under it, the state text (and its note) right-aligned, and the ✕ button. The
/// state text and the ✕ share one vertical centre (row top + 18).
fn draw_peer_row(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    view: &NetworkTabView,
    row: &NetworkRowView,
    alpha: f32,
) {
    if row.selected {
        RoundedRect {
            rect: row.rect,
            radius: Radius::Sm,
            fill: Some((palette.surface_subtle, 1.0)),
            stroke: None,
        }
        .draw(canvas);
    }
    let x = view.list_rect.x + 10.0;
    let top = row.rect.y;
    Text::new(
        Rect::new(x, top + 3.0, 240.0, 18.0),
        row.name.clone(),
        TextStyle::BodyMd,
        palette.on_surface,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);
    if !row.look.ips.is_empty() {
        Text::new(
            Rect::new(x, top + 20.0, 240.0, 14.0),
            row.look.ips.clone(),
            TextStyle::BodySm,
            palette.on_surface_variant,
        )
        .with_alpha(alpha)
        .draw(canvas, fonts);
    }
    let state_w = 190.0;
    let state_x = row.remove_rect.x - 8.0 - state_w;
    let (state_color, state_alpha) = tone_color(palette, row.look.tone);
    Text::new(
        Rect::new(state_x, top + 9.0, state_w, 18.0),
        row.look.state.clone(),
        TextStyle::LabelMd,
        state_color,
    )
    .with_alpha(state_alpha * alpha)
    .with_align(TextAlign::Trailing)
    .draw(canvas, fonts);
    if let Some(note) = &row.look.note {
        Text::new(
            Rect::new(state_x, top + 22.0, state_w, 14.0),
            note.clone(),
            TextStyle::BodySm,
            palette.on_surface_variant,
        )
        .with_alpha(0.6 * alpha)
        .with_align(TextAlign::Trailing)
        .draw(canvas, fonts);
    }
    RoundedRect {
        rect: row.remove_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(canvas);
    Icon::new(
        row.remove_rect,
        IconName::Close,
        16.0,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);
    if row.remove_focused {
        FocusRing::new(row.remove_rect, Radius::Sm).draw(canvas, palette);
    }
}
