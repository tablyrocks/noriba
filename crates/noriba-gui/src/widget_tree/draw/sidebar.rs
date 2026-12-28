use super::*;
use crate::state::remote::badge_for_os;
use noriba_gallery::widgets::{BOUNCE_PERIOD, MotionPhase, RailMotion, RowMotion, SPIN_PERIOD};

/// v0.5.16: rebuilds the gallery `Sidebar` (rail, panel, and optional list
/// pane) from the tree's `WidgetNode::Sidebar`, pushes its hit targets and
/// draws it, then the hover overlays. The tiles and rows already carry the
/// rects `build_sidebar_node` took from the same widget; feeding it the same
/// counts and scroll offsets keeps the two pixel-identical.
///
/// Hit targets: the card (`Sidebar`), each tile (`SidebarProject`) clipped to
/// the rail's list, the three bottom buttons, each panel row of both
/// sections (`TerminalListItem`) clipped to the panel, and — when a list pane
/// is shown — each visible row (`SidebarListRow`) and insert button
/// (`SidebarListInsert`) clipped to the pane's rows view plus the close button
/// (`SidebarListClose`), with buttons pushed after rows so they win on overlap.
/// A display-only list (#318) registers no insert hit: its button rectangle is
/// zero-width, so the `intersect` drops it.
/// A tile or row scrolled fully out of view gets no target. Hovers use the
/// same shapes and stay inside the same clips, so they never leave the card (#17).
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_sidebar(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    now: Instant,
    hits: &mut HitTestMap,
    node: &WidgetNode,
) {
    let WidgetNode::Sidebar {
        rect,
        collapsed,
        tiles,
        current,
        elsewhere,
        current_attention,
        list: list_node,
        ..
    } = node
    else {
        return;
    };
    let rect = *rect;

    // #140: one phase per cycle, read once so every badge of the frame
    // moves together; with motion off nothing is computed or passed on.
    let motion_on = animations.sidebar_motion;
    // #158: one bounce phase for every appealing mark of the frame.
    let bounce = motion_on.then(|| animations.motion_phase(now, BOUNCE_PERIOD));
    // #272: one spin phase for every working agent; it never depends on `appeal`.
    let spin = motion_on.then(|| animations.motion_phase(now, SPIN_PERIOD));
    let Some(sidebar) = gallery_sidebar_from_node(node, bounce, spin) else {
        return;
    };

    let list = sidebar.rail.list_rect();
    let panel_rect = sidebar.panel_rect();
    let toggle_id = if *collapsed {
        WidgetId::SidebarExpandButton
    } else {
        WidgetId::SidebarCollapseButton
    };
    let mut buttons = vec![
        (
            sidebar.rail.new_project_button().rect,
            WidgetId::NewProjectButton,
        ),
        (
            sidebar.rail.settings_button().rect,
            WidgetId::SidebarSettingsButton,
        ),
        (sidebar.rail.toggle_button().rect, toggle_id),
    ];
    if let Some(button) = sidebar.rail.pins_button() {
        buttons.push((button.rect, WidgetId::SidebarPinsButton));
    }
    let tile_hits: Vec<(Rect, Rect, WidgetId)> = tiles
        .iter()
        .filter_map(|t| {
            intersect(t.rect, list).map(|hit| (t.rect, hit, WidgetId::SidebarProject(t.pid)))
        })
        .collect();
    let row_hits: Vec<(Rect, Rect, WidgetId)> = panel_rect
        .map(|clip| {
            current
                .iter()
                .chain(elsewhere)
                .filter_map(|r| {
                    intersect(r.rect, clip)
                        .map(|hit| (r.rect, hit, WidgetId::TerminalListItem(r.tid)))
                })
                .collect()
        })
        .unwrap_or_default();

    // #375: the heading's warning mark, where the gallery panel draws it, clipped to the panel.
    let heading_mark: Option<(Rect, WidgetId)> = current_attention.and_then(|pid| {
        let mark = sidebar.panel.as_ref()?.heading_mark_rect(false, fonts)?;
        let hit = intersect(mark, panel_rect?)?;
        Some((hit, WidgetId::SidebarHeadingAttention(pid)))
    });

    let mut list_rows: Vec<(Rect, Rect, WidgetId)> = Vec::new();
    let mut list_hover_rows: Vec<(Rect, Rect, WidgetId)> = Vec::new();
    let mut list_buttons: Vec<(Rect, Rect, WidgetId)> = Vec::new();
    let mut list_close: Option<(Rect, Rect, WidgetId)> = None;
    let list_view = if let (Some(list_node), Some(pane)) = (list_node, sidebar.list.as_ref()) {
        let view = pane.rows_view();
        for (i, row, button) in pane.row_rects() {
            if row.y >= view.bottom() {
                break;
            }
            let Ok(index) = u16::try_from(i) else { break };
            // A plain-text row keeps its hit target (tooltip) but draws no hover.
            if let Some(hit) = intersect(row, view) {
                list_rows.push((row, hit, WidgetId::SidebarListRow(list_node.rev, index)));
                if list_node.openable.get(i).copied().unwrap_or(true) {
                    list_hover_rows.push((
                        row,
                        hit,
                        WidgetId::SidebarListRow(list_node.rev, index),
                    ));
                }
            }
            if let Some(hit) = intersect(button, view) {
                list_buttons.push((
                    button,
                    hit,
                    WidgetId::SidebarListInsert(list_node.rev, index),
                ));
            }
        }
        let close = pane.close_rect();
        if let Some(hit) = intersect(close, pane.rect) {
            list_close = Some((close, hit, WidgetId::SidebarListClose(list_node.rev)));
        }
        Some((view, pane.rect))
    } else {
        None
    };

    hits.push(rect, Sidebar::RADIUS.px(rect.height), WidgetId::Sidebar);
    for (_, hit, id) in &tile_hits {
        hits.push(*hit, ProjectRail::TILE_RADIUS.px(hit.height), id.clone());
    }
    for (button, id) in &buttons {
        hits.push(*button, Radius::Full.px(button.height), id.clone());
    }
    for (_, hit, id) in &row_hits {
        hits.push(
            *hit,
            GalleryTerminalListItem::RADIUS.px(hit.height),
            id.clone(),
        );
    }
    if let Some((hit, id)) = &heading_mark {
        hits.push(*hit, Radius::Sm.px(hit.height), id.clone());
    }
    for (_, hit, id) in &list_rows {
        hits.push(*hit, Radius::Sm.px(hit.height), id.clone());
    }
    for (_, hit, id) in &list_buttons {
        hits.push(*hit, Radius::Full.px(hit.height), id.clone());
    }
    if let Some((_, hit, id)) = &list_close {
        hits.push(*hit, Radius::Full.px(hit.height), id.clone());
    }

    sidebar.draw(canvas, fonts, palette, &shadows.level1);

    for (button, id) in &buttons {
        draw_hover_overlay(
            canvas,
            palette,
            *button,
            Radius::Full,
            animations.hover_value(id.clone(), now),
        );
    }
    draw_clipped_hovers(
        canvas,
        palette,
        animations,
        now,
        list,
        ProjectRail::TILE_RADIUS,
        &tile_hits,
    );
    if let Some(clip) = panel_rect {
        draw_clipped_hovers(
            canvas,
            palette,
            animations,
            now,
            clip,
            GalleryTerminalListItem::RADIUS,
            &row_hits,
        );
    }
    if let Some((clip, pane_clip)) = list_view {
        draw_clipped_hovers(
            canvas,
            palette,
            animations,
            now,
            clip,
            Radius::Sm,
            &list_hover_rows,
        );
        if list_node.as_ref().is_some_and(|l| l.insert_enabled) {
            draw_clipped_hovers(
                canvas,
                palette,
                animations,
                now,
                clip,
                Radius::Full,
                &list_buttons,
            );
        }
        if let Some(close) = list_close {
            draw_clipped_hovers(
                canvas,
                palette,
                animations,
                now,
                pane_clip,
                Radius::Full,
                &[close],
            );
        }
    }
}

