//! Draw walk for the P3 widget tree (spec §4.1). `walk_and_draw` iterates
//! `WidgetTree::nodes` in Z-order and dispatches each variant to the
//! matching `noriba-gallery` widget's own `draw` (or `draw_below_body` /
//! `draw_above_body` split, for the two nodes that host a live terminal
//! grid — see `main_terminal_container.rs` / `preview_card.rs`'s module
//! docs for why that split exists).
//!
//! Task 4 scaffold: built, unit-tested, but not yet called from
//! `App::render` — Task 5 does the cutover. `grid` is threaded through
//! every call site already so Task 5 only has to start passing `Some`.

use std::collections::HashMap;
use std::time::Instant;

use noriba_gallery::fonts::FontLoader;
use noriba_gallery::primitives::{
    BodyMdFontMetrics, DrawError, ElevationShadow, FocusRing, IconName, InteractionState,
    ModalButton, ModalButtonKind, Rect, RoundedRect, StrokeSpec, Text, TextAlign,
    TextField as GalleryTextField, pop_body_clip, push_body_clip,
};
use noriba_gallery::tokens::{Palette, Radius, Rgb, TextStyle};
use noriba_gallery::widgets::{
    IconButton, IconButtonSize, IconButtonVariant, MainTerminalContainer, ModalFrame,
    PreviewCard as GalleryPreviewCard, ProjectHeader, ProjectNode as GalleryProjectNode,
    ScaledTerminalRenderer, Sidebar, Splitter, TerminalListItem as GalleryTerminalListItem,
};
use noriba_render::GridPainter;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ROUNDED_RECT, ID2D1DeviceContext, ID2D1RenderTarget,
};
use windows::core::Interface;

use crate::animation::AnimationState;
use crate::composition::CompositionState;
use crate::hit_test::HitTestMap;
use crate::session::Session;
use crate::shadows::PhaseShadows;
use crate::state::ids::{ProjectId, TerminalId};
use crate::widget_id::{NewTerminalShell, ToastActionKind, WidgetId};

use super::node::{
    ButtonView, ModalFormView, PreviewCardLayout, ProjectRow, TerminalRow, TerminalSettingsView,
    TextFieldView, ToastNodeView,
};
use super::{WidgetNode, WidgetTree};

mod helpers;
use helpers::to_d2d_color;

mod sidebar;
use sidebar::{draw_sidebar, draw_splitter};

mod preview;
use preview::draw_preview_carousel;

mod main_terminal;
use main_terminal::{draw_empty_state, draw_main_terminal_container};

mod project_header;
use project_header::draw_project_header_bar;

mod toast;
use toast::{draw_hover_overlay, draw_toast_overlay};

mod modal;
use modal::{draw_modal, draw_modal_button, draw_modal_text_field, draw_scrim};

/// The App-owned bundle a live terminal grid is painted from. `None` at
/// every call site until `App::render` has an active session to hand in
/// (Task 5); `walk_and_draw` falls back to each widget's own fake
/// backdrop when it is absent, exactly like the gallery bin does.
///
/// Holds every live session (not just the active one) as of Task 12:
/// `MainTerminalContainer` looks up its own `active_terminal` id and
/// every `PreviewCard` looks up its own `tid`, both against the same
/// map — a HashMap borrow rather than a lookup-closure because `App`
/// already owns exactly this map (`sessions: HashMap<TerminalId,
/// Session>`) and handing out a reference to it is simpler than
/// threading a `dyn Fn` through every draw call for the same data.
pub struct GridDrawContext<'a> {
    pub painter: &'a mut GridPainter,
    pub sessions: &'a HashMap<TerminalId, Session>,
    pub blink_visible: bool,
    pub composition: Option<&'a CompositionState>,
}

