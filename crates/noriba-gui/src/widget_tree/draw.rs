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

use noriba_gallery::fonts::FontLoader;
use noriba_gallery::primitives::{DrawError, Rect};
use noriba_gallery::tokens::Palette;
use noriba_gallery::widgets::{
    MainTerminalContainer, PreviewCarousel, ProjectHeader, ProjectNode as GalleryProjectNode,
    Sidebar, Splitter, TerminalListItem as GalleryTerminalListItem,
};
use noriba_render::GridPainter;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

use crate::animation::AnimationState;
use crate::composition::CompositionState;
use crate::session::Session;
use crate::shadows::PhaseShadows;

use super::node::{PreviewCardLayout, ProjectRow, TerminalRow};
use super::{WidgetNode, WidgetTree};

/// The App-owned bundle a live terminal grid is painted from. `None` at
/// every call site until `App::render` has an active session to hand in
/// (Task 5); `walk_and_draw` falls back to each widget's own fake
/// backdrop when it is absent, exactly like the gallery bin does.
pub struct GridDrawContext<'a> {
    pub painter: &'a mut GridPainter,
    pub session: &'a Session,
    pub blink_visible: bool,
    pub composition: Option<&'a CompositionState>,
}

/// Walk `tree.nodes` back-to-front, drawing each one. `grid` is consumed
/// by whichever node currently hosts the active terminal
/// (`WidgetNode::MainTerminalContainer`); every other variant ignores it.
#[allow(clippy::too_many_arguments)]
pub fn walk_and_draw(
    tree: &WidgetTree,
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    fonts: &FontLoader,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    mut grid: Option<&mut GridDrawContext<'_>>,
) -> Result<(), DrawError> {
    for node in &tree.nodes {
        match node {
            WidgetNode::Sidebar { rect, project_rows } => draw_sidebar(
                ctx,
                fonts,
                palette,
                shadows,
                animations,
                *rect,
                project_rows,
            )?,
            WidgetNode::Splitter { rect } => draw_splitter(ctx, palette, *rect)?,
            WidgetNode::ProjectHeaderBar {
                rect,
                project_name,
                is_default,
            } => draw_project_header_bar(
                ctx,
                fonts,
                palette,
                *rect,
                project_name.as_deref(),
                *is_default,
            )?,
            WidgetNode::PreviewCarousel {
                rect,
                cards,
                prev_enabled,
                next_enabled,
                ..
            } => draw_preview_carousel(
                ctx,
                fonts,
                palette,
                shadows,
                *rect,
                cards,
                *prev_enabled,
                *next_enabled,
            )?,
            WidgetNode::MainTerminalContainer {
                rect, session_name, ..
            } => draw_main_terminal_container(
                ctx,
                fonts,
                palette,
                shadows,
                grid.as_deref_mut(),
                *rect,
                session_name.as_deref(),
            )?,
            WidgetNode::Empty { rect } => draw_empty_state(ctx, palette, *rect)?,
        }
    }
    Ok(())
}

/// Rebuilds a `noriba_gallery::widgets::Sidebar` from the tree's
/// `ProjectRow`s and draws it. `Sidebar::draw` re-derives every child's
/// geometry from its own stacking logic (`positioned_node`) rather than
/// trusting the rects already computed onto `ProjectRow` — that is fine
/// here because both this function and `widget_tree::build::build_project_rows`
/// feed the same `Sidebar` stacking math, so the two stay pixel-identical.
fn draw_sidebar(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    shadows: &PhaseShadows,
    _animations: &AnimationState,
    rect: Rect,
    project_rows: &[ProjectRow],
) -> Result<(), DrawError> {
    let nodes: Vec<GalleryProjectNode> = project_rows.iter().map(project_row_to_node).collect();
    Sidebar::new(rect)
        .with_nodes(nodes)
        .draw(ctx, fonts, palette, &shadows.level1)
}

fn project_row_to_node(row: &ProjectRow) -> GalleryProjectNode {
    let items: Vec<GalleryTerminalListItem> =
        row.terminals.iter().map(terminal_row_to_item).collect();
    GalleryProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), row.name.clone())
        .with_expanded(row.expanded)
        .with_items(items)
}