/// #239: the gallery `Sidebar` (rail, panel, and optional list pane) that
/// `draw_sidebar` draws for `node`, rebuilt from the tree's
/// `WidgetNode::Sidebar`; `None` for any other node. The drop of a rail drag reads the rail geometry through
/// this, so draw and drop never compute it twice. `bounce` / `spin` are the
/// motion phases of the frame (`None` = still; the drop passes `None, None`).
pub(crate) fn gallery_sidebar_from_node(
    node: &WidgetNode,
    bounce: Option<MotionPhase>,
    spin: Option<MotionPhase>,
) -> Option<Sidebar> {
    let WidgetNode::Sidebar {
        rect,
        collapsed,
        tiles,
        rail_scroll_y,
        current,
        elsewhere,
        panel_scroll_y,
        current_heading,
        current_attention,
        elsewhere_heading,
        drag,
        list,
        open_pins,
    } = node
    else {
        return None;
    };
    let rail_motion = (bounce.is_some() || spin.is_some()).then_some(RailMotion { bounce, spin });

    let rail = ProjectRail::new(Rect::default())
        .with_open_pins(*open_pins)
        .with_tiles(tiles.iter().map(|t| t.rail_tile()).collect())
        .with_scroll_y(*rail_scroll_y)
        .with_motion(rail_motion)
        .with_drag(*drag);
    let mut panel = SidebarPanel::new(Rect::default());
    if let Some(heading) = current_heading {
        panel = panel.with_current(section(
            heading,
            current_attention.is_some(),
            current,
            bounce,
            spin,
        ));
    }
    if let Some(heading) = elsewhere_heading {
        panel = panel.with_elsewhere(section(heading, false, elsewhere, bounce, spin));
    }
    let sidebar = Sidebar::new(*rect, *collapsed).with_rail(rail);
    let sidebar = match list {
        Some(l) => sidebar.with_list(
            noriba_gallery::widgets::SidebarListPane::unplaced(l.heading.clone(), l.rows.clone())
                .with_openable(&l.openable)
                .with_display_only(l.display_only)
                .with_pins(l.pins)
                .with_scroll_y(l.scroll_y)
                .with_insert_enabled(l.insert_enabled),
        ),
        None => sidebar,
    };
    let sidebar = sidebar.with_panel(panel.with_scroll_y(*panel_scroll_y));
    Some(sidebar)
}

