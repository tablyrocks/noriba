//! Translates a hit-tested `WidgetId` into a semantic `WidgetAction`
//! (spec §4.2 / P3 Task 7). `widget_id_to_action` is a pure mapping —
//! `App::dispatch` is the sole consumer that actually acts on the
//! result. Tasks 8-13 flesh out each `WidgetAction` arm's behaviour;
//! Task 7 itself only wires the plumbing end to end.

use noriba_gallery::primitives::Rect;

use noriba_messaging::mirror::InputKey;

use crate::state::ids::{ProjectId, TerminalId};
use crate::widget_id::{NewTerminalShell, ToastActionKind, ToastKind, WidgetId};

/// Which mouse button produced a widget click. Mirrors
/// `crate::window::MouseButton` (the Win32-facing enum) but lives here
/// so `dispatch` stays free of any `windows-rs` / wnd_proc dependency —
/// `Runner` converts between the two at the call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

/// Everything about a click that `widget_id_to_action` needs beyond the
/// hit-tested widget itself and its pixel position.
#[derive(Debug, Clone, Copy)]
pub struct ClickCtx {
    pub button: MouseButton,
    pub click_count: u32,
    pub mods: u32,
}

/// The semantic action a widget click resolves to. `App::dispatch`
/// matches on this; Task 7 leaves every arm as an unimplemented debug
/// log, and Tasks 8-13 flip each on in turn.
///
/// v0.4.8: `StartupCrashToast{OpenFolder,Dismiss}` both carry a
/// `report_filename: String` payload, which is not `Copy` —
/// `WidgetAction` dropped its blanket `Copy` derive for this reason
/// (mirrors the same change on `WidgetId`).
#[derive(Debug, Clone, PartialEq)]
pub enum WidgetAction {
    NewProject,
    SelectProject(ProjectId),
    EditProject(ProjectId),
    DeleteProject(ProjectId),
    OpenShellPicker,
    SelectTerminal(TerminalId),
    CloseTerminal(TerminalId),
    CarouselPrev,
    CarouselNext,
    StartSplitterDrag {
        at_x: f32,
    },
    StartViewerSplitterDrag {
        at_x: f32,
    },
    ViewerSetMode(TerminalId, crate::viewer::state::ViewMode),
    ViewerSetCopyFormat(noriba_viewer::quote::CopyFormat),
    ViewerClose(TerminalId),
    ViewerFocusBody,
    MainTerminalBody {
        x_in_body: f32,
        y_in_body: f32,
        button: MouseButton,
        click_count: u32,
        mods: u32,
    },
    MainTerminalClose,
    /// #213: the dead terminal header's `Reconnect` pill.
    TerminalReconnect(TerminalId),
    /// #213: the dead terminal header's `Close` pill.
    TerminalClose(TerminalId),
    /// #139: the header's previews button — hide or show the carousel.
    TogglePreviews,
    /// The topmost modal's scrim was clicked — closes it as a
    /// cancellation when `Modal::scrim_close_ok` allows it (Task 16).
    ModalScrimClick,
    /// A click landed inside the modal panel but missed every
    /// interactive child. Consumed as a no-op so the modal does not
    /// close (v0.4.1 UX fix). Handled by `App::dispatch` with a bare
    /// early return.
    ModalFrameClick,
    /// Enter was pressed while a modal is open — respects
    /// `Modal::focused_ordinal` (keyboard focus may sit on Cancel).
    ModalConfirm,
    /// The topmost modal's primary (name-entry forms) button was
    /// clicked directly — always fires the primary action regardless of
    /// keyboard focus, since a mouse click is its own focus signal.
    ModalPrimary,
    /// The topmost modal's destructive (confirm forms) button was
    /// clicked directly — always fires the destructive action regardless
    /// of keyboard focus, for the same reason as `ModalPrimary`.
    ModalDestructive,
    /// The topmost modal's secondary (Cancel) button was clicked (Task
    /// 16).
    ModalCancel,
    /// The topmost modal's text field was clicked — moves focus onto it
    /// without otherwise mutating the modal (Task 16).
    ModalFocusTextField,
    /// The topmost modal's passcode field was clicked — moves focus onto it.
    ModalFocusPasscodeField,
    /// Task 7 (v0.3.6): a ShellPicker button was activated (click or
    /// keyboard `1`/`2`/`3`). Carries the chosen shell so `App::dispatch`
    /// can call `spawn_terminal(shell)` after popping the modal.
    ShellPickerConfirm(NewTerminalShell),
    /// Task 5 (v0.4.0): Open Terminal Settings modal.
    OpenTerminalSettings,
    /// v0.5.1: `«` / `»` — collapse or expand the sidebar.
    ToggleSidebar,
    /// v0.4.0 bug fix: a click on one of the Terminal Settings modal's
    /// interior widgets (font list row, size stepper, cursor style,
    /// blink toggle, color scheme, WSL toggle, or one of the two text
    /// fields for focus). `App::dispatch` routes this to the top
    /// modal's `TerminalSettingsState::handle_click`.
    TerminalSettingsClick(WidgetId),
    /// Terminal Settings modal: mouse press on font list scrollbar track/thumb.
    TerminalSettingsScrollbarDown {
        at_y: f32,
    },
    /// Terminal Settings modal: mouse press on color scheme list scrollbar track/thumb.
    TerminalSettingsSchemeScrollbarDown {
        at_y: f32,
    },
    /// Toast notification action (v0.4.2): reconnect crashed session.
    ToastReconnect(TerminalId),
    /// Toast notification action (v0.4.2): delete crashed session.
    ToastDelete(TerminalId),
    /// Toast notification action (v0.4.2, kind added v0.4.6): dismiss a
    /// crash or completion notification toast. `kind` selects which
    /// `AppState` stack (`toasts` vs `completion_toasts`) to remove from.
    ToastDismiss {
        tid: TerminalId,
        kind: ToastKind,
    },
    /// Toast card body click (v0.4.6 revision 2026-09-23): activates the
    /// referenced terminal AND removes only that toast from its stack.
    /// Scoped narrowly to the toast surface — other activation paths
    /// (sidebar row, preview card, `Alt+N`) still leave toasts in place
    /// so the [Reconnect]/[Delete] affordances stay reachable on crash
    /// cards even after the user peeks at the terminal.
    ToastCardClick {
        tid: TerminalId,
        kind: ToastKind,
    },
    /// StartupCrash toast (v0.4.8): "Open reports folder" button.
    /// Identified by `report_filename` (like `StartupCrashToastDismiss`)
    /// since `widget_id_to_action` is a pure function with no `AppState`
    /// access to resolve `report_filename` -> `reports_dir` itself;
    /// `App::dispatch` looks up the matching `ToastItem::StartupCrash` and
    /// calls `Window::open_reports_folder` with its `reports_dir`.
    StartupCrashToastOpenFolder {
        report_filename: String,
    },
    /// StartupCrash toast (v0.4.8): dismiss button. Identified by
    /// `report_filename` since a startup-crash toast has no `TerminalId`.
    StartupCrashToastDismiss {
        report_filename: String,
    },
    /// v0.5.19: dismiss button of a notice toast.
    NoticeToastDismiss {
        id: u64,
    },
    /// v0.5.17: a click on the header's reply button or inside its panel.
    RemoteInput(RemoteInputAction),
}