fn terminal_row_to_item(row: &TerminalRow) -> GalleryTerminalListItem {
    use noriba_gallery::primitives::InteractionState;
    let state = if row.active {
        InteractionState::Active
    } else {
        InteractionState::Idle
    };
    GalleryTerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), row.name.clone()).with_state(state)
}

fn draw_splitter(ctx: &ID2D1DeviceContext, palette: &Palette, rect: Rect) -> Result<(), DrawError> {
    Splitter::new(rect).draw(ctx, palette)
}

fn draw_project_header_bar(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    rect: Rect,
    project_name: Option<&str>,
    is_default: bool,
) -> Result<(), DrawError> {
    ProjectHeader::new(rect, project_name.unwrap_or(""))
        .with_default_flag(is_default)
        .draw(ctx, fonts, palette)
}

/// `cards` is always empty until Task 12 wires real preview-card layout
/// (`widget_tree::build::build_preview_carousel`'s doc). `prev_enabled` /
/// `next_enabled` are carried on the node for hit-testing (Task 6+) —
/// `PreviewCarousel` derives its own nav-button disabled state from its
/// card list, so they are not consumed here.
#[allow(clippy::too_many_arguments)]
fn draw_preview_carousel(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    shadows: &PhaseShadows,
    rect: Rect,
    cards: &[PreviewCardLayout],
    _prev_enabled: bool,
    _next_enabled: bool,
) -> Result<(), DrawError> {
    debug_assert!(
        cards.is_empty(),
        "Task 12 wires real PreviewCard layout into the draw walk"
    );
    // `main_rect` only drives `card_width()`, which is never consulted
    // while `cards` is empty — a degenerate placeholder is safe here.
    let carousel = PreviewCarousel::new(rect, Rect::new(0.0, 0.0, 0.0, 0.0));
    carousel.draw(ctx, fonts, palette, &shadows.level1)
}

fn draw_main_terminal_container(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    shadows: &PhaseShadows,
    grid: Option<&mut GridDrawContext<'_>>,
    rect: Rect,
    session_name: Option<&str>,
) -> Result<(), DrawError> {
    let container = MainTerminalContainer::new(rect, session_name.unwrap_or(""));
    container.draw_below_body(ctx, fonts, palette, &shadows.terminal_glow)?;
    match grid {
        Some(grid) => paint_active_grid(ctx, grid, container.body_rect())?,
        None => container.backdrop().draw(ctx, fonts, palette)?,
    }
    container.draw_above_body(ctx, fonts, palette)
}

/// The real terminal grid, painted into `body_rect`. Mirrors the
/// cursor-visibility / composition-overlay logic `App::render` uses today
/// for the pre-P3 fullscreen path — Task 5's cutover replaces that
/// duplicate with a call through here.
fn paint_active_grid(
    ctx: &ID2D1DeviceContext,
    grid: &mut GridDrawContext<'_>,
    body_rect: Rect,
) -> Result<(), DrawError> {
    let session = grid.session;
    let rows = session.visible_rows();
    let cols = session.cols();
    let lines = session.rows();
    let selection = session.terminal().selection_screen_spans();
    let hide = session.is_scrolled()
        || !session.cursor_visible()
        || (session.cursor_blinking() && !grid.blink_visible);
    let cursor = if hide {
        None
    } else {
        session
            .terminal()
            .viewport_cursor()
            .map(|(col, row)| (col, row, session.cursor_style()))
    };
    let composition_overlay = grid.composition.as_ref().and_then(|state| {
        session.terminal().viewport_cursor().map(|(col, row)| {
            (
                state.text.as_str(),
                state.attrs.as_slice(),
                state.cursor_wchar,
                col,
                row,
            )
        })
    });
    grid.painter
        .paint(
            ctx,
            (body_rect.x, body_rect.y),
            &rows,
            cols,
            lines,
            cursor,
            &selection,
            composition_overlay,
        )
        .map_err(|e| DrawError::D2d(format!("grid paint: {e}")))
}

