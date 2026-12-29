//! v0.5.17: draws the reply panel node and pushes its hit targets. The node
//! is the tree's last but the tooltip, so these hits sit above the terminal
//! body's.

use noriba_gallery::widgets::RemoteInputPopover;
use noriba_messaging::mirror::InputKey;

use super::*;
use crate::widget_tree::node::RemoteInputPanelView;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_remote_input_panel(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    now: Instant,
    hits: &mut HitTestMap,
    view: &RemoteInputPanelView,
    caret_visible: bool,
) {
    let l = &view.layout;
    let radius = Radius::Sm;
    hits.push(
        l.frame,
        radius.px(l.frame.height),
        WidgetId::RemoteInputPanel,
    );
    hits.push(
        l.field,
        radius.px(l.field.height),
        WidgetId::RemoteInputField,
    );
    let mut buttons: Vec<(Rect, WidgetId)> = l
        .keys
        .iter()
        .zip(InputKey::ALL)
        .map(|(rect, key)| (*rect, WidgetId::RemoteInputKey(key)))
        .collect();
    buttons.push((l.send, WidgetId::RemoteInputSend));
    buttons.push((l.close, WidgetId::RemoteInputClose));
    for (rect, id) in &buttons {
        hits.push(*rect, radius.px(rect.height), id.clone());
    }

    // The caret follows the blink phase the terminal cursor uses.
    let mut field = view.field.clone();
    field.caret_visible = caret_visible;
    RemoteInputPopover {
        layout: l,
        field: &field,
        keys_enabled: view.keys_enabled,
        edit_keys_enabled: view.edit_keys_enabled,
        send_enabled: view.send_enabled,
        status: view.status.as_ref(),
    }
    .draw(canvas, fonts, palette, &shadows.level2);

    for (rect, id) in buttons {
        let enabled = match id {
            WidgetId::RemoteInputKey(key) if key.is_edit() => view.edit_keys_enabled,
            WidgetId::RemoteInputKey(_) => view.keys_enabled,
            WidgetId::RemoteInputSend => view.send_enabled,
            _ => true,
        };
        if enabled {
            draw_hover_overlay(
                canvas,
                palette,
                rect,
                radius,
                animations.hover_value(id, now),
            );
        }
    }
}
