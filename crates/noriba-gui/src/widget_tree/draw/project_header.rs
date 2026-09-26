use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_project_header_bar(
    canvas: &mut dyn Canvas,
    fonts: &FontLoader,
    palette: &Palette,
    animations: &AnimationState,
    now: Instant,
    hits: &mut HitTestMap,
    rect: Rect,
    pid: Option<ProjectId>,
    project_name: Option<&str>,
    is_default: bool,
) {
    let ctx = legacy_ctx(canvas);
    let header = ProjectHeader::new(rect, project_name.unwrap_or("")).with_default_flag(is_default);

    hits.push(rect, 0.0, WidgetId::ProjectHeader);
    let mut edit_button = None;
    let mut delete_button = None;
    if let Some(pid) = pid {
        if let Some(btn) = header.rename_button(fonts) {
            hits.push(
                btn.rect,
                Radius::Full.px(btn.rect.height),
                WidgetId::EditProjectButton(pid),
            );
            edit_button = Some((btn.rect, pid));
        }
        if let Some(btn) = header.delete_button(fonts) {
            hits.push(
                btn.rect,
                Radius::Full.px(btn.rect.height),
                WidgetId::DeleteProjectButton(pid),
            );
            delete_button = Some((btn.rect, pid));
        }
    }
    let mut new_terminal_btn = None;
    if let Some(btn) = header.new_terminal_button() {
        hits.push(
            btn.rect,
            Radius::Full.px(btn.rect.height),
            WidgetId::NewTerminalButton,
        );
        new_terminal_btn = Some(btn.rect);
    }

    legacy(canvas, header.draw(&ctx, fonts, palette));

    if let Some((rect, pid)) = edit_button {
        draw_hover_overlay(
            canvas,
            palette,
            rect,
            Radius::Full,
            animations.hover_value(WidgetId::EditProjectButton(pid), now),
        );
    }
    if let Some((rect, pid)) = delete_button {
        draw_hover_overlay(
            canvas,
            palette,
            rect,
            Radius::Full,
            animations.hover_value(WidgetId::DeleteProjectButton(pid), now),
        );
    }
    if let Some(rect) = new_terminal_btn {
        draw_hover_overlay(
            canvas,
            palette,
            rect,
            Radius::Full,
            animations.hover_value(WidgetId::NewTerminalButton, now),
        );
    }
}
