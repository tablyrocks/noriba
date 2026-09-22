use super::*;

/// Rebuilds a `noriba_gallery::widgets::Sidebar` from the tree's
/// `ProjectRow`s and draws it. `Sidebar::draw` re-derives every child's
/// geometry from its own stacking logic (`positioned_node`) rather than
/// trusting the rects already computed onto `ProjectRow` — that is fine
/// here because both this function and `widget_tree::build::build_project_rows`
/// feed the same `Sidebar` stacking math, so the two stay pixel-identical.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_sidebar(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    now: Instant,
    hits: &mut HitTestMap,
    rect: Rect,
    project_rows: &[ProjectRow],
) -> Result<(), DrawError> {
    let nodes: Vec<GalleryProjectNode> = project_rows.iter().map(project_row_to_node).collect();
    let sidebar = Sidebar::new(rect).with_nodes(nodes);

    hits.push(rect, Radius::Default.px(rect.height), WidgetId::Sidebar);
    let header = sidebar.header();
    hits.push(header.rect, 0.0, WidgetId::SidebarHeader);
    let settings_button = header.settings_button().rect;
    hits.push(
        settings_button,
        Radius::Full.px(settings_button.height),
        WidgetId::SidebarSettingsButton,
    );
    let add_button = header.add_button().rect;
    hits.push(
        add_button,
        Radius::Full.px(add_button.height),
        WidgetId::NewProjectButton,
    );
    for (i, row) in project_rows.iter().enumerate() {
        hits.push(
            row.rect,
            GalleryProjectNode::ROW_RADIUS.px(row.rect.height),
            WidgetId::SidebarProject(row.pid),
        );
        if let Some(node) = sidebar.positioned_node(i) {
            hits.push(
                node.chevron_rect(),
                0.0,
                WidgetId::SidebarProjectChevron(row.pid),
            );
        }
        // Per-row rename/delete icons were removed in the 2026-09-17 spec
        // revision — those affordances live on `ProjectHeaderBar` now.
        if row.expanded {
            for terminal in &row.terminals {
                hits.push(
                    terminal.rect,
                    GalleryTerminalListItem::RADIUS.px(terminal.rect.height),
                    WidgetId::TerminalListItem(terminal.tid),
                );
            }
        }
    }

    sidebar.draw(ctx, fonts, palette, &shadows.level1)?;

    draw_hover_overlay(
        ctx,
        palette,
        settings_button,
        Radius::Full,
        animations.hover_value(WidgetId::SidebarSettingsButton, now),
    )?;
    draw_hover_overlay(
        ctx,
        palette,
        add_button,
        Radius::Full,
        animations.hover_value(WidgetId::NewProjectButton, now),
    )?;
    for row in project_rows {
        let hover_val = animations
            .hover_value(WidgetId::SidebarProject(row.pid), now)
            .max(animations.hover_value(WidgetId::SidebarProjectChevron(row.pid), now));
        draw_hover_overlay(
            ctx,
            palette,
            row.rect,
            GalleryProjectNode::ROW_RADIUS,
            hover_val,
        )?;
        if row.expanded {
            for terminal in &row.terminals {
                draw_hover_overlay(
                    ctx,
                    palette,
                    terminal.rect,
                    GalleryTerminalListItem::RADIUS,
                    animations.hover_value(WidgetId::TerminalListItem(terminal.tid), now),
                )?;
            }
        }
    }
    Ok(())
}

pub(super) fn project_row_to_node(row: &ProjectRow) -> GalleryProjectNode {
    let items: Vec<GalleryTerminalListItem> =
        row.terminals.iter().map(terminal_row_to_item).collect();
    GalleryProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), row.name.clone())
        .with_expanded(row.expanded)
        .with_items(items)
}

pub(super) fn terminal_row_to_item(row: &TerminalRow) -> GalleryTerminalListItem {
    use noriba_gallery::primitives::InteractionState;
    let state = if row.active {
        InteractionState::Active
    } else {
        InteractionState::Idle
    };
    let badges = TerminalBadges {
        spinner: row.is_running,
        bell: row.has_unread_bell,
        failed: row.has_unread_failure,
        dead: row.is_dead,
    };
    GalleryTerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), row.name.clone())
        .with_state(state)
        .with_badges(badges)
        .with_spinner_phase(row.spinner_phase)
}

pub(super) fn draw_splitter(
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    hits: &mut HitTestMap,
    rect: Rect,
) -> Result<(), DrawError> {
    hits.push(rect, 0.0, WidgetId::Splitter);
    Splitter::new(rect).draw(ctx, palette)
}
