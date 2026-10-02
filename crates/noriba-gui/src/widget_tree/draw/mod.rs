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

use noriba_gallery::primitives::{
    BodyMdCaretMetrics, ElevationShadow, FocusRing, IconName, InteractionState, ModalButton,
    ModalButtonKind, Rect, RoundedRect, StrokeSpec, Text, TextAlign, TextField as GalleryTextField,
};
use noriba_gallery::tokens::{Palette, Radius, Rgb, TextStyle};
use noriba_gallery::ui_fonts::UiFonts;
use noriba_gallery::widgets::{
    IconButton, IconButtonSize, IconButtonVariant, MainTerminalContainer, ModalFrame,
    PreviewCard as GalleryPreviewCard, ProjectHeader, ProjectNode as GalleryProjectNode,
    ScaledTerminalRenderer, Sidebar, Splitter, StatusLabel, TerminalBadges,
    TerminalListItem as GalleryTerminalListItem,
};
use noriba_render::{Bounds, Canvas, ClipShape, GridPainter, Paint};

use crate::animation::AnimationState;
use crate::composition::CompositionState;
use crate::hit_test::HitTestMap;
use crate::session::Session;
use crate::shadows::PhaseShadows;
use crate::state::ids::{ProjectId, TerminalId};
use crate::widget_id::{ToastActionKind, WidgetId};

use super::node::{
    ButtonView, ModalFormView, PreviewCardLayout, ProjectRow, TerminalRow, TerminalSettingsView,
    TextFieldView, ToastNodeView,
};
use super::{WidgetNode, WidgetTree};

mod helpers;
use helpers::to_color;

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
#[cfg_attr(target_os = "windows", allow(unused_imports))]
use modal::draw_modal;
pub use modal::{draw_modal_window, modal_title_for_window, modal_window_origin};

mod terminal_settings;
use terminal_settings::draw_terminal_settings;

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
    /// v0.4.7: mirrors `AppState.window_state.focused`. Determines
    /// whether the cursor is drawn filled (focused) or hollow (unfocused).
    pub window_focused: bool,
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
///
/// `now` is the frame's timestamp, supplied by the caller (`App::render`
/// passes the one it already computed) so every time-driven visual in the
/// walk (hover fades, gradient bars, toast timers) reads one clock and a
/// snapshot harness can draw the same frame repeatedly.
#[allow(clippy::too_many_arguments)]
pub fn walk_and_draw(
    tree: &WidgetTree,
    canvas: &mut dyn Canvas,
    now: Instant,
    palette: &Palette,
    fonts: &UiFonts,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    mut grid: Option<&mut GridDrawContext<'_>>,
    hits: &mut HitTestMap,
    modal_active: bool,
    bell_flash_alpha: Option<f32>,
) {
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
                    canvas,
                    fonts,
                    palette,
                    shadows,
                    animations,
                    now,
                    target,
                    *rect,
                    project_rows,
                )
            }
            WidgetNode::Splitter { rect } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_splitter(canvas, palette, target, *rect)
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
                    canvas,
                    fonts,
                    palette,
                    animations,
                    now,
                    target,
                    *rect,
                    *pid,
                    project_name.as_deref(),
                    *is_default,
                )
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
                    canvas,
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
                )
            }
            WidgetNode::MainTerminalContainer {
                rect,
                active_terminal,
                session_name,
                status_label,
            } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_main_terminal_container(
                    canvas,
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
                    status_label.clone(),
                )
            }
            WidgetNode::Empty { rect } => draw_empty_state(canvas, palette, *rect),
            WidgetNode::Scrim {
                rect,
                opacity: _,
                close_on_click: _,
            } => {
                // v0.4.19: Native modal window replaces the full-viewport scrim overlay.
                // Main window continues drawing background normally without dimming.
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
                // On Windows, modal dialogs are rendered in dedicated native modal windows
                // (spec §1.1). Inline drawing in the main window is skipped to avoid double-rendering
                // and resolve the airspace occlusion issue.
                #[cfg(not(target_os = "windows"))]
                {
                    draw_modal(
                        canvas,
                        fonts,
                        palette,
                        &shadows.level2,
                        *rect,
                        form_view,
                        *animation_alpha,
                    );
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
                                hits.push(
                                    text_field_view.rect,
                                    0.0,
                                    text_field_view.widget_id.clone(),
                                );
                                for button in buttons {
                                    hits.push(
                                        button.rect,
                                        Radius::Default.px(button.rect.height),
                                        button.widget_id.clone(),
                                    );
                                }
                            }
                            ModalFormView::Confirm { buttons, .. } => {
                                for button in buttons {
                                    hits.push(
                                        button.rect,
                                        Radius::Default.px(button.rect.height),
                                        button.widget_id.clone(),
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
                                        button.widget_id.clone(),
                                    );
                                }
                                hits.push(
                                    cancel_button.rect,
                                    Radius::Default.px(cancel_button.rect.height),
                                    cancel_button.widget_id.clone(),
                                );
                            }
                            ModalFormView::TerminalSettings(view) => {
                                hits.push(
                                    view.font_filter.rect,
                                    0.0,
                                    view.font_filter.widget_id.clone(),
                                );
                                hits.push(
                                    view.font_size.rect,
                                    0.0,
                                    view.font_size.widget_id.clone(),
                                );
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
                                hits.push(
                                    view.bell_mode.0,
                                    Radius::Sm.px(view.bell_mode.0.height),
                                    view.bell_mode.4.clone(),
                                );
                                for toggle in [&view.copy_on_select, &view.right_click_paste] {
                                    hits.push(
                                        toggle.0,
                                        Radius::Sm.px(toggle.0.height),
                                        toggle.4.clone(),
                                    );
                                }
                                hits.push(
                                    view.cancel_button.rect,
                                    Radius::Default.px(view.cancel_button.rect.height),
                                    view.cancel_button.widget_id.clone(),
                                );
                                hits.push(
                                    view.save_button.rect,
                                    Radius::Default.px(view.save_button.rect.height),
                                    view.save_button.widget_id.clone(),
                                );
                            }
                        }
                    }
                }
                #[cfg(target_os = "windows")]
                {
                    let _ = (
                        &canvas,
                        fonts,
                        palette,
                        shadows,
                        rect,
                        form_view,
                        animation_alpha,
                        modal_active,
                        &hits,
                    );
                }
            }
            WidgetNode::ToastOverlay { toasts } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_toast_overlay(canvas, fonts, palette, target, toasts);
            }
        }
    }
}

#[cfg(test)]
mod tests;
