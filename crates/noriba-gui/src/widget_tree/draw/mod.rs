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
use noriba_gallery::tokens::{Palette, Radius, TextStyle};
use noriba_gallery::ui_fonts::UiFonts;
use noriba_gallery::widgets::{
    HeaderAction, IconButton, IconButtonSize, IconButtonVariant, MainTerminalContainer, ModalFrame,
    PanelSection, PreviewCard as GalleryPreviewCard, PreviewCarousel as GalleryPreviewCarousel,
    ProjectHeader, ProjectRail, ScaledTerminalRenderer, Sidebar, SidebarPanel, Splitter,
    StatusLabel, TerminalBadges, TerminalListItem as GalleryTerminalListItem, ViewerContainer,
};
use noriba_render::{Bounds, Canvas, ClipShape, GridPainter, LayerRequest, Paint};

use crate::animation::AnimationState;
use crate::composition::CompositionState;
use crate::hit_test::HitTestMap;
use crate::session::Session;
use crate::shadows::PhaseShadows;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::remote::RemoteHub;
use crate::widget_id::{ToastActionKind, WidgetId};

use super::node::{
    ButtonView, ModalFormView, PreviewCardLayout, TerminalRow, TerminalSettingsView, TextFieldView,
    ToastNodeView, ViewerHeaderView,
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

mod remote;
pub use remote::remote_scale;

mod remote_input;
use remote_input::draw_remote_input_panel;

mod viewer;
use viewer::draw_viewer_container;

mod project_header;
use project_header::draw_project_header_bar;

mod toast;
use toast::{draw_hover_overlay, draw_toast_overlay};

mod modal;
pub use modal::draw_modal_window;
use modal::{draw_modal, draw_scrim, push_modal_hits};

mod terminal_settings;
use terminal_settings::draw_terminal_settings;

mod settings_tabs;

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
    /// v0.5.17: the cursor-blink setting; with it off (or the window
    /// unfocused) the reply field's caret is shown steadily.
    pub cursor_blinking: bool,
    pub composition: Option<&'a CompositionState>,
    /// v0.4.7: mirrors `AppState.window_state.focused`. Determines
    /// whether the cursor is drawn filled (focused) or hollow (unfocused).
    pub window_focused: bool,
    /// v0.5.10: the layer request of each preview card this frame
    /// (`App::plan_preview_cards`); a card without one is drawn directly.
    pub preview_layers: &'a HashMap<TerminalId, LayerRequest>,
    /// #87: remote terminals; one without a local session is painted from here.
    pub remote: &'a RemoteHub,
    /// #3: the hovered link's `(screen_row, start_col, end_col_inclusive)`
    /// spans in the active terminal; empty when nothing is hovered.
    pub link_underline: &'a [(u16, u16, u16)],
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
    skip_toasts: bool,
) {
    let mut background_hits = HitTestMap::new();
    for node in &tree.nodes {
        match node {
            WidgetNode::Sidebar { .. } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_sidebar(
                    canvas, fonts, palette, shadows, animations, now, target, node,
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
            WidgetNode::ViewerSplitter { rect } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                target.push(*rect, 0.0, WidgetId::ViewerSplitter);
                Splitter::new(*rect).draw(canvas, palette);
            }
            WidgetNode::ViewerContainer { rect, tid, view } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                draw_viewer_container(canvas, fonts, palette, shadows, target, *rect, *tid, view)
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
                header_action,
                reply_open,
                previews_button,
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
                    *header_action,
                    *reply_open,
                    *previews_button,
                )
            }
            WidgetNode::Empty { rect } => draw_empty_state(canvas, palette, *rect),
            WidgetNode::Scrim {
                rect,
                opacity,
                close_on_click: _,
            } => {
                draw_scrim(canvas, *rect, *opacity, palette);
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
                    canvas,
                    fonts,
                    palette,
                    &shadows.level2,
                    *rect,
                    form_view,
                    *animation_alpha,
                );
                if modal_active {
                    push_modal_hits(hits, *rect, form_view);
                }
            }
            WidgetNode::ToastOverlay { toasts } => {
                // v0.5.0: with a viewer WebView up the toasts are drawn by
                // `draw_toast_layer` on the overlay surface instead.
                if !skip_toasts {
                    let target = if modal_active {
                        &mut background_hits
                    } else {
                        &mut *hits
                    };
                    draw_toast_overlay(canvas, fonts, palette, target, toasts);
                }
            }
            WidgetNode::RemoteInputPanel { view } => {
                let target = if modal_active {
                    &mut background_hits
                } else {
                    &mut *hits
                };
                let caret_visible = grid
                    .as_ref()
                    .is_none_or(|g| g.blink_visible || !g.cursor_blinking || !g.window_focused);
                draw_remote_input_panel(
                    canvas,
                    fonts,
                    palette,
                    shadows,
                    animations,
                    now,
                    target,
                    view,
                    caret_visible,
                )
            }
        }
    }
}

/// v0.5.0: toasts drawn on their own surface above the viewer WebView,
/// with the same hit targets (pushed last, so they still win) and the
/// same modal gating as in `walk_and_draw`.
pub(crate) fn draw_toast_layer(
    canvas: &mut dyn Canvas,
    tree: &WidgetTree,
    fonts: &UiFonts,
    palette: &Palette,
    hits: &mut HitTestMap,
    modal_active: bool,
) {
    let mut scratch = HitTestMap::new();
    let target = if modal_active { &mut scratch } else { hits };
    for node in &tree.nodes {
        if let WidgetNode::ToastOverlay { toasts } = node {
            draw_toast_overlay(canvas, fonts, palette, &mut *target, toasts);
        }
    }
}

#[cfg(test)]
mod tests;