/// Hover overlays in each target's full shape, clipped to `clip`.
fn draw_clipped_hovers(
    canvas: &mut dyn Canvas,
    palette: &Palette,
    animations: &AnimationState,
    now: Instant,
    clip: Rect,
    radius: Radius,
    targets: &[(Rect, Rect, WidgetId)],
) {
    if targets.is_empty() {
        return;
    }
    canvas.push_clip(ClipShape::Rect {
        bounds: Bounds::from(clip),
        antialiased: true,
    });
    for (shape, _, id) in targets {
        draw_hover_overlay(
            canvas,
            palette,
            *shape,
            radius,
            animations.hover_value(id.clone(), now),
        );
    }
    canvas.pop_clip();
}

/// The overlap of two rects; `None` when they do not overlap.
fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = a.right().min(b.right());
    let bottom = a.bottom().min(b.bottom());
    (right > x && bottom > y).then(|| Rect::new(x, y, right - x, bottom - y))
}

fn section(
    heading: &str,
    attention: bool,
    rows: &[TerminalRow],
    bounce: Option<MotionPhase>,
    spin: Option<MotionPhase>,
) -> PanelSection {
    PanelSection {
        heading: heading.to_string(),
        attention,
        items: rows
            .iter()
            .map(|row| {
                // #158: only an appealing row carries a bounce phase; #272: the
                // spin phase goes to every row (only a working agent uses it).
                let motion = (bounce.is_some() || spin.is_some()).then(|| RowMotion {
                    bounce: bounce.filter(|_| row.appeal),
                    spin,
                });
                terminal_row_to_item(row, motion)
            })
            .collect(),
    }
}

