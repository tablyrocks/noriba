//! Task 8 (v0.3.6): shell selection modal (`Ctrl+Shift+T`) — constructor,
//! keyboard routing, and its own unit tests, split out of `modal/mod.rs`.
//! Updated for AI agent profiles (hotkeys 1..=9, R re-detection, scanning state).

use super::*;

const VK_R: u32 = 0x52;
const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;

impl Modal {
    /// Focus starts on `last_spawned`'s button, else PS7 when present
    /// (spec §3.8 default), else the first entry.
    pub fn shell_picker(last_spawned: Option<NewTerminalShell>) -> Self {
        Self::shell_picker_with_profiles(last_spawned, Vec::new(), false)
    }

    /// Shell & AI agent profile picker constructor with injected profiles and detection state.
    pub fn shell_picker_with_profiles(
        last_spawned: Option<NewTerminalShell>,
        profiles: Vec<noriba_config::Profile>,
        detecting: bool,
    ) -> Self {
        let focused_ordinal = if profiles.is_empty() {
            let shells = crate::state::shell_choice::available_picker_shells();
            last_spawned
                .and_then(|s| shells.iter().position(|e| e.shell == s))
                .or_else(|| shells.iter().position(|e| e.shell == NewTerminalShell::Ps7))
                .unwrap_or(0)
        } else {
            0
        };
        Self {
            form: ModalForm::ShellPicker {
                last_spawned,
                profiles,
                detecting,
            },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal,
        }
    }
}

/// Computes the desired size of the shell / profile picker modal dialog.
pub(super) fn desired_size(profiles: &[noriba_config::Profile], _detecting: bool) -> (f32, f32) {
    if profiles.is_empty() {
        (ModalFrame::DEFAULT_WIDTH_DIP, 200.0)
    } else {
        let n = profiles.len();
        let btn_h = 34.0;
        let gap = 6.0;
        let list_h = (n as f32) * (btn_h + gap);
        let needed = ModalFrame::TITLE_HEIGHT_DIP
            + ModalFrame::BODY_PADDING_DIP
            + 28.0
            + list_h
            + 12.0
            + 32.0
            + ModalFrame::FOOTER_HEIGHT_DIP;
        (ModalFrame::DEFAULT_WIDTH_DIP, needed.max(200.0))
    }
}