/// v0.5.17: what a click on the reply button or panel does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteInputAction {
    /// The header's reply button: open the panel for the terminal, or close
    /// it when it is already open.
    Toggle(TerminalId),
    /// The panel's background: nothing (the click must not reach the
    /// terminal underneath).
    Absorb,
    /// The text field: give it the keyboard focus.
    FocusField,
    Key(InputKey),
    /// Send the field's text (then Enter).
    Send,
    Close,
}

/// A hit-tested widget click, bundled for the `WindowHandler::on_widget_click`
/// path (see `crate::window::DispatchOp::WidgetClick`).
///
/// v0.4.8: dropped `Copy` — it carries a `WidgetId`, which is no longer
/// `Copy` (see `WidgetId`'s doc comment).
#[derive(Debug, Clone)]
pub struct WidgetHitReport {
    pub widget: WidgetId,
    pub x: f32,
    pub y: f32,
    pub ctx: ClickCtx,
}

/// Map a hit-tested `WidgetId` (plus the pixel position it was hit at)
/// into a `WidgetAction`, or `None` for structural widgets that carry
/// no click behaviour of their own (their children are the actionable
/// hit-test entries). `main_terminal_body_rect` is required to resolve
/// `WidgetId::MainTerminal` into body-local coordinates; `None` there
/// (e.g. no active session laid out yet) makes that case also resolve
/// to `None`.
///
/// `hit_x` / `hit_y` and `main_terminal_body_rect` must be in the same
/// coordinate space as each other — the DIP space `Runner::physical_to_dip`
/// hands `hit_test_at`. The resulting `x_in_body` / `y_in_body` are
/// therefore also in DIP relative to the body origin. `App::dispatch`'s
/// `MainTerminalBody` arm adds `body`'s origin back and multiplies by
/// `App::present_scale()` to reach the physical client-pixel coordinate
/// `handle_mouse_click` / `begin_selection` want.
pub fn widget_id_to_action(
    widget: WidgetId,
    hit_x: f32,
    hit_y: f32,
    main_terminal_body_rect: Option<Rect>,
    ctx: &ClickCtx,
) -> Option<WidgetAction> {
    match widget {
        WidgetId::Sidebar | WidgetId::ProjectHeader | WidgetId::PreviewCarousel => None,
        WidgetId::RemoteInputButton(tid) => {
            Some(WidgetAction::RemoteInput(RemoteInputAction::Toggle(tid)))
        }
        // Absorbed: a structural miss would fall through to the terminal below.
        WidgetId::RemoteInputPanel => Some(WidgetAction::RemoteInput(RemoteInputAction::Absorb)),
        WidgetId::RemoteInputField => {
            Some(WidgetAction::RemoteInput(RemoteInputAction::FocusField))
        }
        WidgetId::RemoteInputKey(key) => {
            Some(WidgetAction::RemoteInput(RemoteInputAction::Key(key)))
        }
        WidgetId::RemoteInputSend => Some(WidgetAction::RemoteInput(RemoteInputAction::Send)),
        WidgetId::RemoteInputClose => Some(WidgetAction::RemoteInput(RemoteInputAction::Close)),
        WidgetId::SidebarSettingsButton => Some(WidgetAction::OpenTerminalSettings),
        WidgetId::SidebarCollapseButton | WidgetId::SidebarExpandButton => {
            Some(WidgetAction::ToggleSidebar)
        }
        WidgetId::NewProjectButton => Some(WidgetAction::NewProject),
        WidgetId::SidebarProject(pid) => Some(WidgetAction::SelectProject(pid)),
        WidgetId::TerminalListItem(tid) => Some(WidgetAction::SelectTerminal(tid)),
        WidgetId::Splitter => Some(WidgetAction::StartSplitterDrag { at_x: hit_x }),
        WidgetId::ViewerSplitter => Some(WidgetAction::StartViewerSplitterDrag { at_x: hit_x }),
        WidgetId::ViewerModeSegment(tid, i) => Some(WidgetAction::ViewerSetMode(
            tid,
            if i == 0 {
                crate::viewer::state::ViewMode::Preview
            } else {
                crate::viewer::state::ViewMode::Raw
            },
        )),
        WidgetId::ViewerCopySegment(_, i) => Some(WidgetAction::ViewerSetCopyFormat(if i == 0 {
            noriba_viewer::quote::CopyFormat::Quote
        } else {
            noriba_viewer::quote::CopyFormat::Plain
        })),
        WidgetId::ViewerClose(tid) => Some(WidgetAction::ViewerClose(tid)),
        WidgetId::ViewerBody(_) => Some(WidgetAction::ViewerFocusBody),
        WidgetId::EditProjectButton(pid) => Some(WidgetAction::EditProject(pid)),
        WidgetId::DeleteProjectButton(pid) => Some(WidgetAction::DeleteProject(pid)),
        WidgetId::NewTerminalButton => Some(WidgetAction::OpenShellPicker),
        WidgetId::CarouselPrev => Some(WidgetAction::CarouselPrev),
        WidgetId::CarouselNext => Some(WidgetAction::CarouselNext),
        WidgetId::PreviewCard(tid) => Some(WidgetAction::SelectTerminal(tid)),
        WidgetId::CloseTerminalButton(tid) => Some(WidgetAction::CloseTerminal(tid)),
        WidgetId::MainTerminal => {
            let body = main_terminal_body_rect?;
            Some(WidgetAction::MainTerminalBody {
                x_in_body: hit_x - body.x,
                y_in_body: hit_y - body.y,
                button: ctx.button,
                click_count: ctx.click_count,
                mods: ctx.mods,
            })
        }
        WidgetId::MainTerminalClose => Some(WidgetAction::MainTerminalClose),
        WidgetId::MainTerminalPreviews => Some(WidgetAction::TogglePreviews),
        WidgetId::HeaderReconnectButton(tid) => Some(WidgetAction::TerminalReconnect(tid)),
        WidgetId::HeaderCloseTerminalButton(tid) => Some(WidgetAction::TerminalClose(tid)),
        WidgetId::ModalScrim => Some(WidgetAction::ModalScrimClick),
        WidgetId::ModalFrame => Some(WidgetAction::ModalFrameClick),
        WidgetId::ModalPrimaryButton | WidgetId::TerminalSettingsSave => {
            Some(WidgetAction::ModalPrimary)
        }
        WidgetId::ModalDestructiveButton => Some(WidgetAction::ModalDestructive),
        WidgetId::ModalSecondaryButton => Some(WidgetAction::ModalCancel),
        WidgetId::ModalTextField => Some(WidgetAction::ModalFocusTextField),
        WidgetId::ModalPasscodeField => Some(WidgetAction::ModalFocusPasscodeField),
        WidgetId::ShellPickerButton(idx) => {
            // Index into the platform's picker list (macOS has 1 entry,
            // Windows 3); out-of-range ids are silently dropped.
            let entry = crate::state::shell_choice::available_picker_shells().get(idx as usize)?;
            Some(WidgetAction::ShellPickerConfirm(entry.shell))
        }
        WidgetId::ShellPickerCancelButton | WidgetId::TerminalSettingsCancel => {
            Some(WidgetAction::ModalCancel)
        }
        WidgetId::TerminalSettingsFontList | WidgetId::TerminalSettingsColorSchemeList => None,
        WidgetId::TerminalSettingsFontScrollbar => {
            Some(WidgetAction::TerminalSettingsScrollbarDown { at_y: hit_y })
        }
        WidgetId::TerminalSettingsColorSchemeScrollbar => {
            Some(WidgetAction::TerminalSettingsSchemeScrollbarDown { at_y: hit_y })
        }
        WidgetId::TerminalSettingsTab(_)
        | WidgetId::TerminalSettingsThemeMode(_)
        | WidgetId::TerminalSettingsThemeTile(_)
        | WidgetId::TerminalSettingsFontFilter
        | WidgetId::TerminalSettingsFontItem(_)
        | WidgetId::TerminalSettingsFontSizeField
        | WidgetId::TerminalSettingsFontSizeMinus
        | WidgetId::TerminalSettingsFontSizePlus
        | WidgetId::TerminalSettingsCursorStyle(_)
        | WidgetId::TerminalSettingsCursorBlink
        | WidgetId::TerminalSettingsColorSchemeItem(_)
        | WidgetId::TerminalSettingsWslDrop
        | WidgetId::TerminalSettingsBellMode
        | WidgetId::TerminalSettingsCopyOnSelect
        | WidgetId::TerminalSettingsRightClickPaste
        | WidgetId::TerminalSettingsOsNotifications
        | WidgetId::TerminalSettingsHideMessage
        | WidgetId::TerminalSettingsOptionAsMeta => {
            Some(WidgetAction::TerminalSettingsClick(widget))
        }
        WidgetId::ToastCard(tid, kind) => Some(WidgetAction::ToastCardClick { tid, kind }),
        WidgetId::ToastAction(tid, kind, action) => match (kind, action) {
            (ToastKind::Crash, ToastActionKind::Reconnect) => {
                Some(WidgetAction::ToastReconnect(tid))
            }
            (ToastKind::Crash, ToastActionKind::Delete) => Some(WidgetAction::ToastDelete(tid)),
            (_, ToastActionKind::Dismiss) => Some(WidgetAction::ToastDismiss { tid, kind }),
            // Completion toasts only support Dismiss (no Reconnect/Delete CTAs).
            (ToastKind::Completion, _) => None,
        },
        WidgetId::StartupCrashToastDismissButton { report_filename } => {
            Some(WidgetAction::StartupCrashToastDismiss { report_filename })
        }
        WidgetId::NoticeToastDismissButton { id } => Some(WidgetAction::NoticeToastDismiss { id }),
        WidgetId::StartupCrashToastFolderButton { report_filename } => {
            Some(WidgetAction::StartupCrashToastOpenFolder { report_filename })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "windows")]
    fn shell_picker_button_maps_to_confirm_action() {
        use crate::widget_id::NewTerminalShell;

        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        let action = widget_id_to_action(WidgetId::ShellPickerButton(0), 0.0, 0.0, None, &ctx);
        assert_eq!(
            action,
            Some(WidgetAction::ShellPickerConfirm(NewTerminalShell::Ps5))
        );

        let action = widget_id_to_action(WidgetId::ShellPickerButton(1), 0.0, 0.0, None, &ctx);
        assert_eq!(
            action,
            Some(WidgetAction::ShellPickerConfirm(NewTerminalShell::Ps7))
        );

        let action = widget_id_to_action(WidgetId::ShellPickerButton(2), 0.0, 0.0, None, &ctx);
        assert_eq!(
            action,
            Some(WidgetAction::ShellPickerConfirm(NewTerminalShell::Wsl))
        );
    }

    /// Review Focus #3: picker button N launches the platform list's Nth shell.
    #[test]
    fn shell_picker_button_index_follows_available_list() {
        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        let shells = crate::state::shell_choice::available_picker_shells();
        for (i, e) in shells.iter().enumerate() {
            assert_eq!(
                widget_id_to_action(WidgetId::ShellPickerButton(i as u8), 0.0, 0.0, None, &ctx),
                Some(WidgetAction::ShellPickerConfirm(e.shell))
            );
        }
        assert_eq!(
            widget_id_to_action(
                WidgetId::ShellPickerButton(shells.len() as u8),
                0.0,
                0.0,
                None,
                &ctx
            ),
            None
        );
    }

    #[test]
    fn shell_picker_cancel_button_maps_to_modal_cancel() {
        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        let action = widget_id_to_action(WidgetId::ShellPickerCancelButton, 0.0, 0.0, None, &ctx);
        assert_eq!(action, Some(WidgetAction::ModalCancel));
    }

    #[test]
    fn main_terminal_previews_maps_to_toggle_previews() {
        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        assert_eq!(
            widget_id_to_action(WidgetId::MainTerminalPreviews, 0.0, 0.0, None, &ctx),
            Some(WidgetAction::TogglePreviews)
        );
    }

    #[test]
    fn sidebar_collapse_and_expand_buttons_map_to_toggle_sidebar() {
        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        for widget in [
            WidgetId::SidebarCollapseButton,
            WidgetId::SidebarExpandButton,
        ] {
            assert_eq!(
                widget_id_to_action(widget, 0.0, 0.0, None, &ctx),
                Some(WidgetAction::ToggleSidebar)
            );
        }
    }

    #[test]
    fn sidebar_settings_button_maps_to_open_terminal_settings() {
        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        let action = widget_id_to_action(WidgetId::SidebarSettingsButton, 0.0, 0.0, None, &ctx);
        assert_eq!(action, Some(WidgetAction::OpenTerminalSettings));
    }

    #[test]
    fn terminal_settings_save_button_maps_to_modal_primary() {
        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        let action = widget_id_to_action(WidgetId::TerminalSettingsSave, 0.0, 0.0, None, &ctx);
        assert_eq!(action, Some(WidgetAction::ModalPrimary));
    }

    #[test]
    fn modal_frame_maps_to_modal_frame_click() {
        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        let action = widget_id_to_action(WidgetId::ModalFrame, 0.0, 0.0, None, &ctx);
        assert_eq!(action, Some(WidgetAction::ModalFrameClick));
    }

    #[test]
    fn modal_scrim_still_maps_to_scrim_click() {
        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        let action = widget_id_to_action(WidgetId::ModalScrim, 0.0, 0.0, None, &ctx);
        assert_eq!(action, Some(WidgetAction::ModalScrimClick));
    }

    #[test]
    fn terminal_settings_bell_mode_maps_to_terminal_settings_click() {
        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        let action = widget_id_to_action(WidgetId::TerminalSettingsBellMode, 0.0, 0.0, None, &ctx);
        assert_eq!(
            action,
            Some(WidgetAction::TerminalSettingsClick(
                WidgetId::TerminalSettingsBellMode
            ))
        );
    }

    #[test]
    fn terminal_settings_clipboard_toggles_map_to_terminal_settings_click() {
        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        for widget in [
            WidgetId::TerminalSettingsCopyOnSelect,
            WidgetId::TerminalSettingsRightClickPaste,
            WidgetId::TerminalSettingsOsNotifications,
            WidgetId::TerminalSettingsHideMessage,
        ] {
            assert_eq!(
                widget_id_to_action(widget.clone(), 0.0, 0.0, None, &ctx),
                Some(WidgetAction::TerminalSettingsClick(widget))
            );
        }
    }

    #[test]
    fn settings_tab_headings_map_to_terminal_settings_click() {
        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        for tab in crate::state::modal::terminal_settings::SettingsTab::ALL {
            let widget = WidgetId::TerminalSettingsTab(tab);
            assert_eq!(
                widget_id_to_action(widget.clone(), 0.0, 0.0, None, &ctx),
                Some(WidgetAction::TerminalSettingsClick(widget))
            );
        }
    }

    #[test]
    fn terminal_settings_option_as_meta_maps_to_terminal_settings_click() {
        let ctx = ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        };
        let action =
            widget_id_to_action(WidgetId::TerminalSettingsOptionAsMeta, 0.0, 0.0, None, &ctx);
        assert_eq!(
            action,
            Some(WidgetAction::TerminalSettingsClick(
                WidgetId::TerminalSettingsOptionAsMeta
            ))
        );
    }
}