pub(super) fn terminal_row_to_item(
    row: &TerminalRow,
    motion: Option<RowMotion>,
) -> GalleryTerminalListItem {
    use noriba_gallery::primitives::InteractionState;
    let state = if row.active {
        InteractionState::Active
    } else {
        InteractionState::Idle
    };
    let mut item = GalleryTerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), row.name.clone())
        .with_state(state)
        .with_badges(terminal_row_badges(row))
        .with_motion(motion);
    if let Some(text) = &row.secondary {
        item = item.with_secondary(text.clone(), row.secondary_truncate);
    }
    if let Some(text) = &row.trailing {
        item = item.with_trailing(text.clone());
    }
    item
}

pub(crate) fn terminal_row_badges(row: &TerminalRow) -> TerminalBadges {
    TerminalBadges {
        running: row.is_running,
        agent_idle: row.is_agent_idle,
        process: row.is_process,
        attention: row.attention,
        bell: row.has_unread_bell,
        failed: row.has_unread_failure,
        dead: row.is_dead,
        viewer_unseen: row.has_unseen_viewer,
        messaging_badge: row.messaging_badge,
        remote: row.remote.map(|m| badge_for_os(m.os)),
        stale: row.remote.is_some_and(|m| m.stale),
    }
}

pub(super) fn draw_splitter(
    canvas: &mut dyn Canvas,
    palette: &Palette,
    hits: &mut HitTestMap,
    rect: Rect,
) {
    hits.push(rect, 0.0, WidgetId::Splitter);
    Splitter::new(rect).draw(canvas, palette);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intersect_clips_and_drops_disjoint_rects() {
        let list = Rect::new(0.0, 0.0, 48.0, 100.0);
        assert_eq!(
            intersect(Rect::new(8.0, 90.0, 32.0, 32.0), list),
            Some(Rect::new(8.0, 90.0, 32.0, 10.0))
        );
        assert_eq!(intersect(Rect::new(8.0, 100.0, 32.0, 32.0), list), None);
        assert_eq!(
            intersect(Rect::new(8.0, 8.0, 32.0, 32.0), list),
            Some(Rect::new(8.0, 8.0, 32.0, 32.0))
        );
    }

    fn list_sidebar_node(rect: Rect, insert_enabled: bool) -> WidgetNode {
        WidgetNode::Sidebar {
            rect,
            collapsed: false,
            tiles: Vec::new(),
            rail_scroll_y: 0.0,
            current: Vec::new(),
            elsewhere: Vec::new(),
            panel_scroll_y: 0.0,
            current_heading: None,
            current_attention: None,
            elsewhere_heading: None,
            drag: None,
            list: Some(crate::widget_tree::node::SidebarListNode {
                tid: Some(crate::state::ids::TerminalId::new()),
                rev: 42,
                heading: "LIST \u{00b7} 1".into(),
                rows: vec!["a.md".into()],
                openable: vec![true],
                scroll_y: 0.0,
                insert_enabled,
                display_only: false,
                pins: false,
            }),
            open_pins: 0,
        }
    }

    struct DummyShadowFactory;
    impl noriba_render::ShadowFactory for DummyShadowFactory {
        fn create_shadow(
            &mut self,
            _spec: &noriba_render::ShadowSpec,
        ) -> Result<noriba_render::ShadowId, noriba_render::RenderError> {
            Ok(noriba_render::ShadowId(0))
        }
    }

    fn test_env() -> (Palette, UiFonts, PhaseShadows) {
        let palette = Palette::cool_dark();
        let fonts =
            UiFonts::new(std::rc::Rc::new(noriba_render::FakeFontLoader::new())).expect("ui fonts");
        let mut bake = DummyShadowFactory;
        let shadows = crate::shadows::bake_all(&mut bake, &palette).expect("shadows");
        (palette, fonts, shadows)
    }

    #[test]
    fn disabled_insert_button_emits_no_hover_wash() {
        let now = Instant::now();
        let node = list_sidebar_node(Rect::new(0.0, 0.0, 288.0, 600.0), false);
        let (palette, fonts, shadows) = test_env();
        let mut animations = AnimationState::new();
        animations.start_hover_in(WidgetId::SidebarListInsert(42, 0), now);

        let mut hovered_canvas = noriba_render::RecordingCanvas::new(1.0);
        let mut hits = HitTestMap::new();
        draw_sidebar(
            &mut hovered_canvas,
            &fonts,
            &palette,
            &shadows,
            &animations,
            now + std::time::Duration::from_millis(200),
            &mut hits,
            &node,
        );

        let mut still_canvas = noriba_render::RecordingCanvas::new(1.0);
        let mut still_hits = HitTestMap::new();
        draw_sidebar(
            &mut still_canvas,
            &fonts,
            &palette,
            &shadows,
            &AnimationState::new(),
            now,
            &mut still_hits,
            &node,
        );

        assert_eq!(hovered_canvas.cmds.len(), still_canvas.cmds.len());
        assert!(hits.rect_of(&WidgetId::SidebarListInsert(42, 0)).is_some());
    }

    /// The number of draw commands of one frame of a two-row list (row 0
    /// opens something, row 1 is plain text) with `hovered` fully hovered.
    fn cmds_with_hover(hovered: Option<WidgetId>) -> (usize, HitTestMap) {
        let now = Instant::now();
        let mut node = list_sidebar_node(Rect::new(0.0, 0.0, 288.0, 600.0), true);
        if let WidgetNode::Sidebar { list: Some(l), .. } = &mut node {
            l.rows = vec!["a.md".into(), "Mode  Length Name".into()];
            l.openable = vec![true, false];
        }
        let (palette, fonts, shadows) = test_env();
        let mut animations = AnimationState::new();
        if let Some(id) = hovered {
            animations.start_hover_in(id, now);
        }
        let mut canvas = noriba_render::RecordingCanvas::new(1.0);
        let mut hits = HitTestMap::new();
        draw_sidebar(
            &mut canvas,
            &fonts,
            &palette,
            &shadows,
            &animations,
            now + std::time::Duration::from_millis(200),
            &mut hits,
            &node,
        );
        (canvas.cmds.len(), hits)
    }

    #[test]
    fn a_plain_text_row_body_draws_no_hover_but_keeps_its_hit_target() {
        let (still, _) = cmds_with_hover(None);
        let (open_row, _) = cmds_with_hover(Some(WidgetId::SidebarListRow(42, 0)));
        let (plain_row, hits) = cmds_with_hover(Some(WidgetId::SidebarListRow(42, 1)));
        let (plain_insert, _) = cmds_with_hover(Some(WidgetId::SidebarListInsert(42, 1)));
        assert!(open_row > still, "an openable row still shows its hover");
        assert_eq!(plain_row, still, "a plain-text row body shows no hover");
        assert!(
            plain_insert > still,
            "a plain-text row's insert button keeps its feedback"
        );
        assert!(hits.rect_of(&WidgetId::SidebarListRow(42, 1)).is_some());
    }

    #[test]
    fn close_button_hit_is_clipped_to_short_pane() {
        let now = Instant::now();
        let node = list_sidebar_node(Rect::new(0.0, 0.0, 288.0, 40.0), true);
        let gallery = gallery_sidebar_from_node(&node, None, None).expect("sidebar");
        let pane_rect = gallery.list_rect().expect("list rect");
        assert!(pane_rect.height < 37.0);

        let (palette, fonts, shadows) = test_env();
        let mut canvas = noriba_render::RecordingCanvas::new(1.0);
        let mut hits = HitTestMap::new();
        draw_sidebar(
            &mut canvas,
            &fonts,
            &palette,
            &shadows,
            &AnimationState::new(),
            now,
            &mut hits,
            &node,
        );

        let close_hit = hits
            .rect_of(&WidgetId::SidebarListClose(42))
            .expect("clipped close hit");
        assert!(close_hit.y >= pane_rect.y);
        assert!(close_hit.bottom() <= pane_rect.bottom());
    }
}
