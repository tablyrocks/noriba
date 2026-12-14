use super::*;
use crate::state::modal::terminal_settings::SettingsTab;
use crate::widget_tree::node::StopRowView;

/// Full-viewport dim behind an open inline modal (spec §9.2): a flat `palette.scrim`
/// fill at `0.4 * opacity`, `opacity` being `Modal::scrim_opacity`'s
/// wall-clock fade so the scrim and the modal above it fade in/out
/// together. Not used for a native modal window (v0.4.19), whose owner is
/// disabled instead.
pub(super) fn draw_scrim(canvas: &mut dyn Canvas, rect: Rect, opacity: f32, palette: &Palette) {
    let alpha = (0.4 * opacity).clamp(0.0, 1.0);
    canvas.fill_rect(Bounds::from(rect), to_color(palette.scrim, alpha));
}

fn modal_title(form_view: &ModalFormView) -> &str {
    match form_view {
        ModalFormView::NameEntry { title, .. } => title,
        ModalFormView::Confirm { title, .. } => title,
        ModalFormView::ShellPicker { title, .. } => title,
        ModalFormView::TerminalSettings(view) => &view.title,
    }
}

/// The topmost inline modal dialog (spec §9.2): shadow + rounded
/// background, then `draw_modal_contents`. `alpha` is
/// `Modal::scrim_opacity` applied to the frame background and to every
/// piece of drawn text; see the call site in `walk_and_draw` for why the
/// animation's ~4% scale is not also applied here.
pub(super) fn draw_modal(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadow: &ElevationShadow,
    rect: Rect,
    form_view: &ModalFormView,
    alpha: f32,
) {
    shadow.draw(canvas, rect);

    // `ModalFrame::CORNER_RADIUS_DIP` (12px) has no matching `Radius`
    // enum preset, so the background is filled directly rather than via
    // `RoundedRect`.
    canvas.fill_rounded_rect(
        Bounds::from(rect),
        ModalFrame::CORNER_RADIUS_DIP,
        &Paint::Solid(to_color(palette.surface, alpha)),
    );
    draw_modal_contents(canvas, fonts, palette, rect, form_view, alpha);
}

/// A modal drawn into its own native window (v0.4.19, Windows): the whole
/// `size_dip` client area is the frame, so the background is a plain fill
/// (DWM draws the border and the drop shadow) and the contents are the
/// inline modal's. Every hit region is pushed into `hits` in the window's
/// client coordinates, through the same `push_modal_hits` the inline modal
/// uses.
pub fn draw_modal_window(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    form_view: &ModalFormView,
    size_dip: (f32, f32),
    hits: &mut HitTestMap,
) {
    let rect = Rect::new(0.0, 0.0, size_dip.0, size_dip.1);
    canvas.fill_rect(Bounds::from(rect), to_color(palette.surface, 1.0));
    draw_modal_contents(canvas, fonts, palette, rect, form_view, 1.0);
    push_modal_hits(hits, rect, form_view);
}

