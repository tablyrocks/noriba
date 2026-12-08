//! Task 8 (v0.3.6): shell selection modal (`Ctrl+Shift+T`) — constructor,
//! keyboard routing, and its own unit tests, split out of `modal/mod.rs`.

use super::*;
use crate::state::shell_choice::ShellAvailability;

/// #359: the gap (DIP) added to one body line between two note lines under the shell buttons.
pub const PICKER_NOTE_GAP_DIP: f32 = 4.0;

impl Modal {
    /// Default (all available) availability; see `shell_picker_with`.
    pub fn shell_picker(last_spawned: Option<NewTerminalShell>) -> Self {
        Self::shell_picker_with(last_spawned, ShellAvailability::default())
    }

    /// Focus starts on the first focusable of: `last_spawned`'s button, PS7
    /// (spec §3.8 default), the first available shell, then Cancel. A shell
    /// the last probe found missing is not focusable (#359).
    pub fn shell_picker_with(
        last_spawned: Option<NewTerminalShell>,
        availability: ShellAvailability,
    ) -> Self {
        let shells = crate::state::shell_choice::available_picker_shells();
        let usable = |shell: NewTerminalShell| {
            shells
                .iter()
                .position(|e| e.shell == shell)
                .filter(|_| availability.is_available(shell))
        };
        let focused_ordinal = last_spawned
            .and_then(usable)
            .or_else(|| usable(NewTerminalShell::Ps7))
            .or_else(|| {
                shells
                    .iter()
                    .position(|e| availability.is_available(e.shell))
            })
            .unwrap_or(shells.len());
        Self {
            form: ModalForm::ShellPicker {
                last_spawned,
                availability,
            },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal,
        }
    }

    /// A new probe result while open; moves focus off a now-disabled button.
    pub fn set_shell_availability(&mut self, availability: ShellAvailability) {
        if let ModalForm::ShellPicker {
            availability: current,
            ..
        } = &mut self.form
        {
            *current = availability;
        } else {
            return;
        }
        let n = self.focusable_count();
        for _ in 0..n {
            if picker_focusable(self, self.focused_ordinal) {
                break;
            }
            self.focused_ordinal = (self.focused_ordinal + 1) % n;
        }
    }

    /// The availability of an open ShellPicker; `None` for other forms.
    pub fn shell_availability(&self) -> Option<ShellAvailability> {
        match &self.form {
            ModalForm::ShellPicker { availability, .. } => Some(*availability),
            _ => None,
        }
    }
}

/// Whether picker ordinal `ordinal` can take focus (Cancel always can).
pub(super) fn picker_focusable(modal: &Modal, ordinal: usize) -> bool {
    let shells = crate::state::shell_choice::available_picker_shells();
    match (shells.get(ordinal), modal.shell_availability()) {
        (Some(entry), Some(availability)) => availability.is_available(entry.shell),
        _ => true,
    }
}

/// Step the picker focus by `forward` (wrapping) to the next focusable button.
pub(super) fn step_focus(modal: &mut Modal, forward: bool) {
    let n = modal.focusable_count();
    for _ in 0..n {
        modal.focused_ordinal = if forward {
            (modal.focused_ordinal + 1) % n
        } else {
            (modal.focused_ordinal + n - 1) % n
        };
        if picker_focusable(modal, modal.focused_ordinal) {
            break;
        }
    }
}

/// 200 DIP plus one BodyMd line (+4 DIP gap) per note.
pub(super) fn desired_height(notes: usize) -> f32 {
    200.0
        + notes as f32
            * (noriba_gallery::tokens::TextStyle::BodyMd.line_height_px() + PICKER_NOTE_GAP_DIP)
}

