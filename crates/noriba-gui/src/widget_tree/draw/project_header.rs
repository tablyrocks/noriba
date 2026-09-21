use super::*;

/// Left-to-right order in the header, mirroring
/// `noriba_gallery::widgets::ShellKind::ALL`.
const NEW_TERMINAL_SHELLS: [NewTerminalShell; 3] = [
    NewTerminalShell::Ps5,
    NewTerminalShell::Ps7,
    NewTerminalShell::Wsl,
];

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_project_header_bar(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    animations: &AnimationState,
    now: Instant,
    hits: &mut HitTestMap,
    rect: Rect,
    pid: Option<ProjectId>,
    project_name: Option<&str>,
    is_default: bool,
) -> Result<(), DrawError> {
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
    let mut shell_buttons: Vec<(Rect, NewTerminalShell)> = Vec::new();
    for (index, shell) in NEW_TERMINAL_SHELLS.iter().enumerate() {
        if let Some(btn) = header.shell_button(index, fonts) {
            hits.push(
                btn.rect,
                Radius::Full.px(btn.rect.height),
                WidgetId::NewTerminalButton(*shell),
            );
            shell_buttons.push((btn.rect, *shell));
        }
    }

    header.draw(ctx, fonts, palette)?;

    if let Some((rect, pid)) = edit_button {
        draw_hover_overlay(
            ctx,
            palette,
            rect,
            Radius::Full,
            animations.hover_value(WidgetId::EditProjectButton(pid), now),
        )?;
    }
    if let Some((rect, pid)) = delete_button {
        draw_hover_overlay(
            ctx,
            palette,
            rect,
            Radius::Full,
            animations.hover_value(WidgetId::DeleteProjectButton(pid), now),
        )?;
    }
    for (rect, shell) in shell_buttons {
        draw_hover_overlay(
            ctx,
            palette,
            rect,
            Radius::Full,
            animations.hover_value(WidgetId::NewTerminalButton(shell), now),
        )?;
    }
    Ok(())
}