/// Title, then the form's text field / body / buttons, inside the frame
/// `rect` (inline: centred in the viewport; native: the client area).
fn draw_modal_contents(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    rect: Rect,
    form_view: &ModalFormView,
    alpha: f32,
) {
    let frame = ModalFrame {
        rect,
        title: modal_title(form_view).to_string(),
    };
    let title_rect = frame.title_rect();
    Text::new(
        Rect::new(
            title_rect.x + ModalFrame::BODY_PADDING_DIP,
            title_rect.y + ModalFrame::TITLE_TOP_PADDING_DIP,
            (title_rect.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
            (title_rect.height - ModalFrame::TITLE_TOP_PADDING_DIP).max(0.0),
        ),
        frame.title.clone(),
        TextStyle::HeadlineSm,
        palette.on_surface,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);

    match form_view {
        ModalFormView::NameEntry {
            text_field_view,
            passcode_field_view,
            buttons,
            generate_button,
            error_text,
            error_rect,
            peers,
            ..
        } => {
            draw_modal_text_field(canvas, fonts, palette, text_field_view);
            draw_modal_text_field(canvas, fonts, palette, passcode_field_view);
            draw_modal_button(canvas, fonts, palette, generate_button);
            if let Some(peers) = peers {
                super::project_peers::draw_project_peers(canvas, fonts, palette, peers, alpha);
            }
            if let Some(msg) = error_text {
                draw_modal_field_error(canvas, fonts, palette, *error_rect, msg);
            }
            for button in buttons {
                draw_modal_button(canvas, fonts, palette, button);
            }
        }
        ModalFormView::Confirm {
            body_lines,
            mono_from,
            buttons,
            field,
            stop,
            host,
            ..
        } => {
            if host.is_empty() {
                draw_modal_body_lines(
                    canvas, fonts, palette, &frame, body_lines, *mono_from, alpha,
                );
            } else {
                super::modal_host::draw_modal_body_with_host(
                    canvas, fonts, palette, &frame, body_lines, host, alpha,
                );
            }
            if let Some(field) = field {
                draw_modal_text_field(canvas, fonts, palette, field);
            }
            if let Some(row) = stop {
                draw_stop_row(canvas, fonts, palette, row, alpha);
            }
            for button in buttons {
                draw_modal_button(canvas, fonts, palette, button);
            }
        }
        ModalFormView::ShellPicker {
            prompt,
            shell_buttons,
            cancel_button,
            notes,
            notes_rect,
            ..
        } => {
            draw_modal_body_lines(
                canvas,
                fonts,
                palette,
                &frame,
                std::slice::from_ref(prompt),
                None,
                alpha,
            );
            for button in shell_buttons {
                draw_modal_button(canvas, fonts, palette, button);
            }
            let line_h = TextStyle::BodyMd.line_height_px();
            for (i, note) in notes.iter().enumerate() {
                Text::new(
                    Rect::new(
                        notes_rect.x,
                        notes_rect.y
                            + i as f32 * (line_h + crate::state::modal::PICKER_NOTE_GAP_DIP),
                        notes_rect.width,
                        line_h,
                    ),
                    note.clone(),
                    TextStyle::BodyMd,
                    palette.on_surface_variant,
                )
                .centered()
                .with_alpha(alpha)
                .draw(canvas, fonts);
            }
            draw_modal_button(canvas, fonts, palette, cancel_button);
        }
        ModalFormView::TerminalSettings(view) => {
            draw_terminal_settings(canvas, fonts, palette, &frame, view, alpha);
        }
    }
}

/// Every hit region of a modal whose frame is `rect`, shared by the inline
/// and the native modal so the two can never disagree. The panel itself is
/// pushed first, so clicks that miss every control still land on
/// `WidgetId::ModalFrame` (a no-op action) rather than falling through to
/// the scrim and closing the modal. Individual controls are pushed after it
/// and win on overlap via reverse-Z resolution.
pub(super) fn push_modal_hits(hits: &mut HitTestMap, rect: Rect, form_view: &ModalFormView) {
    hits.push(rect, ModalFrame::CORNER_RADIUS_DIP, WidgetId::ModalFrame);
    let button = |hits: &mut HitTestMap, b: &ButtonView| {
        hits.push(
            b.rect,
            Radius::Default.px(b.rect.height),
            b.widget_id.clone(),
        );
    };
    match form_view {
        ModalFormView::NameEntry {
            text_field_view,
            passcode_field_view,
            buttons,
            generate_button,
            peers,
            ..
        } => {
            button(hits, generate_button);
            hits.push(text_field_view.rect, 0.0, text_field_view.widget_id.clone());
            hits.push(
                passcode_field_view.rect,
                0.0,
                passcode_field_view.widget_id.clone(),
            );
            if let Some(peers) = peers {
                // An empty list has no focus stop, so its frame takes no click.
                if !peers.rows.is_empty() {
                    hits.push(
                        peers.list_rect,
                        Radius::Sm.px(peers.list_rect.height),
                        WidgetId::ModalProjectPeerList,
                    );
                }
                for row in &peers.rows {
                    hits.push(
                        row.rect,
                        Radius::Sm.px(row.rect.height),
                        row.widget_id.clone(),
                    );
                }
                if peers.scrollable {
                    // Wider than the thumb (as the Network list's), and pushed after the rows so it wins.
                    hits.push(
                        Rect::new(
                            peers.list_rect.right() - 16.0,
                            peers.list_rect.y,
                            16.0,
                            peers.list_rect.height,
                        ),
                        0.0,
                        WidgetId::ModalProjectPeerScrollbar,
                    );
                }
            }
            for b in buttons {
                button(hits, b);
            }
        }
        ModalFormView::Confirm {
            buttons,
            field,
            stop,
            ..
        } => {
            if let Some(f) = field {
                hits.push(f.rect, 0.0, f.widget_id.clone());
            }
            if let Some(row) = stop {
                hits.push(
                    row.rect,
                    Radius::Sm.px(row.rect.height),
                    row.widget_id.clone(),
                );
            }
            for b in buttons {
                button(hits, b);
            }
        }
        ModalFormView::ShellPicker {
            shell_buttons,
            cancel_button,
            ..
        } => {
            for b in shell_buttons {
                button(hits, b);
            }
            button(hits, cancel_button);
        }
        ModalFormView::TerminalSettings(view) => {
            for (rect, _, _, _, wid) in &view.tabs {
                hits.push(*rect, Radius::Sm.px(rect.height), wid.clone());
            }
            // v0.5.3: only the current tab's controls take clicks.
            match view.tab {
                SettingsTab::Terminal => {
                    hits.push(
                        view.font_filter.rect,
                        0.0,
                        view.font_filter.widget_id.clone(),
                    );
                    hits.push(view.font_size.rect, 0.0, view.font_size.widget_id.clone());
                    hits.push(
                        view.size_minus_rect,
                        Radius::Sm.px(view.size_minus_rect.height),
                        WidgetId::TerminalSettingsFontSizeMinus,
                    );
                    hits.push(
                        view.size_plus_rect,
                        Radius::Sm.px(view.size_plus_rect.height),
                        WidgetId::TerminalSettingsFontSizePlus,
                    );
                    hits.push(
                        view.candidate_list_rect,
                        Radius::Sm.px(view.candidate_list_rect.height),
                        WidgetId::TerminalSettingsFontList,
                    );
                    for (rect, _, _, wid) in &view.candidate_rows {
                        hits.push(*rect, Radius::Sm.px(rect.height), wid.clone());
                    }
                    let scrollbar_hit_rect = Rect::new(
                        view.candidate_list_rect.right() - 16.0,
                        view.candidate_list_rect.y,
                        16.0,
                        view.candidate_list_rect.height,
                    );
                    hits.push(
                        scrollbar_hit_rect,
                        0.0,
                        WidgetId::TerminalSettingsFontScrollbar,
                    );
                    for (rect, _, _, _, wid) in &view.cursor_styles {
                        hits.push(*rect, Radius::Sm.px(rect.height), wid.clone());
                    }
                    hits.push(
                        view.cursor_blink.0,
                        Radius::Sm.px(view.cursor_blink.0.height),
                        view.cursor_blink.4.clone(),
                    );
                    hits.push(
                        view.scheme_list_rect,
                        Radius::Sm.px(view.scheme_list_rect.height),
                        WidgetId::TerminalSettingsColorSchemeList,
                    );
                    for (rect, _, _, _, wid) in &view.scheme_rows {
                        hits.push(*rect, Radius::Sm.px(rect.height), wid.clone());
                    }
                    let scheme_scrollbar_hit_rect = Rect::new(
                        view.scheme_list_rect.right() - 16.0,
                        view.scheme_list_rect.y,
                        16.0,
                        view.scheme_list_rect.height,
                    );
                    hits.push(
                        scheme_scrollbar_hit_rect,
                        0.0,
                        WidgetId::TerminalSettingsColorSchemeScrollbar,
                    );
                    hits.push(
                        view.bottom_left.0,
                        Radius::Sm.px(view.bottom_left.0.height),
                        view.bottom_left.4.clone(),
                    );
                    for toggle in [&view.copy_on_select, &view.right_click_paste] {
                        hits.push(toggle.0, Radius::Sm.px(toggle.0.height), toggle.4.clone());
                    }
                }
                SettingsTab::Appearance => {
                    for (rect, _, _, _, wid) in &view.theme_modes {
                        hits.push(*rect, Radius::Sm.px(rect.height), wid.clone());
                    }
                    for tile in &view.theme_tiles {
                        hits.push(tile.rect, 0.0, tile.widget_id.clone());
                    }
                }
                SettingsTab::WebBrowser => {
                    for toggle in view
                        .open_links_in
                        .iter()
                        .chain(std::iter::once(&view.clear_browser_data))
                    {
                        hits.push(toggle.0, Radius::Sm.px(toggle.0.height), toggle.4.clone());
                    }
                }
                SettingsTab::Network => {
                    let net = &view.network;
                    // An empty list has no focus stop, so its frame takes no click.
                    if !net.rows.is_empty() {
                        hits.push(
                            net.list_rect,
                            Radius::Sm.px(net.list_rect.height),
                            WidgetId::ModalNetworkPeerList,
                        );
                    }
                    for (i, row) in net.rows.iter().enumerate() {
                        // The row body first, so its ✕ (pushed after) wins where they overlap.
                        let idx = match row.remove_id {
                            WidgetId::ModalNetworkPeerRemove(idx) => idx,
                            _ => i as u8,
                        };
                        hits.push(
                            row.rect,
                            Radius::Sm.px(row.rect.height),
                            WidgetId::ModalNetworkPeerRow(idx),
                        );
                        hits.push(
                            row.remove_rect,
                            Radius::Sm.px(row.remove_rect.height),
                            row.remove_id.clone(),
                        );
                    }
                    if net.scrollable {
                        // Wider than the thumb (as the font list's), and pushed after the rows so it wins.
                        hits.push(
                            Rect::new(
                                net.list_rect.right() - 16.0,
                                net.list_rect.y,
                                16.0,
                                net.list_rect.height,
                            ),
                            0.0,
                            WidgetId::ModalNetworkScrollbar,
                        );
                    }
                    hits.push(net.field.rect, 0.0, net.field.widget_id.clone());
                    button(hits, &net.add_button);
                    hits.push(net.port_field.rect, 0.0, net.port_field.widget_id.clone());
                }
                SettingsTab::Notifications => {
                    hits.push(
                        view.bell_mode.0,
                        Radius::Sm.px(view.bell_mode.0.height),
                        view.bell_mode.4.clone(),
                    );
                    // v0.5.2: Hide Message takes clicks only while the master toggle is on.
                    hits.push(
                        view.os_notifications.0,
                        Radius::Sm.px(view.os_notifications.0.height),
                        view.os_notifications.4.clone(),
                    );
                    if view.hide_message_enabled {
                        hits.push(
                            view.hide_message.0,
                            Radius::Sm.px(view.hide_message.0.height),
                            view.hide_message.4.clone(),
                        );
                    }
                }
            }
            button(hits, &view.cancel_button);
            button(hits, &view.save_button);
        }
    }
}

/// Draws a modal's name-entry field by rebuilding a throwaway
/// `noriba_gallery::primitives::TextField` from the render-time
/// `TextFieldView` snapshot and reusing its own `draw` — the two share
/// every field `TextField::draw` reads (`rect`/`text`/`cursor_pos`/
/// `selection`/`focused`/`placeholder`/`ime`). `TextField::draw` has no
/// alpha parameter, so this always paints at full opacity even while the
/// surrounding frame is still fading in — an acceptable trade-off given
/// the fade is ~140ms.
pub(super) fn draw_modal_text_field(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    view: &TextFieldView,
) {
    let mut field = GalleryTextField {
        rect: view.rect,
        text: view.text.clone(),
        cursor_pos: view.cursor_pos,
        selection: view.selection.clone(),
        focused: view.focused,
        placeholder: view.placeholder.clone(),
        ime: view.ime.clone(),
        max_len: None,
        masked: view.masked,
        reveal_hash: None,
        scroll_offset_dip: view.scroll_offset_dip,
        caret_visible: true,
    };
    let metrics = BodyMdCaretMetrics(fonts);
    field.draw(canvas, fonts, palette, &metrics);
    // The copy may hold a passcode; wipe it as the view itself is wiped on drop.
    zeroize::Zeroize::zeroize(&mut field.text);
    if view.focused {
        FocusRing::new(view.rect, Radius::Sm).draw(canvas, palette);
    }
}

/// Draws a name-conflict validation message (Manual QA finding B7) so a
/// disabled Create/Save button has a visible reason rather than just
/// silently refusing to enable. The rect comes from the layout
/// (`Modal::build_form_view`), under the last field of the form.
pub(super) fn draw_modal_field_error(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    rect: Rect,
    message: &str,
) {
    Text::new(rect, message.to_string(), TextStyle::BodyMd, palette.danger).draw(canvas, fonts);
}

/// The page dialog checkbox row: a box (filled when checked) and its label.
fn draw_stop_row(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    row: &StopRowView,
    alpha: f32,
) {
    let box_px = 16.0;
    RoundedRect {
        rect: Rect::new(row.rect.x, row.rect.y, box_px, box_px),
        radius: Radius::Sm,
        fill: row.checked.then_some((palette.primary, alpha)),
        stroke: Some(StrokeSpec {
            color: palette.outline,
            alpha,
            width_px: 1.5,
        }),
    }
    .draw(canvas);
    let lh = TextStyle::LabelMd.line_height_px();
    Text::new(
        Rect::new(
            row.rect.x + box_px + 8.0,
            row.rect.y + (box_px - lh) / 2.0,
            (row.rect.width - box_px - 8.0).max(0.0),
            lh,
        ),
        row.label,
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(canvas, fonts);
    if row.focused {
        FocusRing::new(row.rect, Radius::Sm).draw(canvas, palette);
    }
}

/// Draws one modal footer button (spec §9.2 `ModalButton`) by rebuilding
/// a throwaway `noriba_gallery::primitives::ModalButton` from the
/// render-time `ButtonView` snapshot — mirrors `draw_modal_text_field`'s
/// approach. `ModalButton` has no `draw` of its own (Task 1 only gave it
/// `fill_color`/`text_color`/`hit_test`), so this composes `RoundedRect`
/// + `Text` directly instead.
pub(super) fn draw_modal_button(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    button: &ButtonView,
) {
    let btn = ModalButton {
        rect: button.rect,
        label: button.label.clone(),
        kind: button.kind,
        enabled: button.enabled,
        focused: button.focused,
        interaction: if button.enabled {
            InteractionState::Idle
        } else {
            InteractionState::Disabled
        },
    };
    // Secondary buttons have no fill contrast against the modal
    // background (both are `surface`), so unlike Primary/Destructive
    // they need a stroke drawn unconditionally — not just when the
    // FocusRing happens to be covering the same button.
    let stroke = match btn.kind {
        ModalButtonKind::Secondary => Some(StrokeSpec {
            color: palette.primary,
            alpha: 1.0,
            width_px: 2.0,
        }),
        ModalButtonKind::Primary | ModalButtonKind::Destructive => None,
    };
    RoundedRect {
        rect: btn.rect,
        radius: Radius::Sm,
        fill: Some((btn.fill_color(palette), if btn.enabled { 1.0 } else { 0.5 })),
        stroke,
    }
    .draw(canvas);

    let line_h = TextStyle::LabelLg.line_height_px();
    Text::new(
        Rect::new(
            btn.rect.x,
            btn.rect.y + (btn.rect.height - line_h) / 2.0,
            btn.rect.width,
            line_h,
        ),
        btn.label.clone(),
        TextStyle::LabelLg,
        btn.text_color(palette),
    )
    .with_align(TextAlign::Center)
    .draw(canvas, fonts);

    if btn.focused {
        FocusRing::new(btn.rect, Radius::Sm).draw(canvas, palette);
    }
}

/// Draws a confirm modal's body copy (spec §9.2), one `Text` per line
/// starting just below the frame's title, inside its `body_rect`.
pub(super) fn draw_modal_body_lines(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    frame: &ModalFrame,
    body_lines: &[String],
    mono_from: Option<usize>,
    alpha: f32,
) {
    let body = frame.body_rect();
    let line_h = TextStyle::BodyMd.line_height_px();
    let mut y = body.y + ModalFrame::BODY_PADDING_DIP;
    for (i, line) in body_lines.iter().enumerate() {
        // Target lines: monospace, so the 44-cell wrap fits the body and
        // nothing is middle-elided.
        let style = if mono_from.is_some_and(|m| i >= m) {
            TextStyle::CodeBody
        } else {
            TextStyle::BodyMd
        };
        Text::new(
            Rect::new(
                body.x + ModalFrame::BODY_PADDING_DIP,
                y,
                (body.width - ModalFrame::BODY_PADDING_DIP * 2.0).max(0.0),
                line_h,
            ),
            line.clone(),
            style,
            palette.on_surface,
        )
        .with_alpha(alpha)
        .draw(canvas, fonts);
        y += line_h + 4.0;
    }
}
