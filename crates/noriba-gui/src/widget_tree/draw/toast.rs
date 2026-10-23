use super::*;
use noriba_gallery::widgets::{ToastData, ToastHit, ToastNotification};

fn toast_notification_for(t: &ToastNodeView) -> ToastNotification {
    match &t.data {
        ToastData::Crash { exit_code, signal } => {
            ToastNotification::new_crash(t.rect, &t.terminal_name, *exit_code, signal.clone())
        }
        ToastData::Completion {
            command,
            exit_code,
            duration,
        } => ToastNotification::new_completion(
            t.rect,
            &t.terminal_name,
            command.clone(),
            *exit_code,
            *duration,
        ),
        ToastData::StartupCrash { summary } => {
            ToastNotification::new_startup_crash(t.rect, summary.clone())
        }
        ToastData::Notice { text } => ToastNotification::new_notice(t.rect, text.clone()),
    }
}

pub(super) fn draw_toast_overlay(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    hits: &mut HitTestMap,
    toasts: &[ToastNodeView],
) {
    for t in toasts {
        let toast_widget = toast_notification_for(t);
        toast_widget.draw(canvas, fonts, palette);
        // `StartupCrash` cards have no `TerminalId` (the crash happened
        // before any session existed), so the card body itself is not a
        // hit target — only its two buttons below are.
        if let Some(tid) = t.tid {
            hits.push(
                t.rect,
                Radius::Sm.px(t.rect.height),
                WidgetId::ToastCard(tid, t.kind),
            );
        }
        for action in toast_widget.action_buttons() {
            match action {
                ToastHit::Reconnect => {
                    if let Some(tid) = t.tid {
                        hits.push(
                            toast_widget.reconnect_button_rect(),
                            Radius::Xs.px(toast_widget.reconnect_button_rect().height),
                            WidgetId::ToastAction(tid, t.kind, ToastActionKind::Reconnect),
                        )
                    }
                }
                ToastHit::Delete => {
                    if let Some(tid) = t.tid {
                        hits.push(
                            toast_widget.delete_button_rect(),
                            Radius::Xs.px(toast_widget.delete_button_rect().height),
                            WidgetId::ToastAction(tid, t.kind, ToastActionKind::Delete),
                        )
                    }
                }
                ToastHit::Dismiss => {
                    if let Some(report_filename) = &t.report_filename {
                        hits.push(
                            toast_widget.dismiss_button_rect(),
                            0.0,
                            WidgetId::StartupCrashToastDismissButton {
                                report_filename: report_filename.clone(),
                            },
                        )
                    } else if let Some(id) = t.notice_id {
                        hits.push(
                            toast_widget.dismiss_button_rect(),
                            0.0,
                            WidgetId::NoticeToastDismissButton { id },
                        )
                    } else if let Some(tid) = t.tid {
                        hits.push(
                            toast_widget.dismiss_button_rect(),
                            0.0,
                            WidgetId::ToastAction(tid, t.kind, ToastActionKind::Dismiss),
                        )
                    }
                }
                ToastHit::OpenFolder => {
                    if let Some(report_filename) = &t.report_filename {
                        hits.push(
                            toast_widget.open_folder_button_rect(),
                            Radius::Xs.px(toast_widget.open_folder_button_rect().height),
                            WidgetId::StartupCrashToastFolderButton {
                                report_filename: report_filename.clone(),
                            },
                        )
                    }
                }
                ToastHit::Card => {}
            }
        }
    }
}

/// A translucent mint wash over `rect`, scaled by `value` (0.0 = invisible,
/// 1.0 = the same 0.7-alpha wash `resolve_row_surface`/`resolve_fill` use
/// for a *discrete* `InteractionState::Hover` elsewhere in
/// `noriba-gallery`). Drawn as a top-layer pass in `noriba-gui` — rather
/// than threaded into each gallery widget's own `draw` — because none of
/// the P3 widgets carry a continuous hover value today; this keeps that
/// (larger) API change out of Task 13's scope while still giving every
/// hit-testable control the fade the mockup calls for. A no-op for
/// `value <= 0.0` so idle widgets pay nothing extra.
pub(super) fn draw_hover_overlay(
    canvas: &mut dyn Canvas,
    palette: &Palette,
    rect: Rect,
    radius: Radius,
    value: f32,
) {
    if value <= 0.0 {
        return;
    }
    RoundedRect {
        rect,
        radius,
        fill: Some((palette.surface_subtle, 0.7 * value.clamp(0.0, 1.0))),
        stroke: None,
    }
    .draw(canvas);
}