/// Builds the render snapshot for the shell / profile picker modal dialog.
pub(super) fn build_shell_picker_view(
    title: String,
    focused_ordinal: usize,
    frame: &ModalFrame,
    profiles: &[noriba_config::Profile],
    detecting: bool,
) -> ModalFormView {
    let body = frame.body_rect();
    let pad = ModalFrame::BODY_PADDING_DIP;
    let is_fallback = profiles.is_empty();

    if is_fallback {
        let prompt = if detecting {
            "Detecting available shells & agents...".to_string()
        } else {
            "Choose a shell:".to_string()
        };
        let button_width = 100.0;
        let button_height = 40.0;
        let gap = 12.0;
        let row_width = 3.0 * button_width + 2.0 * gap;
        let row_x = body.x + (body.width - row_width) / 2.0;
        let row_y = body.y + pad + 24.0; // 24 = prompt line height
        let cancel_width = 96.0;
        let cancel_height = 32.0;
        let cancel_x = body.x + (body.width - cancel_width) / 2.0;
        let cancel_y = row_y + button_height + 20.0;

        let mk_shell = |idx: u8, label: &str| ButtonView {
            rect: Rect::new(
                row_x + (idx as f32) * (button_width + gap),
                row_y,
                button_width,
                button_height,
            ),
            label: format!("{}. {}", idx + 1, label),
            kind: ModalButtonKind::Primary,
            enabled: true,
            focused: focused_ordinal == idx as usize,
            widget_id: WidgetId::ShellPickerButton(idx),
        };
        let shells = crate::state::shell_choice::available_picker_shells();
        let cancel_button = ButtonView {
            rect: Rect::new(cancel_x, cancel_y, cancel_width, cancel_height),
            label: "Cancel".into(),
            kind: ModalButtonKind::Secondary,
            enabled: true,
            focused: focused_ordinal == shells.len(),
            widget_id: WidgetId::ShellPickerCancelButton,
        };
        let shell_buttons: Vec<ButtonView> = shells
            .iter()
            .enumerate()
            .map(|(idx, entry)| mk_shell(idx as u8, entry.label))
            .collect();
        ModalFormView::ShellPicker {
            title,
            prompt,
            shell_buttons,
            cancel_button,
            footer_text: Some("[R] Re-detect    [Esc] Cancel".into()),
        }
    } else {
        let prompt = if detecting {
            "Detecting available shells & agents...".to_string()
        } else {
            "Choose a shell or agent profile:".to_string()
        };
        let entries = crate::state::shell_choice::profile_picker_entries(profiles);
        let button_width = (body.width - pad * 2.0).max(120.0);
        let button_height = 34.0;
        let gap = 6.0;
        let start_y = body.y + pad + 24.0;

        let shell_buttons: Vec<ButtonView> = entries
            .iter()
            .enumerate()
            .map(|(idx, entry)| {
                let label = if let Some(m) = entry.mnemonic_digit {
                    format!("{}. {}", (m as u8 as char), entry.label)
                } else {
                    entry.label.clone()
                };
                ButtonView {
                    rect: Rect::new(
                        body.x + pad,
                        start_y + (idx as f32) * (button_height + gap),
                        button_width,
                        button_height,
                    ),
                    label,
                    kind: ModalButtonKind::Primary,
                    enabled: true,
                    focused: focused_ordinal == idx,
                    widget_id: WidgetId::ShellPickerButton(idx as u8),
                }
            })
            .collect();

        let cancel_width = 96.0;
        let cancel_height = 32.0;
        let cancel_y = if shell_buttons.is_empty() {
            start_y + 20.0
        } else {
            start_y + (shell_buttons.len() as f32) * (button_height + gap) + 12.0
        };
        let cancel_button = ButtonView {
            rect: Rect::new(
                body.x + (body.width - cancel_width) / 2.0,
                cancel_y,
                cancel_width,
                cancel_height,
            ),
            label: "Cancel".into(),
            kind: ModalButtonKind::Secondary,
            enabled: true,
            focused: focused_ordinal == entries.len(),
            widget_id: WidgetId::ShellPickerCancelButton,
        };

        ModalFormView::ShellPicker {
            title,
            prompt,
            shell_buttons,
            cancel_button,
            footer_text: Some("[R] Re-detect    [Esc] Cancel".into()),
        }
    }
}