/// The render-time snapshot of the shell picker: 3 shell buttons in a row,
/// one note line per missing shell, and a Cancel button below (moved out of
/// `Modal::build_form_view`).
pub(super) fn picker_form_view(
    frame: &ModalFrame,
    title: String,
    focused_ordinal: usize,
    availability: ShellAvailability,
) -> ModalFormView {
    let body = frame.body_rect();
    let pad = ModalFrame::BODY_PADDING_DIP;
    let button_width = 100.0;
    let button_height = 40.0;
    let gap = 12.0;
    let row_width = 3.0 * button_width + 2.0 * gap;
    let row_x = body.x + (body.width - row_width) / 2.0;
    let row_y = body.y + pad + 24.0; // 24 = prompt line height
    let cancel_width = 96.0;
    let cancel_height = 32.0;
    let cancel_x = body.x + (body.width - cancel_width) / 2.0;
    let notes: Vec<String> = availability
        .picker_notes()
        .into_iter()
        .map(String::from)
        .collect();
    let line_h = noriba_gallery::tokens::TextStyle::BodyMd.line_height_px();
    let notes_rect = Rect::new(
        body.x + pad,
        row_y + button_height + 8.0,
        (body.width - pad * 2.0).max(0.0),
        notes.len() as f32 * (line_h + PICKER_NOTE_GAP_DIP),
    );
    let cancel_y = row_y + button_height + 20.0 + notes_rect.height;

    let mk_shell = |idx: u8, entry: &crate::state::shell_choice::PickerShellEntry| ButtonView {
        rect: Rect::new(
            row_x + (idx as f32) * (button_width + gap),
            row_y,
            button_width,
            button_height,
        ),
        label: format!("{}. {}", idx + 1, entry.label),
        kind: ModalButtonKind::Primary,
        enabled: availability.is_available(entry.shell),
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
        .map(|(idx, entry)| mk_shell(idx as u8, entry))
        .collect();
    ModalFormView::ShellPicker {
        title,
        prompt: "Choose a shell:".into(),
        shell_buttons,
        cancel_button,
        notes,
        notes_rect,
    }
}

/// Decide what a keypress should do to a `ShellPicker` modal. Mnemonic digits
/// confirm immediately regardless of current focus (spec §3.8 keyboard UX
/// — numeric shortcuts bypass Tab-focus entirely); Enter confirms whichever
/// button is currently focused (Cancel maps to `Cancel`, not a confirm).
pub(super) fn handle_shell_picker_key(modal: &Modal, vk: u32, mods: KeyMods) -> ModalKeyAction {
    let availability = modal.shell_availability().unwrap_or_default();
    for entry in crate::state::shell_choice::available_picker_shells() {
        if vk == entry.mnemonic_digit {
            // A shell this PC cannot start is not confirmable (#359).
            return if availability.is_available(entry.shell) {
                ModalKeyAction::ShellPickerConfirm(entry.shell)
            } else {
                ModalKeyAction::Ignore
            };
        }
    }

    match vk {
        VK_ESCAPE => ModalKeyAction::Cancel,
        VK_TAB if mods.shift => ModalKeyAction::FocusPrev,
        VK_TAB => ModalKeyAction::FocusNext,
        VK_RETURN => {
            let shells = crate::state::shell_choice::available_picker_shells();
            if let Some(entry) = shells.get(modal.focused_ordinal) {
                if availability.is_available(entry.shell) {
                    ModalKeyAction::ShellPickerConfirm(entry.shell)
                } else {
                    ModalKeyAction::Ignore
                }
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
    use crate::state::shell_choice::PS7_MISSING_NOTE;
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

    fn missing(ps5: bool, ps7: bool, wsl: bool) -> ShellAvailability {
        let f = |present: bool| (!present).then_some(false);
        ShellAvailability {
            ps5: f(ps5),
            ps7: f(ps7),
            wsl: f(wsl),
        }
    }

    fn ps7_missing() -> ShellAvailability {
        ShellAvailability {
            ps7: Some(false),
            ..ShellAvailability::default()
        }
    }

    #[test]
    fn initial_focus_skips_a_missing_ps7_to_ps5() {
        let modal = Modal::shell_picker_with(None, ps7_missing());
        assert_eq!(modal.focused_ordinal, 0);
    }

    #[test]
    fn initial_focus_is_cancel_when_every_shell_is_missing() {
        let modal = Modal::shell_picker_with(None, missing(false, false, false));
        assert_eq!(modal.focused_ordinal, 3);
    }

    #[test]
    fn initial_focus_ignores_a_missing_last_spawned_wsl() {
        let a = ShellAvailability {
            wsl: Some(false),
            ..ShellAvailability::default()
        };
        let modal = Modal::shell_picker_with(Some(NewTerminalShell::Wsl), a);
        assert_eq!(modal.focused_ordinal, 1);
    }

    #[test]
    fn digit_of_a_missing_shell_is_ignored_and_a_present_one_confirms() {
        let mut modal = Modal::shell_picker_with(None, ps7_missing());
        let a = handle_modal_key(&mut modal, 0x32, KeyMods::default(), Some('2'));
        assert!(matches!(a, ModalKeyAction::Ignore));
        let a = handle_modal_key(&mut modal, 0x31, KeyMods::default(), Some('1'));
        assert!(matches!(
            a,
            ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Ps5)
        ));
    }

    #[test]
    fn enter_on_a_disabled_ordinal_is_ignored_but_cancel_still_cancels() {
        let mut modal = Modal::shell_picker_with(None, ps7_missing());
        modal.focused_ordinal = 1;
        let a = handle_modal_key(&mut modal, 0x0D, KeyMods::default(), None);
        assert!(matches!(a, ModalKeyAction::Ignore));
        modal.focused_ordinal = 3;
        let a = handle_modal_key(&mut modal, 0x0D, KeyMods::default(), None);
        assert!(matches!(a, ModalKeyAction::Cancel));
    }

    #[test]
    fn focus_steps_over_a_disabled_button_both_ways() {
        let mut modal = Modal::shell_picker_with(Some(NewTerminalShell::Ps5), ps7_missing());
        modal.focus_next();
        assert_eq!(modal.focused_ordinal, 2);
        modal.focus_prev();
        assert_eq!(modal.focused_ordinal, 0);
        modal.focused_ordinal = 3;
        modal.focus_next();
        assert_eq!(modal.focused_ordinal, 0);
    }

    #[test]
    fn a_new_probe_result_moves_focus_off_a_now_disabled_button() {
        let mut modal = Modal::shell_picker(Some(NewTerminalShell::Ps7));
        assert_eq!(modal.focused_ordinal, 1);
        modal.set_shell_availability(ps7_missing());
        assert_eq!(modal.focused_ordinal, 2);
        assert_eq!(modal.shell_availability(), Some(ps7_missing()));
    }

    #[test]
    fn shell_availability_is_none_for_other_forms() {
        assert!(Modal::shell_picker(None).shell_availability().is_some());
        let about = Modal::about(AboutInfo {
            version: String::new(),
            commit: String::new(),
            rustc: String::new(),
            os: String::new(),
            arch: String::new(),
        });
        assert_eq!(about.shell_availability(), None);
    }

    #[test]
    fn a_missing_shell_greys_its_button_and_adds_a_note_line() {
        use crate::state::project::Project;
        use noriba_gallery::primitives::Rect;

        let projects: Vec<Project> = vec![];
        let viewport = Rect::new(0.0, 0.0, 1280.0, 800.0);
        let line_h = noriba_gallery::tokens::TextStyle::BodyMd.line_height_px();

        let mut plain = Modal::shell_picker(None);
        let plain_h = plain.desired_size().1;
        let plain_cancel_y = match plain.build_form_view(&projects, viewport) {
            ModalFormView::ShellPicker {
                cancel_button,
                shell_buttons,
                notes,
                ..
            } => {
                assert!(notes.is_empty());
                cancel_button.rect.y - shell_buttons[0].rect.y
            }
            _ => panic!("expected ShellPicker view"),
        };

        let mut modal = Modal::shell_picker_with(None, ps7_missing());
        assert!((modal.desired_size().1 - plain_h - (line_h + PICKER_NOTE_GAP_DIP)).abs() < 0.01);
        match modal.build_form_view(&projects, viewport) {
            ModalFormView::ShellPicker {
                shell_buttons,
                cancel_button,
                notes,
                notes_rect,
                ..
            } => {
                assert!(!shell_buttons[1].enabled);
                assert!(shell_buttons[0].enabled && shell_buttons[2].enabled);
                assert_eq!(shell_buttons[1].label, "2. PS 7");
                assert_eq!(notes, vec![PS7_MISSING_NOTE.to_string()]);
                assert!((notes_rect.height - (line_h + PICKER_NOTE_GAP_DIP)).abs() < 0.01);
                assert!(
                    (cancel_button.rect.y
                        - shell_buttons[0].rect.y
                        - plain_cancel_y
                        - (line_h + PICKER_NOTE_GAP_DIP))
                        .abs()
                        < 0.5
                );
            }
            _ => panic!("expected ShellPicker view"),
        }
    }
}
