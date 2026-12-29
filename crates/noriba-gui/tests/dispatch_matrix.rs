#![cfg(target_os = "windows")]

//! Exhaustive `WidgetId` -> `WidgetAction` mapping matrix (P3 Task 7).
//! One test per `WidgetId` variant, covering the structural (`None`)
//! rows and every actionable row.

use noriba_gallery::primitives::Rect;
use noriba_gui::dispatch::{ClickCtx, MouseButton, WidgetAction, widget_id_to_action};
use noriba_gui::state::ids::{ProjectId, TerminalId};
use noriba_gui::widget_id::WidgetId;

fn ctx() -> ClickCtx {
    ClickCtx {
        button: MouseButton::Left,
        click_count: 1,
        mods: 0,
    }
}

#[test]
fn sidebar_is_structural() {
    assert!(widget_id_to_action(WidgetId::Sidebar, 0.0, 0.0, None, &ctx()).is_none());
}

#[test]
fn sidebar_settings_button_maps_to_open_terminal_settings() {
    let action = widget_id_to_action(WidgetId::SidebarSettingsButton, 0.0, 0.0, None, &ctx());
    assert!(matches!(action, Some(WidgetAction::OpenTerminalSettings)));
}

#[test]
fn project_header_is_structural() {
    assert!(widget_id_to_action(WidgetId::ProjectHeader, 0.0, 0.0, None, &ctx()).is_none());
}

#[test]
fn preview_carousel_is_structural() {
    assert!(widget_id_to_action(WidgetId::PreviewCarousel, 0.0, 0.0, None, &ctx()).is_none());
}

#[test]
fn new_project_button_maps_to_new_project() {
    let action = widget_id_to_action(WidgetId::NewProjectButton, 0.0, 0.0, None, &ctx());
    assert!(matches!(action, Some(WidgetAction::NewProject)));
}

#[test]
fn sidebar_project_maps_to_select_project() {
    let pid = ProjectId::new();
    let action = widget_id_to_action(WidgetId::SidebarProject(pid), 0.0, 0.0, None, &ctx());
    match action {
        Some(WidgetAction::SelectProject(got)) => assert_eq!(got, pid),
        other => panic!("expected SelectProject, got {other:?}"),
    }
}

#[test]
fn terminal_list_item_maps_to_select_terminal() {
    let tid = TerminalId::new();
    let action = widget_id_to_action(WidgetId::TerminalListItem(tid), 0.0, 0.0, None, &ctx());
    match action {
        Some(WidgetAction::SelectTerminal(got)) => assert_eq!(got, tid),
        other => panic!("expected SelectTerminal, got {other:?}"),
    }
}

#[test]
fn splitter_maps_to_start_splitter_drag_at_hit_x() {
    let action = widget_id_to_action(WidgetId::Splitter, 42.5, 100.0, None, &ctx());
    match action {
        Some(WidgetAction::StartSplitterDrag { at_x }) => assert_eq!(at_x, 42.5),
        other => panic!("expected StartSplitterDrag, got {other:?}"),
    }
}

#[test]
fn edit_project_button_maps_to_edit_project() {
    let pid = ProjectId::new();
    let action = widget_id_to_action(WidgetId::EditProjectButton(pid), 0.0, 0.0, None, &ctx());
    match action {
        Some(WidgetAction::EditProject(got)) => assert_eq!(got, pid),
        other => panic!("expected EditProject, got {other:?}"),
    }
}

#[test]
fn delete_project_button_maps_to_delete_project() {
    let pid = ProjectId::new();
    let action = widget_id_to_action(WidgetId::DeleteProjectButton(pid), 0.0, 0.0, None, &ctx());
    match action {
        Some(WidgetAction::DeleteProject(got)) => assert_eq!(got, pid),
        other => panic!("expected DeleteProject, got {other:?}"),
    }
}

#[test]
fn new_terminal_button_maps_to_open_shell_picker() {
    let action = widget_id_to_action(WidgetId::NewTerminalButton, 0.0, 0.0, None, &ctx());
    match action {
        Some(WidgetAction::OpenShellPicker) => {}
        other => panic!("expected OpenShellPicker, got {other:?}"),
    }
}