/// Walk `tree.nodes` back-to-front, drawing each one. `grid` is consumed
/// by whichever node currently hosts the active terminal
/// (`WidgetNode::MainTerminalContainer`); every other variant ignores it.
/// `hits` accumulates every hit-testable sub-rect as each node is drawn,
/// in the same back-to-front order — see `HitTestMap::query` for how that
/// order determines which widget wins on overlap.
///
/// `modal_active` gates which widgets land in `hits`: once a modal is on
/// top (spec §9.2), everything underneath the scrim must stop being
/// clickable, so background nodes push their hit-rects into a throwaway
/// map instead of `hits` while `modal_active` is `true`, and only
/// `WidgetId::ModalScrim` / `ModalTextField` / `ModalPrimaryButton` /
/// `ModalSecondaryButton` / `ModalDestructiveButton` are pushed into the
/// real one — the latter four sourced from `WidgetNode::Modal`'s
/// `form_view` (populated by `Modal::build_form_view`, Task 9).
#[allow(clippy::too_many_arguments)]
pub fn walk_and_draw(
    tree: &WidgetTree,
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    fonts: &FontLoader,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    mut grid: Option<&mut GridDrawContext<'_>>,
    hits: &mut HitTestMap,
    modal_active: bool,
    bell_flash_alpha: Option<f32>,
) -> Result<(), DrawError> {
    let now = Instant::now();
    let mut background_hits = HitTestMap::new();
    for node in &tree.nodes {
        match node {
            WidgetNode::Sidebar { rect, project_rows } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_sidebar(
                    ctx,
                    fonts,
                    palette,
                    shadows,
                    animations,
                    now,
                    target,
                    *rect,
                    project_rows,
                )?
            }
            WidgetNode::Splitter { rect } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_splitter(ctx, palette, target, *rect)?
            }
            WidgetNode::ProjectHeaderBar {
                rect,
                pid,
                project_name,
                is_default,
            } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_project_header_bar(
                    ctx,
                    fonts,
                    palette,
                    animations,
                    now,
                    target,
                    *rect,
                    *pid,
                    project_name.as_deref(),
                    *is_default,
                )?
            }
            WidgetNode::PreviewCarousel {
                rect,
                viewport_rect,
                prev_rect,
                next_rect,
                cards,
                prev_enabled,
                next_enabled,
            } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_preview_carousel(
                    ctx,
                    fonts,
                    palette,
                    shadows,
                    animations,
                    now,
                    target,
                    grid.as_deref_mut(),
                    *rect,
                    *viewport_rect,
                    *prev_rect,
                    *next_rect,
                    cards,
                    *prev_enabled,
                    *next_enabled,
                )?
            }
            WidgetNode::MainTerminalContainer {
                rect,
                active_terminal,
                session_name,
            } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_main_terminal_container(
                    ctx,
                    fonts,
                    palette,
                    shadows,
                    animations,
                    now,
                    target,
                    grid.as_deref_mut(),
                    *rect,
                    *active_terminal,
                    session_name.as_deref(),
                    bell_flash_alpha,
                )?
            }
            WidgetNode::Empty { rect } => draw_empty_state(ctx, palette, *rect)?,
            WidgetNode::Scrim {
                rect,
                opacity,
                close_on_click: _,
            } => {
                draw_scrim(ctx, *rect, *opacity)?;
                if modal_active {
                    hits.push(*rect, 0.0, WidgetId::ModalScrim);
                }
            }
            WidgetNode::Modal {
                rect,
                form_view,
                animation_alpha,
                // Scale is intentionally not applied: `Modal::build_form_view`
                // positions the text field / buttons against the
                // *unscaled* `rect` (see `Modal::frame_rect`), and
                // `TextField::draw` / the manual button draw below have
                // no transform hook of their own. Scaling only the
                // background would pull it out from under children that
                // never moved, so the ~4% Opening/Closing scale (spec
                // §9.2) is dropped in favour of a pure alpha fade — the
                // brief's own documented fallback when scale can't be
                // applied cleanly.
                animation_scale: _,
            } => {
                draw_modal(
                    ctx,
                    fonts,
                    palette,
                    &shadows.level2,
                    *rect,
                    form_view,
                    *animation_alpha,
                )?;
                if modal_active {
                    // Panel itself claims hit tests inside its rounded
                    // rect first, so clicks that miss every control below
                    // still land on `WidgetId::ModalFrame` (a no-op action)
                    // rather than falling through to the scrim and closing
                    // the modal. Individual controls are pushed after this
                    // entry and win on overlap via reverse-Z resolution.
                    hits.push(*rect, ModalFrame::CORNER_RADIUS_DIP, WidgetId::ModalFrame);
                    match form_view.as_ref() {
                        ModalFormView::NameEntry {
                            text_field_view,
                            buttons,
                            ..
                        } => {
                            hits.push(text_field_view.rect, 0.0, text_field_view.widget_id);
                            for button in buttons {
                                hits.push(
                                    button.rect,
                                    Radius::Default.px(button.rect.height),
                                    button.widget_id,
                                );
                            }
                        }
                        ModalFormView::Confirm { buttons, .. } => {
                            for button in buttons {
                                hits.push(
                                    button.rect,
                                    Radius::Default.px(button.rect.height),
                                    button.widget_id,
                                );
                            }
                        }
                        ModalFormView::ShellPicker {
                            shell_buttons,
                            cancel_button,
                            ..
                        } => {
                            for button in shell_buttons {
                                hits.push(
                                    button.rect,
                                    Radius::Default.px(button.rect.height),
                                    button.widget_id,
                                );
                            }
                            hits.push(
                                cancel_button.rect,
                                Radius::Default.px(cancel_button.rect.height),
                                cancel_button.widget_id,
                            );
                        }
                        ModalFormView::TerminalSettings(view) => {
                            hits.push(view.font_filter.rect, 0.0, view.font_filter.widget_id);
                            hits.push(view.font_size.rect, 0.0, view.font_size.widget_id);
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
                                hits.push(*rect, Radius::Sm.px(rect.height), *wid);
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
                                hits.push(*rect, Radius::Sm.px(rect.height), *wid);
                            }
                            hits.push(
                                view.cursor_blink.0,
                                Radius::Sm.px(view.cursor_blink.0.height),
                                view.cursor_blink.4,
                            );
                            hits.push(
                                view.scheme_list_rect,
                                Radius::Sm.px(view.scheme_list_rect.height),
                                WidgetId::TerminalSettingsColorSchemeList,
                            );
                            for (rect, _, _, _, wid) in &view.scheme_rows {
                                hits.push(*rect, Radius::Sm.px(rect.height), *wid);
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
                                view.wsl_dnd.0,
                                Radius::Sm.px(view.wsl_dnd.0.height),
                                view.wsl_dnd.4,
                            );
                            hits.push(
                                view.bell_mode.0,
                                Radius::Sm.px(view.bell_mode.0.height),
                                view.bell_mode.4,
                            );
                            hits.push(
                                view.cancel_button.rect,
                                Radius::Default.px(view.cancel_button.rect.height),
                                view.cancel_button.widget_id,
                            );
                            hits.push(
                                view.save_button.rect,
                                Radius::Default.px(view.save_button.rect.height),
                                view.save_button.widget_id,
                            );
                        }
                    }
                }
            }
            WidgetNode::ToastOverlay { toasts } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_toast_overlay(ctx, fonts, palette, target, toasts)?;
            }
        }
    }
    Ok(())
}