fn draw_empty_state(
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    rect: Rect,
) -> Result<(), DrawError> {
    use noriba_gallery::primitives::RoundedRect;
    use noriba_gallery::tokens::Radius;
    // Placeholder chrome for "active project has no terminals" (spec
    // §4.1). No copy/CTA yet — Task 9 (NewTerminal) is what would make
    // this state reachable and worth designing further.
    RoundedRect {
        rect,
        radius: Radius::Default,
        fill: Some((palette.surface_card, 1.0)),
        stroke: None,
    }
    .draw(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ids::TerminalId;

    fn fixture_tree() -> WidgetTree {
        let root_rect = Rect::new(0.0, 0.0, 1200.0, 800.0);
        WidgetTree {
            root_rect,
            nodes: vec![
                WidgetNode::Sidebar {
                    rect: Rect::new(0.0, 0.0, 288.0, 800.0),
                    project_rows: vec![ProjectRow {
                        pid: crate::state::ids::ProjectId::new(),
                        rect: Rect::new(0.0, 52.0, 264.0, 32.0),
                        name: "General".into(),
                        terminal_count: 1,
                        expanded: true,
                        terminals: vec![TerminalRow {
                            tid: TerminalId::new(),
                            rect: Rect::new(0.0, 88.0, 240.0, 34.0),
                            name: "PowerShell".into(),
                            active: true,
                        }],
                    }],
                },
                WidgetNode::Splitter {
                    rect: Rect::new(288.0, 0.0, 6.0, 800.0),
                },
                WidgetNode::ProjectHeaderBar {
                    rect: Rect::new(294.0, 0.0, 906.0, 50.0),
                    project_name: Some("General".into()),
                    is_default: true,
                },
                WidgetNode::PreviewCarousel {
                    rect: Rect::new(294.0, 50.0, 906.0, 112.0),
                    viewport_rect: Rect::new(322.0, 50.0, 850.0, 112.0),
                    prev_rect: Rect::new(294.0, 50.0, 28.0, 112.0),
                    next_rect: Rect::new(1172.0, 50.0, 28.0, 112.0),
                    cards: Vec::new(),
                    prev_enabled: false,
                    next_enabled: false,
                },
                WidgetNode::MainTerminalContainer {
                    rect: Rect::new(294.0, 162.0, 906.0, 638.0),
                    active_terminal: Some(TerminalId::new()),
                    session_name: Some("PowerShell".into()),
                },
                WidgetNode::Empty {
                    rect: Rect::new(294.0, 0.0, 906.0, 800.0),
                },
            ],
        }
    }

    /// `walk_and_draw` needs a live `ID2D1DeviceContext`, which unit tests
    /// cannot construct — so this test walks the fixture tree itself and
    /// asserts every `WidgetNode` variant is present exactly once. The
    /// match is exhaustive (a new variant is a compile error, not a
    /// silent miss); this pins the fixture so it can't quietly drift out
    /// of sync with the variant set `walk_and_draw` dispatches over.
    #[test]
    fn walks_1_node_per_variant() {
        let tree = fixture_tree();
        assert_eq!(tree.nodes.len(), 6);

        let mut seen = [false; 6];
        for node in &tree.nodes {
            let idx = match node {
                WidgetNode::Sidebar { .. } => 0,
                WidgetNode::Splitter { .. } => 1,
                WidgetNode::ProjectHeaderBar { .. } => 2,
                WidgetNode::PreviewCarousel { .. } => 3,
                WidgetNode::MainTerminalContainer { .. } => 4,
                WidgetNode::Empty { .. } => 5,
            };
            assert!(!seen[idx], "variant at index {idx} appeared twice");
            seen[idx] = true;
        }
        assert!(seen.iter().all(|&s| s), "not every variant was visited");
    }

    #[test]
    fn project_row_to_node_carries_expanded_and_items() {
        let tree = fixture_tree();
        let WidgetNode::Sidebar { project_rows, .. } = &tree.nodes[0] else {
            unreachable!("fixture's first node is Sidebar");
        };
        let node = project_row_to_node(&project_rows[0]);
        assert!(node.expanded);
        assert_eq!(node.items.len(), 1);
        assert_eq!(node.items[0].name, "PowerShell");
    }
}