#[cfg(test)]
mod v0_4_6_dispatch_tests {
    use super::*;

    fn ctx() -> ClickCtx {
        ClickCtx {
            button: MouseButton::Left,
            click_count: 1,
            mods: 0,
        }
    }

    #[test]
    fn toast_card_click_routes_to_toast_card_click_with_kind() {
        // Toast card body click is a combined activate+dismiss action; the
        // dispatch preserves `kind` so the handler knows which stack to
        // remove the toast from (see WidgetAction::ToastCardClick doc).
        let tid = TerminalId::new();
        assert_eq!(
            widget_id_to_action(
                WidgetId::ToastCard(tid, ToastKind::Crash),
                0.0,
                0.0,
                None,
                &ctx()
            ),
            Some(WidgetAction::ToastCardClick {
                tid,
                kind: ToastKind::Crash,
            })
        );
        assert_eq!(
            widget_id_to_action(
                WidgetId::ToastCard(tid, ToastKind::Completion),
                0.0,
                0.0,
                None,
                &ctx()
            ),
            Some(WidgetAction::ToastCardClick {
                tid,
                kind: ToastKind::Completion,
            })
        );
    }

    #[test]
    fn crash_toast_action_reconnect_routes_correctly() {
        let tid = TerminalId::new();
        assert_eq!(
            widget_id_to_action(
                WidgetId::ToastAction(tid, ToastKind::Crash, ToastActionKind::Reconnect),
                0.0,
                0.0,
                None,
                &ctx()
            ),
            Some(WidgetAction::ToastReconnect(tid))
        );
    }

    #[test]
    fn completion_toast_action_reconnect_is_ignored() {
        let tid = TerminalId::new();
        // Reconnect on a Completion card must NOT dispatch reconnect
        // (Completion toast has no Reconnect button; guard defensively).
        assert_eq!(
            widget_id_to_action(
                WidgetId::ToastAction(tid, ToastKind::Completion, ToastActionKind::Reconnect),
                0.0,
                0.0,
                None,
                &ctx()
            ),
            None
        );
    }

    #[test]
    fn toast_dismiss_carries_kind() {
        let tid = TerminalId::new();
        assert_eq!(
            widget_id_to_action(
                WidgetId::ToastAction(tid, ToastKind::Crash, ToastActionKind::Dismiss),
                0.0,
                0.0,
                None,
                &ctx()
            ),
            Some(WidgetAction::ToastDismiss {
                tid,
                kind: ToastKind::Crash
            })
        );
        assert_eq!(
            widget_id_to_action(
                WidgetId::ToastAction(tid, ToastKind::Completion, ToastActionKind::Dismiss),
                0.0,
                0.0,
                None,
                &ctx()
            ),
            Some(WidgetAction::ToastDismiss {
                tid,
                kind: ToastKind::Completion
            })
        );
    }
}