#[test]
fn carousel_prev_maps_to_carousel_prev() {
    let action = widget_id_to_action(WidgetId::CarouselPrev, 0.0, 0.0, None, &ctx());
    assert!(matches!(action, Some(WidgetAction::CarouselPrev)));
}

#[test]
fn carousel_next_maps_to_carousel_next() {
    let action = widget_id_to_action(WidgetId::CarouselNext, 0.0, 0.0, None, &ctx());
    assert!(matches!(action, Some(WidgetAction::CarouselNext)));
}

#[test]
fn preview_card_maps_to_select_terminal() {
    let tid = TerminalId::new();
    let action = widget_id_to_action(WidgetId::PreviewCard(tid), 0.0, 0.0, None, &ctx());
    match action {
        Some(WidgetAction::SelectTerminal(got)) => assert_eq!(got, tid),
        other => panic!("expected SelectTerminal, got {other:?}"),
    }
}

#[test]
fn close_terminal_button_maps_to_close_terminal() {
    let tid = TerminalId::new();
    let action = widget_id_to_action(WidgetId::CloseTerminalButton(tid), 0.0, 0.0, None, &ctx());
    match action {
        Some(WidgetAction::CloseTerminal(got)) => assert_eq!(got, tid),
        other => panic!("expected CloseTerminal, got {other:?}"),
    }
}

#[test]
fn main_terminal_without_body_rect_resolves_to_none() {
    // No layout has run yet (or the active project is empty) — there is
    // no body rect to translate the hit into, so the click is dropped
    // rather than dispatched with bogus coordinates.
    let action = widget_id_to_action(WidgetId::MainTerminal, 50.0, 60.0, None, &ctx());
    assert!(action.is_none());
}

#[test]
fn main_terminal_with_body_rect_maps_to_main_terminal_body_in_local_coords() {
    let body = Rect::new(10.0, 20.0, 400.0, 300.0);
    let click_ctx = ClickCtx {
        button: MouseButton::Right,
        click_count: 2,
        mods: 0,
    };
    let action = widget_id_to_action(WidgetId::MainTerminal, 50.0, 60.0, Some(body), &click_ctx);
    match action {
        Some(WidgetAction::MainTerminalBody {
            x_in_body,
            y_in_body,
            button: MouseButton::Right,
            click_count: 2,
            mods: 0,
        }) => {
            assert_eq!(x_in_body, 40.0);
            assert_eq!(y_in_body, 40.0);
        }
        other => panic!("expected MainTerminalBody, got {other:?}"),
    }
}

#[test]
fn main_terminal_close_maps_to_main_terminal_close() {
    let action = widget_id_to_action(WidgetId::MainTerminalClose, 0.0, 0.0, None, &ctx());
    assert!(matches!(action, Some(WidgetAction::MainTerminalClose)));
}

#[test]
fn main_terminal_previews_maps_to_toggle_previews() {
    let action = widget_id_to_action(WidgetId::MainTerminalPreviews, 0.0, 0.0, None, &ctx());
    assert!(matches!(action, Some(WidgetAction::TogglePreviews)));
}

#[test]
fn remote_input_widgets_map_to_remote_input_actions() {
    use noriba_gui::dispatch::RemoteInputAction;
    use noriba_messaging::mirror::InputKey;

    let tid = TerminalId::new();
    let rows = [
        (
            WidgetId::RemoteInputButton(tid),
            RemoteInputAction::Toggle(tid),
        ),
        (WidgetId::RemoteInputPanel, RemoteInputAction::Absorb),
        (WidgetId::RemoteInputField, RemoteInputAction::FocusField),
        (
            WidgetId::RemoteInputKey(InputKey::CtrlC),
            RemoteInputAction::Key(InputKey::CtrlC),
        ),
        (
            WidgetId::RemoteInputKey(InputKey::Backspace),
            RemoteInputAction::Key(InputKey::Backspace),
        ),
        (WidgetId::RemoteInputSend, RemoteInputAction::Send),
        (WidgetId::RemoteInputClose, RemoteInputAction::Close),
    ];
    for (widget, want) in rows {
        assert_eq!(
            widget_id_to_action(widget.clone(), 0.0, 0.0, None, &ctx()),
            Some(WidgetAction::RemoteInput(want)),
            "{widget:?}"
        );
    }
}

