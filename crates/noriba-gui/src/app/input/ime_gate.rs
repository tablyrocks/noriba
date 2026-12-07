//! #354: the OS IME is off while the project modal's passcode field has the focus; this keeps the window's IME state in step with the focus.

use super::super::App;
use crate::state::modal::Modal;

impl App {
    /// The top modal wants the IME off (#354).
    pub(in crate::app) fn ime_should_be_off(&self) -> bool {
        self.state
            .modal_stack
            .last()
            .is_some_and(Modal::wants_ime_off)
    }

    /// Apply `ime_should_be_off` to the window when it differs from what was
    /// applied last.
    pub(in crate::app) fn sync_ime_off(&mut self) {
        let off = self.ime_should_be_off();
        if off == self.ime_off_applied {
            return;
        }
        if off {
            // A live preedit must not survive into the passcode field.
            self.drop_modal_field_preedit();
            self.cancel_imm32_composition();
        }
        self.window().set_ime_allowed(!off);
        self.ime_off_applied = off;
    }

    /// Drop the top modal's focused field preedit and the terminal one.
    pub(in crate::app) fn drop_modal_field_preedit(&mut self) {
        if let Some(modal) = self.state.modal_stack.last_mut()
            && let Some(tf) = modal.text_field_mut()
        {
            tf.on_composition_cancel();
        }
        // #354: a click can leave the ordinal on the other field, so cancel both.
        if let Some(modal) = self.state.modal_stack.last_mut() {
            modal.cancel_project_field_preedits();
        }
        self.composition = None;
    }

    /// Re-apply the IME state to whichever native window is on top now. The
    /// OS state is per window and modal windows are made or destroyed after
    /// the stack changes, so `sync_ime_off` may have reached an old window.
    pub(in crate::app) fn reapply_ime_gate(&mut self) {
        self.sync_ime_off();
        self.window().set_ime_allowed(!self.ime_should_be_off());
    }

    /// Whether the window was last told to turn the IME off (tests only).
    #[doc(hidden)]
    pub fn test_ime_off_applied(&self) -> bool {
        self.ime_off_applied
    }
}
