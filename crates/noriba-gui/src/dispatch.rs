//! Translates a hit-tested `WidgetId` into a semantic `WidgetAction`
//! (spec §4.2 / P3 Task 7). `widget_id_to_action` is a pure mapping —
//! `App::dispatch` is the sole consumer that actually acts on the
//! result. Tasks 8-13 flesh out each `WidgetAction` arm's behaviour;
//! Task 7 itself only wires the plumbing end to end.

use noriba_gallery::primitives::Rect;

use noriba_messaging::mirror::InputKey;

use crate::state::ids::{ProjectId, TerminalId};
use crate::widget_id::{NewTerminalShell, WidgetId};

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
#[derive(Debug, Clone, PartialEq)]
pub enum WidgetAction {
    NewProject,
    SelectProject(ProjectId),
    EditProject(ProjectId),
    DeleteProject(ProjectId),
    OpenShellPicker,
    SelectTerminal(TerminalId),
    /// #298: open a list row's target; `shift` as on a link click.
    ListOpenRow {
        rev: u64,
        index: u16,
        shift: bool,
    },
    /// #298: type a list row's target into its terminal.
    ListInsertRow {
        rev: u64,
        index: u16,
    },
    /// #298: the pane's close button.
    ListClose {
        rev: u64,
    },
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
    /// #169: the browser header's buttons and the page area.
    BrowserBack(TerminalId),
    BrowserForward(TerminalId),
    BrowserReloadStop(TerminalId),
    BrowserCopyUrl(TerminalId),
    BrowserOpenExternal(TerminalId),
    BrowserClose(TerminalId),
    BrowserFocusBody,
    BrowserNoticeAction(TerminalId),
    BrowserNoticeClose(TerminalId),
    /// The `Reload` button of a crashed page.
    BrowserReload(TerminalId),
    /// The `[file | web]` switch: bring `front` forward.
    PaneSwitch(TerminalId, crate::browser::pane::PaneFront),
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
    /// #438: write the deliveries held for this terminal now.
    DeliverHeld(TerminalId),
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
    /// #169: stop this page's dialogs (an addition to a dialog's buttons).
    ModalStop,
    /// The topmost modal's text field was clicked — moves focus onto it
    /// without otherwise mutating the modal (Task 16).
    ModalFocusTextField,
    /// The topmost modal's passcode field was clicked — moves focus onto it.
    ModalFocusPasscodeField,
    /// The project dialog's "Generate" button: fill the passcode field with a
    /// random compliant passcode (#357).
    ModalGeneratePasscode,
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
    /// Terminal Settings modal: mouse press on the Network tab's peer list scrollbar track/thumb (#375).
    TerminalSettingsNetworkScrollbarDown {
        at_y: f32,
    },
    /// Edit project modal: a click on the "Other PCs" list frame or one of its rows (#375).
    ProjectPeersClick(WidgetId),
    /// Edit project modal: mouse press on the "Other PCs" list scrollbar track/thumb (#375).
    ProjectPeersScrollbarDown {
        at_y: f32,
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
        WidgetId::Sidebar
        | WidgetId::ProjectHeader
        | WidgetId::PreviewCarousel
        | WidgetId::HeaderHeldIcon(_) => None,
        WidgetId::RemoteInputButton(tid) => {
            Some(WidgetAction::RemoteInput(RemoteInputAction::Toggle(tid)))
        }
        // Absorbed: a click on the panel itself must not act on anything behind it.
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
        WidgetId::SidebarHeadingAttention(pid) => Some(WidgetAction::EditProject(pid)),
        WidgetId::TerminalListItem(tid) => Some(WidgetAction::SelectTerminal(tid)),
        WidgetId::SidebarListRow(rev, index) => Some(WidgetAction::ListOpenRow {
            rev,
            index,
            shift: ctx.mods & crate::window::MOD_SHIFT != 0,
        }),
        WidgetId::SidebarListInsert(rev, index) => Some(WidgetAction::ListInsertRow { rev, index }),
        WidgetId::SidebarListClose(rev) => Some(WidgetAction::ListClose { rev }),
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
        WidgetId::BrowserBack(tid) => Some(WidgetAction::BrowserBack(tid)),
        WidgetId::BrowserForward(tid) => Some(WidgetAction::BrowserForward(tid)),
        WidgetId::BrowserReloadStop(tid) => Some(WidgetAction::BrowserReloadStop(tid)),
        WidgetId::BrowserUrl(tid) => Some(WidgetAction::BrowserCopyUrl(tid)),
        WidgetId::BrowserOpenExternal(tid) => Some(WidgetAction::BrowserOpenExternal(tid)),
        WidgetId::BrowserClose(tid) => Some(WidgetAction::BrowserClose(tid)),
        WidgetId::BrowserBody(_) => Some(WidgetAction::BrowserFocusBody),
        WidgetId::BrowserNoticeAction(tid) => Some(WidgetAction::BrowserNoticeAction(tid)),
        WidgetId::BrowserNoticeClose(tid) => Some(WidgetAction::BrowserNoticeClose(tid)),
        WidgetId::BrowserBodyAction(tid) => Some(WidgetAction::BrowserReload(tid)),
        WidgetId::PaneSwitch(tid, front) => Some(WidgetAction::PaneSwitch(tid, front)),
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
        WidgetId::HeaderDeliverButton(tid) => Some(WidgetAction::DeliverHeld(tid)),
        WidgetId::ModalScrim => Some(WidgetAction::ModalScrimClick),
        WidgetId::ModalFrame => Some(WidgetAction::ModalFrameClick),
        WidgetId::ModalPrimaryButton | WidgetId::TerminalSettingsSave => {
            Some(WidgetAction::ModalPrimary)
        }
        WidgetId::ModalDestructiveButton => Some(WidgetAction::ModalDestructive),
        WidgetId::ModalSecondaryButton => Some(WidgetAction::ModalCancel),
        WidgetId::ModalStopButton => Some(WidgetAction::ModalStop),
        WidgetId::ModalTextField => Some(WidgetAction::ModalFocusTextField),
        WidgetId::ModalPasscodeField => Some(WidgetAction::ModalFocusPasscodeField),
        WidgetId::ModalGeneratePasscode => Some(WidgetAction::ModalGeneratePasscode),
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
        WidgetId::ModalNetworkScrollbar => {
            Some(WidgetAction::TerminalSettingsNetworkScrollbarDown { at_y: hit_y })
        }
        WidgetId::ModalProjectPeerList | WidgetId::ModalProjectPeerRow(_) => {
            Some(WidgetAction::ProjectPeersClick(widget))
        }
        WidgetId::ModalProjectPeerScrollbar => {
            Some(WidgetAction::ProjectPeersScrollbarDown { at_y: hit_y })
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
        | WidgetId::TerminalSettingsOpenLinksIn(_)
        | WidgetId::TerminalSettingsClearBrowserData
        | WidgetId::TerminalSettingsOsNotifications
        | WidgetId::TerminalSettingsHideMessage
        | WidgetId::ModalNetworkPeerList
        | WidgetId::ModalNetworkPeerRow(_)
        | WidgetId::ModalNetworkPeerRemove(_)
        | WidgetId::ModalNetworkPeerField
        | WidgetId::ModalNetworkPeerAdd
        | WidgetId::ModalNetworkLookupPort
        | WidgetId::TerminalSettingsOptionAsMeta => {
            Some(WidgetAction::TerminalSettingsClick(widget))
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
            WidgetId::TerminalSettingsClearBrowserData,
            WidgetId::TerminalSettingsOpenLinksIn(noriba_config::OpenLinksIn::System),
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