/// Decide what a keypress should do to a `ShellPicker` modal. Mnemonic digits
/// confirm immediately regardless of current focus; 'R' triggers profile
/// re-detection; Enter confirms whichever button is currently focused;
/// Cancel/Escape maps to `Cancel`.
pub fn handle_shell_picker_key(
    modal: &Modal,
    vk: u32,
    mods: KeyMods,
    profiles: &[noriba_config::Profile],
    _detecting: bool,
) -> ModalKeyAction {
    if vk == VK_R && !mods.ctrl && !mods.alt && !mods.cmd {
        return ModalKeyAction::RedetectProfiles;
    }

    if profiles.is_empty() {
        // Fallback backward compatibility mode: available_picker_shells
        for entry in crate::state::shell_choice::available_picker_shells() {
            if vk == entry.mnemonic_digit {
                return ModalKeyAction::ShellPickerConfirm(entry.shell);
            }
        }

        match vk {
            VK_ESCAPE => ModalKeyAction::Cancel,
            VK_TAB if mods.shift => ModalKeyAction::FocusPrev,
            VK_TAB | VK_DOWN => ModalKeyAction::FocusNext,
            VK_UP => ModalKeyAction::FocusPrev,
            VK_RETURN => {
                let shells = crate::state::shell_choice::available_picker_shells();
                if let Some(entry) = shells.get(modal.focused_ordinal) {
                    ModalKeyAction::ShellPickerConfirm(entry.shell)
                } else if modal.focused_ordinal == shells.len() {
                    ModalKeyAction::Cancel
                } else {
                    ModalKeyAction::Ignore
                }
            }
            _ => ModalKeyAction::Ignore,
        }
    } else {
        // Profile-driven mode
        let entries = crate::state::shell_choice::profile_picker_entries(profiles);
        for entry in &entries {
            if entry.mnemonic_digit == Some(vk) {
                return ModalKeyAction::ProfilePickerConfirm(entry.profile.clone());
            }
        }

        match vk {
            VK_ESCAPE => ModalKeyAction::Cancel,
            VK_TAB if mods.shift => ModalKeyAction::FocusPrev,
            VK_TAB | VK_DOWN => ModalKeyAction::FocusNext,
            VK_UP => ModalKeyAction::FocusPrev,
            VK_RETURN => {
                if let Some(entry) = entries.get(modal.focused_ordinal) {
                    ModalKeyAction::ProfilePickerConfirm(entry.profile.clone())
                } else if modal.focused_ordinal == entries.len() {
                    ModalKeyAction::Cancel
                } else {
                    ModalKeyAction::Ignore
                }
            }
            _ => ModalKeyAction::Ignore,
        }
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use crate::widget_id::{NewTerminalShell, WidgetId};

    #[test]
    fn shell_picker_initial_focus_defaults_to_ps7_when_last_none() {
        let modal = Modal::shell_picker(None);
        assert_eq!(modal.focused_ordinal, 1, "PS7 = index 1 is the default");
        assert_eq!(modal.focused_widget_id(), WidgetId::ShellPickerButton(1));
    }

    #[test]
    fn shell_picker_initial_focus_follows_last_spawned_ps5() {
        let modal = Modal::shell_picker(Some(NewTerminalShell::Ps5));
        assert_eq!(modal.focused_ordinal, 0);
        assert_eq!(modal.focused_widget_id(), WidgetId::ShellPickerButton(0));
    }

    #[test]
    fn shell_picker_initial_focus_follows_last_spawned_wsl() {
        let modal = Modal::shell_picker(Some(NewTerminalShell::Wsl));
        assert_eq!(modal.focused_ordinal, 2);
        assert_eq!(modal.focused_widget_id(), WidgetId::ShellPickerButton(2));
    }

    #[test]
    fn shell_picker_focus_next_wraps_over_4_positions() {
        let mut modal = Modal::shell_picker(Some(NewTerminalShell::Ps5)); // start 0
        modal.focus_next();
        assert_eq!(modal.focused_ordinal, 1);
        modal.focus_next();
        assert_eq!(modal.focused_ordinal, 2);
        modal.focus_next();
        assert_eq!(modal.focused_ordinal, 3);
        assert_eq!(modal.focused_widget_id(), WidgetId::ShellPickerCancelButton);
        modal.focus_next();
        assert_eq!(modal.focused_ordinal, 0, "wrap 3→0");
    }

    #[test]
    fn shell_picker_focus_prev_wraps() {
        let mut modal = Modal::shell_picker(Some(NewTerminalShell::Ps5));
        modal.focus_prev();
        assert_eq!(modal.focused_ordinal, 3);
    }

    #[test]
    fn shell_picker_scrim_close_is_allowed() {
        // ShellPicker is a non-destructive picker — scrim click should
        // cancel (spec §3.8 UX).
        let modal = Modal::shell_picker(None);
        assert!(modal.scrim_close_ok);
    }

    #[test]
    fn shell_picker_key_1_fires_confirm_ps5_ignoring_focus() {
        let mut modal = Modal::shell_picker(Some(NewTerminalShell::Wsl)); // focus on WSL
        let action = handle_modal_key(
            &mut modal,
            0x31, // VK_1
            KeyMods::default(),
            Some('1'),
        );
        assert!(matches!(
            action,
            ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Ps5)
        ));
        // Focus untouched by the pure fn — Runner applies the action.
        let _ = &mut modal;
    }

    #[test]
    fn shell_picker_key_2_fires_confirm_ps7() {
        let mut modal = Modal::shell_picker(None);
        let action = handle_modal_key(&mut modal, 0x32, KeyMods::default(), Some('2'));
        assert!(matches!(
            action,
            ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Ps7)
        ));
    }

    #[test]
    fn shell_picker_key_3_fires_confirm_wsl() {
        let mut modal = Modal::shell_picker(None);
        let action = handle_modal_key(&mut modal, 0x33, KeyMods::default(), Some('3'));
        assert!(matches!(
            action,
            ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Wsl)
        ));
    }

    #[test]
    fn shell_picker_key_tab_moves_focus_next() {
        let mut modal = Modal::shell_picker(None);
        let action = handle_modal_key(&mut modal, 0x09, KeyMods::default(), None);
        assert!(matches!(action, ModalKeyAction::FocusNext));
    }

    #[test]
    fn shell_picker_key_shift_tab_moves_focus_prev() {
        let mut modal = Modal::shell_picker(None);
        let action = handle_modal_key(
            &mut modal,
            0x09,
            KeyMods {
                shift: true,
                ctrl: false,
                alt: false,
                cmd: false,
            },
            None,
        );
        assert!(matches!(action, ModalKeyAction::FocusPrev));
    }

    #[test]
    fn shell_picker_key_enter_on_ps7_button_confirms_ps7() {
        let mut modal = Modal::shell_picker(Some(NewTerminalShell::Ps7)); // focus PS7
        let action = handle_modal_key(&mut modal, 0x0D, KeyMods::default(), None);
        assert!(matches!(
            action,
            ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Ps7)
        ));
    }

    #[test]
    fn shell_picker_key_enter_on_cancel_cancels() {
        let mut modal = Modal::shell_picker(None);
        modal.focused_ordinal = 3; // Cancel
        let action = handle_modal_key(&mut modal, 0x0D, KeyMods::default(), None);
        assert!(matches!(action, ModalKeyAction::Cancel));
    }

    #[test]
    fn shell_picker_key_esc_cancels() {
        let mut modal = Modal::shell_picker(None);
        let action = handle_modal_key(&mut modal, 0x1B, KeyMods::default(), None);
        assert!(matches!(action, ModalKeyAction::Cancel));
    }

    #[test]
    fn shell_picker_text_typing_a_is_ignored() {
        let mut modal = Modal::shell_picker(None);
        let action = handle_modal_key(
            &mut modal,
            0x41, // VK_A
            KeyMods::default(),
            Some('a'),
        );
        assert!(matches!(action, ModalKeyAction::Ignore));
    }

    #[test]
    fn build_form_view_produces_shell_picker_variant_with_4_hit_targets() {
        use crate::state::project::Project;
        use noriba_gallery::primitives::Rect;

        let mut modal = Modal::shell_picker(None);
        let projects: Vec<Project> = vec![];
        let viewport = Rect::new(0.0, 0.0, 1280.0, 800.0);
        let view = modal.build_form_view(&projects, viewport);

        match view {
            ModalFormView::ShellPicker {
                shell_buttons,
                cancel_button,
                ..
            } => {
                assert_eq!(shell_buttons[0].widget_id, WidgetId::ShellPickerButton(0));
                assert_eq!(shell_buttons[1].widget_id, WidgetId::ShellPickerButton(1));
                assert_eq!(shell_buttons[2].widget_id, WidgetId::ShellPickerButton(2));
                assert_eq!(cancel_button.widget_id, WidgetId::ShellPickerCancelButton);
                assert!(shell_buttons[1].focused, "PS7 focused by default");

                for btn in &shell_buttons {
                    assert!(btn.rect.width > 0.0 && btn.rect.height > 0.0);
                }
                assert!(cancel_button.rect.width > 0.0 && cancel_button.rect.height > 0.0);
                for i in 0..2 {
                    assert!(
                        shell_buttons[i + 1].rect.x
                            >= shell_buttons[i].rect.x + shell_buttons[i].rect.width,
                        "shell buttons must not overlap"
                    );
                }
                assert!(
                    cancel_button.rect.y >= shell_buttons[0].rect.y + shell_buttons[0].rect.height,
                    "cancel button must sit below the shell button row"
                );
            }
            _ => panic!("expected ShellPicker view"),
        }
    }
}