#[test]
fn dead_header_buttons_map_to_widget_actions() {
    let tid = TerminalId::new();
    let ctx = ctx();
    assert_eq!(
        widget_id_to_action(WidgetId::HeaderReconnectButton(tid), 0.0, 0.0, None, &ctx),
        Some(WidgetAction::TerminalReconnect(tid))
    );
    assert_eq!(
        widget_id_to_action(
            WidgetId::HeaderCloseTerminalButton(tid),
            0.0,
            0.0,
            None,
            &ctx
        ),
        Some(WidgetAction::TerminalClose(tid))
    );
}

#[test]
fn browser_header_widgets_map_to_their_actions() {
    use noriba_gui::browser::pane::PaneFront;
    let t = TerminalId::new();
    let go = |w| widget_id_to_action(w, 0.0, 0.0, None, &ctx());
    assert_eq!(
        go(WidgetId::BrowserBack(t)),
        Some(WidgetAction::BrowserBack(t))
    );
    assert_eq!(
        go(WidgetId::BrowserForward(t)),
        Some(WidgetAction::BrowserForward(t))
    );
    assert_eq!(
        go(WidgetId::BrowserReloadStop(t)),
        Some(WidgetAction::BrowserReloadStop(t))
    );
    assert_eq!(
        go(WidgetId::BrowserUrl(t)),
        Some(WidgetAction::BrowserCopyUrl(t))
    );
    assert_eq!(
        go(WidgetId::BrowserOpenExternal(t)),
        Some(WidgetAction::BrowserOpenExternal(t))
    );
    assert_eq!(
        go(WidgetId::BrowserClose(t)),
        Some(WidgetAction::BrowserClose(t))
    );
    assert_eq!(
        go(WidgetId::BrowserBody(t)),
        Some(WidgetAction::BrowserFocusBody)
    );
    assert_eq!(
        go(WidgetId::BrowserNoticeAction(t)),
        Some(WidgetAction::BrowserNoticeAction(t))
    );
    assert_eq!(
        go(WidgetId::BrowserNoticeClose(t)),
        Some(WidgetAction::BrowserNoticeClose(t))
    );
    assert_eq!(
        go(WidgetId::BrowserBodyAction(t)),
        Some(WidgetAction::BrowserReload(t))
    );
    assert_eq!(
        go(WidgetId::PaneSwitch(t, PaneFront::Web)),
        Some(WidgetAction::PaneSwitch(t, PaneFront::Web))
    );
}

#[test]
fn sidebar_list_row_maps_to_list_open_row_with_shift_from_mods() {
    let action = widget_id_to_action(WidgetId::SidebarListRow(7, 2), 0.0, 0.0, None, &ctx());
    assert_eq!(
        action,
        Some(WidgetAction::ListOpenRow {
            rev: 7,
            index: 2,
            shift: false,
        })
    );
    let shift_ctx = ClickCtx {
        mods: noriba_gui::window::MOD_SHIFT,
        ..ctx()
    };
    let shifted = widget_id_to_action(WidgetId::SidebarListRow(7, 2), 0.0, 0.0, None, &shift_ctx);
    assert_eq!(
        shifted,
        Some(WidgetAction::ListOpenRow {
            rev: 7,
            index: 2,
            shift: true,
        })
    );
}

#[test]
fn sidebar_list_insert_maps_to_list_insert_row() {
    let action = widget_id_to_action(WidgetId::SidebarListInsert(7, 2), 0.0, 0.0, None, &ctx());
    assert_eq!(
        action,
        Some(WidgetAction::ListInsertRow { rev: 7, index: 2 })
    );
}

#[test]
fn sidebar_list_close_maps_to_list_close() {
    let action = widget_id_to_action(WidgetId::SidebarListClose(7), 0.0, 0.0, None, &ctx());
    assert_eq!(action, Some(WidgetAction::ListClose { rev: 7 }));
}
