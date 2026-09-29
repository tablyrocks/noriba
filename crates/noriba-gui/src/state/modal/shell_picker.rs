//! Task 8 (v0.3.6): shell selection modal (`Ctrl+Shift+T`) — constructor,
//! keyboard routing, and its own unit tests, split out of `modal/mod.rs`.

use super::*;

impl Modal {
    /// Focus starts on `last_spawned`'s button, else PS7 when present
    /// (spec §3.8 default), else the first entry.
    pub fn shell_picker(last_spawned: Option<NewTerminalShell>) -> Self {
        let shells = crate::state::shell_choice::available_picker_shells();
        let focused_ordinal = last_spawned
            .and_then(|s| shells.iter().position(|e| e.shell == s))
            .or_else(|| shells.iter().position(|e| e.shell == NewTerminalShell::Ps7))
            .unwrap_or(0);
        Self {
            form: ModalForm::ShellPicker { last_spawned },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal,
        }
    }
}

/// Decide what a keypress should do to a `ShellPicker` modal. Mnemonic digits
/// confirm immediately regardless of current focus (spec §3.8 keyboard UX
/// — numeric shortcuts bypass Tab-focus entirely); Enter confirms whichever
/// button is currently focused (Cancel maps to `Cancel`, not a confirm).
pub(super) fn handle_shell_picker_key(modal: &Modal, vk: u32, mods: KeyMods) -> ModalKeyAction {
    for entry in crate::state::shell_choice::available_picker_shells() {
        if vk == entry.mnemonic_digit {
            return ModalKeyAction::ShellPickerConfirm(entry.shell);
        }
    }

    match vk {
        VK_ESCAPE => ModalKeyAction::Cancel,
        VK_TAB if mods.shift => ModalKeyAction::FocusPrev,
        VK_TAB => ModalKeyAction::FocusNext,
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