/// Draws the Terminal Settings modal dialog layout (v0.4.0, spec §3.3).
fn draw_terminal_settings(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    frame: &ModalFrame,
    view: &TerminalSettingsView,
    alpha: f32,
) -> Result<(), DrawError> {
    let rect = frame.rect;
    let x0 = rect.x + ModalFrame::BODY_PADDING_DIP;
    let body_w = rect.width - ModalFrame::BODY_PADDING_DIP * 2.0;

    // ── 1. Font Section ──
    let mut cur_y = rect.y + 46.0;
    Text::new(
        Rect::new(x0, cur_y + 2.0, 90.0, 16.0),
        "Font Family",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    // Current font badge
    RoundedRect {
        rect: view.font_badge_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_mint_subtle, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.primary_teal,
            alpha: 0.6,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            view.font_badge_rect.x + 6.0,
            view.font_badge_rect.y + (view.font_badge_rect.height - 14.0) / 2.0,
            view.font_badge_rect.width - 12.0,
            14.0,
        ),
        view.selected_font.clone(),
        TextStyle::LabelSm,
        palette.primary_teal,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    Text::new(
        Rect::new(x0 + 320.0, cur_y + 2.0, 180.0, 16.0),
        "Size",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    // Search field
    draw_modal_text_field(ctx, fonts, palette, &view.font_filter)?;

    // Size field
    draw_modal_text_field(ctx, fonts, palette, &view.font_size)?;

    // Minus button
    RoundedRect {
        rect: view.size_minus_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            view.size_minus_rect.x,
            view.size_minus_rect.y + (view.size_minus_rect.height - 16.0) / 2.0,
            view.size_minus_rect.width,
            16.0,
        ),
        "-",
        TextStyle::LabelMd,
        palette.on_surface,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(ctx, fonts)?;
    if view.size_minus_focused {
        FocusRing::new(view.size_minus_rect, Radius::Sm).draw(ctx, palette)?;
    }

    // Plus button
    RoundedRect {
        rect: view.size_plus_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            view.size_plus_rect.x,
            view.size_plus_rect.y + (view.size_plus_rect.height - 16.0) / 2.0,
            view.size_plus_rect.width,
            16.0,
        ),
        "+",
        TextStyle::LabelMd,
        palette.on_surface,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(ctx, fonts)?;
    if view.size_plus_focused {
        FocusRing::new(view.size_plus_rect, Radius::Sm).draw(ctx, palette)?;
    }

    // Candidate list box
    RoundedRect {
        rect: view.candidate_list_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;

    for (row_rect, font_name, is_selected, _) in &view.candidate_rows {
        if *is_selected {
            RoundedRect {
                rect: *row_rect,
                radius: Radius::Sm,
                fill: Some((palette.surface_mint_subtle, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;
        }
        let text_color = if *is_selected {
            palette.primary_teal
        } else {
            palette.on_surface
        };
        Text::new(
            Rect::new(
                row_rect.x + 8.0,
                row_rect.y + (row_rect.height - 16.0) / 2.0,
                row_rect.width - 16.0,
                16.0,
            ),
            font_name.clone(),
            TextStyle::LabelMd,
            text_color,
        )
        .with_alpha(alpha)
        .draw(ctx, fonts)?;
    }

    // Candidate scrollbar track and thumb
    RoundedRect {
        rect: view.scroll_track_rect,
        radius: Radius::Full,
        fill: Some((palette.canvas_bg, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;

    RoundedRect {
        rect: view.scroll_thumb_rect,
        radius: Radius::Full,
        fill: Some((palette.on_surface_variant, 0.6)),
        stroke: None,
    }
    .draw(ctx)?;

    // ── 2. Cursor Section ──
    cur_y = rect.y + 208.0;
    Text::new(
        Rect::new(x0, cur_y, body_w, 16.0),
        "Cursor",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    for (btn_rect, label, is_active, is_focused, _) in &view.cursor_styles {
        let (fill, stroke, text_color) = if *is_active {
            (
                Some((palette.surface_mint_subtle, 1.0)),
                Some(StrokeSpec {
                    color: palette.primary_teal,
                    alpha: 1.0,
                    width_px: 1.5,
                }),
                palette.primary_teal,
            )
        } else {
            (
                Some((palette.surface_card, 1.0)),
                Some(StrokeSpec {
                    color: palette.outline_variant,
                    alpha: 1.0,
                    width_px: 1.0,
                }),
                palette.on_surface,
            )
        };
        RoundedRect {
            rect: *btn_rect,
            radius: Radius::Sm,
            fill,
            stroke,
        }
        .draw(ctx)?;
        Text::new(
            Rect::new(
                btn_rect.x,
                btn_rect.y + (btn_rect.height - 16.0) / 2.0,
                btn_rect.width,
                16.0,
            ),
            *label,
            TextStyle::LabelMd,
            text_color,
        )
        .with_align(TextAlign::Center)
        .with_alpha(alpha)
        .draw(ctx, fonts)?;
        if *is_focused {
            FocusRing::new(*btn_rect, Radius::Sm).draw(ctx, palette)?;
        }
    }

    // Cursor blink button
    let (blink_rect, blink_label, is_blinking, blink_focused, _) = &view.cursor_blink;
    let (fill, stroke, text_color) = if *is_blinking {
        (
            Some((palette.surface_mint_subtle, 1.0)),
            Some(StrokeSpec {
                color: palette.primary_teal,
                alpha: 1.0,
                width_px: 1.5,
            }),
            palette.primary_teal,
        )
    } else {
        (
            Some((palette.surface_card, 1.0)),
            Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
            palette.on_surface,
        )
    };
    RoundedRect {
        rect: *blink_rect,
        radius: Radius::Sm,
        fill,
        stroke,
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            blink_rect.x,
            blink_rect.y + (blink_rect.height - 16.0) / 2.0,
            blink_rect.width,
            16.0,
        ),
        blink_label.clone(),
        TextStyle::LabelMd,
        text_color,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(ctx, fonts)?;
    if *blink_focused {
        FocusRing::new(*blink_rect, Radius::Sm).draw(ctx, palette)?;
    }

    // ── 3. Terminal Color Scheme Section ──
    cur_y = rect.y + 266.0;
    Text::new(
        Rect::new(x0, cur_y, body_w, 16.0),
        "Terminal Color Scheme",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    // Scheme list container
    RoundedRect {
        rect: view.scheme_list_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;

    for (row_rect, display_name, dots, is_selected, _) in &view.scheme_rows {
        if *is_selected {
            RoundedRect {
                rect: *row_rect,
                radius: Radius::Sm,
                fill: Some((palette.surface_mint_subtle, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;
        }
        let text_color = if *is_selected {
            palette.primary_teal
        } else {
            palette.on_surface
        };

        // 3 preview dots
        let dot_diameter = 7.0;
        let dot_gap = 2.0;
        let dot_y = row_rect.y + (row_rect.height - dot_diameter) / 2.0;
        for (d, dot_rgb) in dots.iter().enumerate() {
            let dot_x = row_rect.x + 8.0 + d as f32 * (dot_diameter + dot_gap);
            let dot_rect = Rect::new(dot_x, dot_y, dot_diameter, dot_diameter);
            RoundedRect {
                rect: dot_rect,
                radius: Radius::Full,
                fill: Some((*dot_rgb, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;
        }

        let text_x = row_rect.x + 38.0;
        let text_w = (row_rect.width - 42.0).max(0.0);
        Text::new(
            Rect::new(
                text_x,
                row_rect.y + (row_rect.height - 16.0) / 2.0,
                text_w,
                16.0,
            ),
            *display_name,
            TextStyle::LabelMd,
            text_color,
        )
        .with_alpha(alpha)
        .draw(ctx, fonts)?;
    }

    // Scheme scrollbar track & thumb
    RoundedRect {
        rect: view.scheme_scroll_track_rect,
        radius: Radius::Full,
        fill: Some((palette.canvas_bg, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;

    RoundedRect {
        rect: view.scheme_scroll_thumb_rect,
        radius: Radius::Full,
        fill: Some((palette.on_surface_variant, 0.6)),
        stroke: None,
    }
    .draw(ctx)?;

    if view.scheme_list_focused {
        FocusRing::new(view.scheme_list_rect, Radius::Sm).draw(ctx, palette)?;
    }

    // Scheme palette preview box (right side)
    RoundedRect {
        rect: view.scheme_preview_box_rect,
        radius: Radius::Sm,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;

    Text::new(
        Rect::new(
            view.scheme_preview_box_rect.x + 8.0,
            view.scheme_preview_box_rect.y + 6.0,
            164.0,
            14.0,
        ),
        "Palette Preview (16 colors)",
        TextStyle::LabelSm,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    let chip_w = 17.0;
    let chip_h = 16.0;
    let chip_gap = 3.0;
    let chip_x0 = view.scheme_preview_box_rect.x + 10.0;
    let chip_y0 = view.scheme_preview_box_rect.y + 25.0;
    for i in 0..16 {
        let (row, col) = (i / 8, i % 8);
        let cx = chip_x0 + col as f32 * (chip_w + chip_gap);
        let cy = chip_y0 + row as f32 * (chip_h + chip_gap);
        RoundedRect {
            rect: Rect::new(cx, cy, chip_w, chip_h),
            radius: Radius::Sm,
            fill: Some((view.scheme_preview_palette[i], 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 0.5,
                width_px: 0.5,
            }),
        }
        .draw(ctx)?;
    }

    let sample_bg_rect = Rect::new(
        chip_x0,
        chip_y0 + 2.0 * (chip_h + chip_gap) + 4.0,
        157.0,
        18.0,
    );
    RoundedRect {
        rect: sample_bg_rect,
        radius: Radius::Sm,
        fill: Some((view.scheme_preview_bg, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(chip_x0 + 6.0, sample_bg_rect.y + 1.0, 145.0, 16.0),
        "noriba terminal",
        TextStyle::BodySm,
        view.scheme_preview_fg,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    // ── 4. Drag & Drop and Bell Notification Sections (2-column layout) ──
    cur_y = rect.y + 386.0;
    Text::new(
        Rect::new(x0, cur_y, 230.0, 16.0),
        "Drag & Drop",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    Text::new(
        Rect::new(x0 + 250.0, cur_y, 230.0, 16.0),
        "Bell Notification",
        TextStyle::LabelMd,
        palette.on_surface_variant,
    )
    .with_alpha(alpha)
    .draw(ctx, fonts)?;

    let (wsl_rect, wsl_label, is_enabled, wsl_focused, _) = &view.wsl_dnd;
    let (fill, stroke, text_color) = if *is_enabled {
        (
            Some((palette.surface_mint_subtle, 1.0)),
            Some(StrokeSpec {
                color: palette.primary_teal,
                alpha: 1.0,
                width_px: 1.5,
            }),
            palette.primary_teal,
        )
    } else {
        (
            Some((palette.surface_card, 1.0)),
            Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
            palette.on_surface_variant,
        )
    };
    RoundedRect {
        rect: *wsl_rect,
        radius: Radius::Sm,
        fill,
        stroke,
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            wsl_rect.x,
            wsl_rect.y + (wsl_rect.height - 16.0) / 2.0,
            wsl_rect.width,
            16.0,
        ),
        wsl_label.clone(),
        TextStyle::LabelMd,
        text_color,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(ctx, fonts)?;
    if *wsl_focused {
        FocusRing::new(*wsl_rect, Radius::Sm).draw(ctx, palette)?;
    }

    let (bell_rect, bell_label, is_bell_active, bell_focused, _) = &view.bell_mode;
    let (bell_fill, bell_stroke, bell_text_color) = if *is_bell_active {
        (
            Some((palette.surface_mint_subtle, 1.0)),
            Some(StrokeSpec {
                color: palette.primary_teal,
                alpha: 1.0,
                width_px: 1.5,
            }),
            palette.primary_teal,
        )
    } else {
        (
            Some((palette.surface_card, 1.0)),
            Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
            palette.on_surface_variant,
        )
    };
    RoundedRect {
        rect: *bell_rect,
        radius: Radius::Sm,
        fill: bell_fill,
        stroke: bell_stroke,
    }
    .draw(ctx)?;
    Text::new(
        Rect::new(
            bell_rect.x,
            bell_rect.y + (bell_rect.height - 16.0) / 2.0,
            bell_rect.width,
            16.0,
        ),
        bell_label.clone(),
        TextStyle::LabelMd,
        bell_text_color,
    )
    .with_align(TextAlign::Center)
    .with_alpha(alpha)
    .draw(ctx, fonts)?;
    if *bell_focused {
        FocusRing::new(*bell_rect, Radius::Sm).draw(ctx, palette)?;
    }

    // ── 5. Footer Buttons ──
    draw_modal_button(ctx, fonts, palette, &view.cancel_button)?;
    draw_modal_button(ctx, fonts, palette, &view.save_button)?;

    Ok(())
}

#[cfg(test)]
mod tests;
